//! GitHub issues and discussions, found by searching all public repositories
//! for each plain keyword (REST search for issues, GraphQL for discussions).
//!
//! Read-only, with a token from `GITHUB_TOKEN`. Summaries are filed under
//! `issues` or `discussions`, never under a repository: a repository's owner
//! is often a person.

use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use loco_rs::prelude::*;
use serde_json::{json, Value};

use super::{ItemKind, Page, SourceItem};
use crate::models::settings::GitHubSettings;

pub const SOURCE: &str = "github";
const API_BASE: &str = "https://api.github.com";
/// The search API allows 30 requests a minute.
const MIN_SPACING: Duration = Duration::from_millis(2100);

pub const COMMUNITIES: &[&str] = &["issues", "discussions"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitHubKind {
    Issues,
    Discussions,
}

#[must_use]
pub fn community_label(community: &str) -> &str {
    match community {
        "issues" => "Issues",
        "discussions" => "Discussions",
        other => other,
    }
}

const DISCUSSION_QUERY: &str = "query($q: String!, $after: String) {
  search(query: $q, type: DISCUSSION, first: 100, after: $after) {
    pageInfo { hasNextPage endCursor }
    nodes { ... on Discussion { id title body createdAt author { __typename } } }
  }
}";

pub struct GitHubClient {
    http: reqwest::Client,
    settings: GitHubSettings,
    terms: Vec<String>,
    last_request: Option<Instant>,
}

impl GitHubClient {
    /// # Errors
    /// When the token is not set or the HTTP client cannot be built.
    pub fn new(settings: &GitHubSettings, terms: Vec<String>) -> Result<Self> {
        if !settings.is_configured() {
            return Err(Error::Message(
                "GitHub is not configured: set GITHUB_TOKEN".to_string(),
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
            terms,
            last_request: None,
        })
    }

    #[must_use]
    pub fn terms(&self) -> &[String] {
        &self.terms
    }

    #[must_use]
    pub fn max_pages(&self) -> u32 {
        self.settings.max_pages
    }

    async fn pace(&mut self) {
        if let Some(last) = self.last_request {
            let elapsed = last.elapsed();
            if elapsed < MIN_SPACING {
                tokio::time::sleep(MIN_SPACING - elapsed).await;
            }
        }
        self.last_request = Some(Instant::now());
    }

    /// The search text: the exact phrase, created within the lookback window.
    fn query(&self, term: &str, extra: &str) -> String {
        let since = (Utc::now()
            - chrono::Duration::days(i64::from(self.settings.lookback_days.max(1))))
        .format("%Y-%m-%d");
        let phrase = term.replace('"', "");
        format!("\"{phrase}\" created:>={since} {extra}")
    }

    async fn send(&mut self, req: reqwest::RequestBuilder, what: &str) -> Result<Value> {
        self.pace().await;
        let res = req
            .bearer_auth(&self.settings.token)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .send()
            .await
            .map_err(|e| Error::Message(format!("GitHub {what} failed: {e}")))?;
        let status = res.status();
        if !status.is_success() {
            return Err(Error::Message(format!("GitHub {what} returned {status}")));
        }
        res.json::<Value>()
            .await
            .map_err(|e| Error::Message(format!("GitHub {what} response was not JSON: {e}")))
    }

    /// One page of issues matching `term`, newest first. `cursor` is the
    /// page number.
    ///
    /// # Errors
    /// On network, auth or rate-limit failures.
    pub async fn issues(&mut self, term: &str, cursor: Option<&str>) -> Result<Page> {
        let page: u32 = cursor.and_then(|c| c.parse().ok()).unwrap_or(1);
        let q = self.query(term, "is:issue");
        let page_param = page.to_string();
        let req = self.http.get(format!("{API_BASE}/search/issues")).query(&[
            ("q", q.as_str()),
            ("sort", "created"),
            ("order", "desc"),
            ("per_page", "100"),
            ("page", page_param.as_str()),
        ]);
        let body = self.send(req, "issue search").await?;
        let mut parsed = parse_issues(&body);
        // Search returns at most 10 pages.
        if parsed.items.len() >= 100 && page < 10 {
            parsed.next = Some((page + 1).to_string());
        }
        Ok(parsed)
    }

    /// One page of discussions matching `term`, newest first.
    ///
    /// # Errors
    /// On network, auth or rate-limit failures.
    pub async fn discussions(&mut self, term: &str, cursor: Option<&str>) -> Result<Page> {
        let q = self.query(term, "sort:created-desc");
        let req = self
            .http
            .post(format!("{API_BASE}/graphql"))
            .json(&json!({ "query": DISCUSSION_QUERY, "variables": { "q": q, "after": cursor } }));
        let body = self.send(req, "discussion search").await?;
        if let Some(errors) = body.get("errors") {
            return Err(Error::Message(format!(
                "GitHub discussion search failed: {errors}"
            )));
        }
        Ok(parse_discussions(&body))
    }
}

fn time(v: &Value, key: &str) -> Option<DateTime<Utc>> {
    let raw = v.get(key)?.as_str()?;
    Some(DateTime::parse_from_rfc3339(raw).ok()?.with_timezone(&Utc))
}

fn text(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

/// A REST issue search response as a page (the caller sets `next`).
#[must_use]
pub fn parse_issues(body: &Value) -> Page {
    let items = body
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|i| i.get("pull_request").is_none())
        .filter_map(|i| {
            let id = i.get("id")?.as_u64()?;
            let bot = i.pointer("/user/type").and_then(Value::as_str) == Some("Bot");
            Some(SourceItem {
                source: SOURCE,
                id: format!("gh_issue_{id}"),
                kind: ItemKind::Post,
                community: "issues".to_string(),
                title: i.get("title").and_then(Value::as_str).map(str::to_string),
                body: text(i, "body"),
                posted_at: time(i, "created_at")?,
                noise: bot,
            })
        })
        .collect();
    Page { items, next: None }
}

/// A GraphQL discussion search response as a page.
#[must_use]
pub fn parse_discussions(body: &Value) -> Page {
    let search = body.pointer("/data/search");
    let items = search
        .and_then(|s| s.get("nodes"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|d| {
            let id = d.get("id")?.as_str()?;
            let bot = d.pointer("/author/__typename").and_then(Value::as_str) == Some("Bot");
            Some(SourceItem {
                source: SOURCE,
                id: format!("gh_discussion_{id}"),
                kind: ItemKind::Post,
                community: "discussions".to_string(),
                title: d.get("title").and_then(Value::as_str).map(str::to_string),
                body: text(d, "body"),
                posted_at: time(d, "createdAt")?,
                noise: bot,
            })
        })
        .collect();
    let next = search
        .filter(|s| s.pointer("/pageInfo/hasNextPage").and_then(Value::as_bool) == Some(true))
        .and_then(|s| s.pointer("/pageInfo/endCursor"))
        .and_then(Value::as_str)
        .map(str::to_string);
    Page { items, next }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_issues_and_skips_pull_requests() {
        let body = json!({"items": [
            {"id": 11, "title": "Setup is too complicated", "body": "Too many options for a small team",
             "created_at": "2026-11-27T09:00:00Z", "user": {"login": "jane", "type": "User"}},
            {"id": 12, "title": "PR", "body": "", "created_at": "2026-11-27T09:00:00Z",
             "pull_request": {}, "user": {"type": "User"}},
            {"id": 13, "title": "Stale", "body": "", "created_at": "2026-11-27T09:00:00Z",
             "user": {"login": "stale[bot]", "type": "Bot"}}
        ]});
        let page = parse_issues(&body);
        assert_eq!(page.items.len(), 2);
        assert_eq!(page.items[0].id, "gh_issue_11");
        assert_eq!(page.items[0].community, "issues");
        assert!(!page.items[0].noise);
        assert!(page.items[1].noise, "bots are noise");
    }

    #[test]
    fn parses_discussions_with_a_cursor() {
        let body = json!({"data": {"search": {
            "pageInfo": {"hasNextPage": true, "endCursor": "Y3Vy"},
            "nodes": [{"id": "D_kw1", "title": "Simpler alternative?", "body": "Jira is overkill",
                       "createdAt": "2026-11-27T08:00:00Z", "author": {"__typename": "User"}}]
        }}});
        let page = parse_discussions(&body);
        assert_eq!(page.next.as_deref(), Some("Y3Vy"));
        assert_eq!(page.items[0].id, "gh_discussion_D_kw1");
        assert_eq!(page.items[0].community, "discussions");
    }
}
