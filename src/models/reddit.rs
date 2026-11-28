//! A small client for the official Reddit API (OAuth, script app).
//!
//! Read-only: it lists new posts and comments. It never posts, votes or
//! replies, and it does not read user profiles.
//!
//! Rate limits: Reddit returns `X-Ratelimit-Remaining` / `X-Ratelimit-Reset`
//! on every OAuth response. The client spaces requests out evenly and, when
//! the remaining budget runs low, waits for the window to reset.

use std::time::{Duration, Instant};

use chrono::{DateTime, TimeZone, Utc};
use loco_rs::prelude::*;
use reqwest::{header, StatusCode};
use serde::Deserialize;
use serde_json::Value;

use super::settings::RedditSettings;

const TOKEN_URL: &str = "https://www.reddit.com/api/v1/access_token";
const API_BASE: &str = "https://oauth.reddit.com";
/// Reddit allows 100 queries per minute per OAuth client.
const MIN_SPACING: Duration = Duration::from_millis(650);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Post,
    Comment,
}

impl ItemKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Post => "post",
            Self::Comment => "comment",
        }
    }
}

/// A post or comment from a subreddit listing. Held in memory only while it
/// is filtered and classified; only an anonymous summary is ever stored.
#[derive(Debug, Clone)]
pub struct RedditItem {
    /// The fullname, e.g. `t3_1abcde` or `t1_k9xyz`. Unique across Reddit.
    pub reddit_id: String,
    pub kind: ItemKind,
    pub subreddit: String,
    /// The post title; for a comment, the title of the thread it is in.
    pub title: Option<String>,
    pub body: String,
    /// Used only to skip deleted posts and bots. Never stored or logged.
    pub author: String,
    pub created_at: DateTime<Utc>,
}

impl RedditItem {
    /// The `source` value stored for content from Reddit.
    pub const SOURCE: &'static str = "reddit";
}

impl RedditItem {
    /// The text the keyword filter and classifier look at.
    #[must_use]
    pub fn searchable_text(&self) -> String {
        match (self.kind, &self.title) {
            (ItemKind::Post, Some(title)) => format!("{title}\n\n{}", self.body),
            _ => self.body.clone(),
        }
    }

    /// Items not worth looking at: deleted, removed, or written by a bot.
    #[must_use]
    pub fn is_noise(&self) -> bool {
        let author = self.author.to_ascii_lowercase();
        author == "[deleted]"
            || author == "automoderator"
            || self.body == "[removed]"
            || self.body == "[deleted]"
    }
}

#[derive(Debug, Clone)]
pub struct ListingPage {
    pub items: Vec<RedditItem>,
    pub after: Option<String>,
}

pub struct RedditClient {
    http: reqwest::Client,
    settings: RedditSettings,
    token: Option<(String, Instant)>,
    last_request: Option<Instant>,
    remaining: Option<f64>,
    reset_in: Option<Duration>,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    expires_in: u64,
}

impl RedditClient {
    /// # Errors
    /// When the Reddit credentials are not configured or the HTTP client
    /// cannot be built.
    pub fn new(settings: &RedditSettings) -> Result<Self> {
        if settings.client_id.is_empty() || settings.client_secret.is_empty() {
            return Err(Error::Message(
                "Reddit is not configured: set REDDIT_CLIENT_ID and REDDIT_CLIENT_SECRET"
                    .to_string(),
            ));
        }
        let http = reqwest::Client::builder()
            .user_agent(settings.user_agent.clone())
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| Error::Message(format!("could not build HTTP client: {e}")))?;
        Ok(Self {
            http,
            settings: settings.clone(),
            token: None,
            last_request: None,
            remaining: None,
            reset_in: None,
        })
    }

    async fn access_token(&mut self) -> Result<String> {
        if let Some((token, expires)) = &self.token {
            if Instant::now() < *expires {
                return Ok(token.clone());
            }
        }
        let form: Vec<(&str, &str)> =
            if self.settings.username.is_empty() || self.settings.password.is_empty() {
                vec![("grant_type", "client_credentials")]
            } else {
                vec![
                    ("grant_type", "password"),
                    ("username", self.settings.username.as_str()),
                    ("password", self.settings.password.as_str()),
                ]
            };
        let res = self
            .http
            .post(TOKEN_URL)
            .basic_auth(&self.settings.client_id, Some(&self.settings.client_secret))
            .form(&form)
            .send()
            .await
            .map_err(|e| Error::Message(format!("Reddit token request failed: {e}")))?;
        let status = res.status();
        if !status.is_success() {
            return Err(Error::Message(format!(
                "Reddit token request returned {status}"
            )));
        }
        let token: TokenResponse = res
            .json()
            .await
            .map_err(|e| Error::Message(format!("Reddit token response was not JSON: {e}")))?;
        // Renew a minute early.
        let ttl = Duration::from_secs(token.expires_in.saturating_sub(60).max(60));
        self.token = Some((token.access_token.clone(), Instant::now() + ttl));
        Ok(token.access_token)
    }

    /// Waits as long as the rate limit requires before the next request.
    async fn pace(&mut self) {
        if let (Some(remaining), Some(reset)) = (self.remaining, self.reset_in) {
            if remaining < 2.0 {
                tracing::info!(
                    wait_secs = reset.as_secs(),
                    "Reddit rate limit nearly used up; waiting for reset"
                );
                tokio::time::sleep(reset + Duration::from_secs(1)).await;
                self.remaining = None;
                self.reset_in = None;
                return;
            }
        }
        if let Some(last) = self.last_request {
            let elapsed = last.elapsed();
            if elapsed < MIN_SPACING {
                tokio::time::sleep(MIN_SPACING - elapsed).await;
            }
        }
    }

    fn record_limits(&mut self, headers: &header::HeaderMap) {
        let num = |name: &str| {
            headers
                .get(name)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.trim().parse::<f64>().ok())
        };
        self.remaining = num("x-ratelimit-remaining");
        self.reset_in = num("x-ratelimit-reset").map(Duration::from_secs_f64);
    }

    /// GET an OAuth endpoint. `Ok(None)` for 404/403 (deleted, suspended or
    /// private), so callers can skip those without failing the run.
    async fn get(&mut self, path: &str, query: &[(&str, &str)]) -> Result<Option<Value>> {
        let mut retried_auth = false;
        loop {
            let token = self.access_token().await?;
            self.pace().await;
            self.last_request = Some(Instant::now());
            let res = self
                .http
                .get(format!("{API_BASE}{path}"))
                .bearer_auth(&token)
                .query(query)
                .query(&[("raw_json", "1")])
                .send()
                .await
                .map_err(|e| Error::Message(format!("Reddit request {path} failed: {e}")))?;
            self.record_limits(res.headers());
            match res.status() {
                StatusCode::UNAUTHORIZED if !retried_auth => {
                    // Token revoked or expired early: get a fresh one once.
                    self.token = None;
                    retried_auth = true;
                }
                StatusCode::NOT_FOUND | StatusCode::FORBIDDEN => return Ok(None),
                StatusCode::TOO_MANY_REQUESTS => {
                    return Err(Error::Message(format!(
                        "Reddit rate limited {path}; will retry next run"
                    )))
                }
                status if status.is_success() => {
                    let body = res.json::<Value>().await.map_err(|e| {
                        Error::Message(format!("Reddit response for {path} was not JSON: {e}"))
                    })?;
                    return Ok(Some(body));
                }
                status => {
                    return Err(Error::Message(format!(
                        "Reddit request {path} returned {status}"
                    )))
                }
            }
        }
    }

    /// The newest posts (`/new`) or comments (`/comments`) in a subreddit.
    ///
    /// # Errors
    /// On network, auth or rate-limit failures.
    pub async fn listing(
        &mut self,
        subreddit: &str,
        kind: ItemKind,
        after: Option<&str>,
    ) -> Result<ListingPage> {
        let endpoint = match kind {
            ItemKind::Post => "new",
            ItemKind::Comment => "comments",
        };
        let path = format!("/r/{subreddit}/{endpoint}");
        let mut query = vec![("limit", "100")];
        if let Some(after) = after {
            query.push(("after", after));
        }
        let Some(body) = self.get(&path, &query).await? else {
            tracing::warn!(subreddit, "subreddit not found or private");
            return Ok(ListingPage {
                items: vec![],
                after: None,
            });
        };
        Ok(parse_listing(&body))
    }
}

fn str_field(data: &Value, key: &str) -> Option<String> {
    data.get(key).and_then(Value::as_str).map(str::to_string)
}

fn timestamp(data: &Value, key: &str) -> Option<DateTime<Utc>> {
    let secs = data.get(key).and_then(Value::as_f64)?;
    #[allow(clippy::cast_possible_truncation)]
    Utc.timestamp_opt(secs as i64, 0).single()
}

fn children(body: &Value) -> impl Iterator<Item = (&str, &Value)> {
    body.pointer("/data/children")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|child| Some((child.get("kind")?.as_str()?, child.get("data")?)))
}

fn parse_item(kind: &str, data: &Value) -> Option<RedditItem> {
    let (item_kind, title, body) = match kind {
        "t3" => (
            ItemKind::Post,
            str_field(data, "title"),
            str_field(data, "selftext").unwrap_or_default(),
        ),
        "t1" => (
            ItemKind::Comment,
            str_field(data, "link_title"),
            str_field(data, "body").unwrap_or_default(),
        ),
        _ => return None,
    };
    Some(RedditItem {
        reddit_id: str_field(data, "name")?,
        kind: item_kind,
        subreddit: str_field(data, "subreddit")?,
        title,
        body,
        author: str_field(data, "author").unwrap_or_else(|| "[deleted]".to_string()),
        created_at: timestamp(data, "created_utc")?,
    })
}

#[must_use]
pub fn parse_listing(body: &Value) -> ListingPage {
    ListingPage {
        items: children(body)
            .filter_map(|(kind, data)| parse_item(kind, data))
            .collect(),
        after: body
            .pointer("/data/after")
            .and_then(Value::as_str)
            .map(str::to_string),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_posts_and_comments() {
        let body = json!({"kind": "Listing", "data": {"after": "t3_next", "children": [
            {"kind": "t3", "data": {"name": "t3_a", "subreddit": "agency", "title": "Asana is too much",
                "selftext": "We are 6 people", "permalink": "/r/agency/comments/a/x/", "author": "pm_jane",
                "created_utc": 1_764_000_000.0}},
            {"kind": "t1", "data": {"name": "t1_b", "subreddit": "freelance", "link_title": "Tools?",
                "body": "I use spreadsheets", "permalink": "/r/freelance/comments/c/x/b/", "author": "sam",
                "created_utc": 1_764_000_100.0}}
        ]}});
        let page = parse_listing(&body);
        assert_eq!(page.after.as_deref(), Some("t3_next"));
        assert_eq!(page.items.len(), 2);
        assert_eq!(page.items[0].kind, ItemKind::Post);
        assert_eq!(page.items[0].title.as_deref(), Some("Asana is too much"));
        assert_eq!(page.items[1].kind, ItemKind::Comment);
        assert_eq!(page.items[1].title.as_deref(), Some("Tools?"));
        assert_eq!(page.items[1].searchable_text(), "I use spreadsheets");
    }

    #[test]
    fn flags_noise() {
        let mut item = parse_listing(&json!({"data": {"children": [
            {"kind": "t1", "data": {"name": "t1_x", "subreddit": "s", "body": "[removed]",
                "permalink": "/r/s/x", "author": "someone", "created_utc": 1.0}}
        ]}}))
        .items
        .remove(0);
        assert!(item.is_noise());
        item.body = "real text".into();
        item.author = "AutoModerator".into();
        assert!(item.is_noise());
    }
}
