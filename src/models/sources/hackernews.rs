//! Hacker News through its official API (<https://github.com/HackerNews/API>).
//!
//! Read-only and needs no credentials. Items have increasing ids, so the
//! newest items are read by walking down from the current highest id; the
//! fetch run stops at the first page that reaches already-seen items.

use std::time::Duration;

use chrono::{TimeZone, Utc};
use loco_rs::prelude::*;
use serde_json::Value;

use super::{html_to_text, ItemKind, Page, SourceItem};
use crate::models::settings::HackerNewsSettings;

pub const SOURCE: &str = "hackernews";
const API_BASE: &str = "https://hacker-news.firebaseio.com/v0";
/// Items read per page.
const PAGE_SIZE: u64 = 100;

/// The communities summaries are filed under.
pub const COMMUNITIES: &[&str] = &["ask", "show", "stories", "comments"];

#[must_use]
pub fn community_label(community: &str) -> &str {
    match community {
        "ask" => "Ask HN",
        "show" => "Show HN",
        "stories" => "Stories",
        "comments" => "Comments",
        other => other,
    }
}

pub struct HackerNewsClient {
    http: reqwest::Client,
    settings: HackerNewsSettings,
}

impl HackerNewsClient {
    /// # Errors
    /// When the HTTP client cannot be built.
    pub fn new(settings: &HackerNewsSettings) -> Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(settings.user_agent.clone())
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|e| Error::Message(format!("could not build HTTP client: {e}")))?;
        Ok(Self {
            http,
            settings: settings.clone(),
        })
    }

    #[must_use]
    pub fn max_pages(&self) -> u32 {
        self.settings.max_pages
    }

    async fn get(&self, path: &str) -> Result<Value> {
        let res = self
            .http
            .get(format!("{API_BASE}{path}"))
            .send()
            .await
            .map_err(|e| Error::Message(format!("Hacker News request {path} failed: {e}")))?;
        let status = res.status();
        if !status.is_success() {
            return Err(Error::Message(format!(
                "Hacker News request {path} returned {status}"
            )));
        }
        res.json::<Value>().await.map_err(|e| {
            Error::Message(format!("Hacker News response for {path} was not JSON: {e}"))
        })
    }

    /// Up to [`PAGE_SIZE`] items, newest first, from id `cursor` downwards
    /// (from the newest item when `cursor` is `None`).
    ///
    /// # Errors
    /// When the newest id cannot be read. A single item that fails to load
    /// is skipped and logged.
    pub async fn page(&self, cursor: Option<&str>) -> Result<Page> {
        let start = match cursor.and_then(|c| c.parse::<u64>().ok()) {
            Some(id) => id,
            None => self.get("/maxitem.json").await?.as_u64().ok_or_else(|| {
                Error::Message("Hacker News maxitem was not a number".to_string())
            })?,
        };
        let end = start.saturating_sub(PAGE_SIZE);
        let mut items = Vec::new();
        let mut failed = 0_u32;
        for id in (end + 1..=start).rev() {
            match self.get(&format!("/item/{id}.json")).await {
                Ok(v) => items.extend(parse_item(&v)),
                Err(_) => failed += 1,
            }
        }
        if failed > 0 {
            tracing::warn!(failed, "some Hacker News items could not be loaded");
        }
        Ok(Page {
            items,
            next: (end > 0).then(|| end.to_string()),
        })
    }
}

/// A story or comment as a [`SourceItem`]; `None` for jobs, polls and
/// anything without an id or time.
#[must_use]
pub fn parse_item(v: &Value) -> Option<SourceItem> {
    let id = v.get("id")?.as_u64()?;
    let posted_at = Utc.timestamp_opt(v.get("time")?.as_i64()?, 0).single()?;
    let text = v
        .get("text")
        .and_then(Value::as_str)
        .map(html_to_text)
        .unwrap_or_default();
    let noise = v.get("deleted").and_then(Value::as_bool).unwrap_or(false)
        || v.get("dead").and_then(Value::as_bool).unwrap_or(false);
    let (kind, community, title) = match v.get("type")?.as_str()? {
        "story" => {
            let title = v.get("title").and_then(Value::as_str).map(str::to_string);
            let t = title.as_deref().unwrap_or("");
            let community = if t.starts_with("Ask HN") {
                "ask"
            } else if t.starts_with("Show HN") {
                "show"
            } else {
                "stories"
            };
            (ItemKind::Post, community, title)
        }
        "comment" => (ItemKind::Comment, "comments", None),
        _ => return None,
    };
    Some(SourceItem {
        source: SOURCE,
        id: format!("hn_{id}"),
        kind,
        community: community.to_string(),
        title,
        body: text,
        posted_at,
        noise,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_stories_and_comments() {
        let ask = parse_item(&json!({"id": 1, "type": "story", "by": "pg", "time": 1_764_000_000,
            "title": "Ask HN: Simple PM tool for a 4-person agency?", "text": "Jira is &quot;too much&quot;."}))
        .unwrap();
        assert_eq!(ask.id, "hn_1");
        assert_eq!(ask.kind, ItemKind::Post);
        assert_eq!(ask.community, "ask");
        assert_eq!(ask.body, "Jira is \"too much\".");
        assert!(!ask.noise);

        let comment = parse_item(
            &json!({"id": 2, "type": "comment", "by": "x", "time": 1_764_000_100,
            "parent": 1, "text": "We moved off ClickUp<p>Much calmer now"}),
        )
        .unwrap();
        assert_eq!(comment.kind, ItemKind::Comment);
        assert_eq!(comment.community, "comments");
        assert_eq!(comment.title, None);
        assert_eq!(comment.body, "We moved off ClickUp\n\nMuch calmer now");

        let link = parse_item(
            &json!({"id": 3, "type": "story", "time": 1, "title": "Show HN: My tool",
            "url": "https://example.com"}),
        )
        .unwrap();
        assert_eq!(link.community, "show");
        assert_eq!(link.body, "");
    }

    #[test]
    fn skips_jobs_and_flags_deleted_items() {
        assert!(
            parse_item(&json!({"id": 4, "type": "job", "time": 1, "title": "Hiring"})).is_none()
        );
        let dead =
            parse_item(&json!({"id": 5, "type": "comment", "time": 1, "dead": true})).unwrap();
        assert!(dead.noise);
        let deleted =
            parse_item(&json!({"id": 6, "type": "comment", "time": 1, "deleted": true})).unwrap();
        assert!(deleted.noise);
    }
}
