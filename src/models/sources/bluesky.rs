//! Bluesky through its official API (<https://docs.bsky.app>).
//!
//! Bluesky has no communities, so it is searched by each plain keyword,
//! newest first, and a summary is filed under the keyword that found it.
//! Uses the public API, or signs in with an app password when one is set.

use std::time::Duration;

use chrono::{DateTime, Utc};
use loco_rs::prelude::*;
use serde_json::{json, Value};

use super::{ItemKind, Page, SourceItem};
use crate::models::settings::BlueskySettings;

pub const SOURCE: &str = "bluesky";
const PUBLIC_API: &str = "https://public.api.bsky.app/xrpc";
const PDS_API: &str = "https://bsky.social/xrpc";

pub struct BlueskyClient {
    http: reqwest::Client,
    settings: BlueskySettings,
    terms: Vec<String>,
    session: Option<String>,
}

impl BlueskyClient {
    /// # Errors
    /// When the HTTP client cannot be built.
    pub fn new(settings: &BlueskySettings, terms: Vec<String>) -> Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(settings.user_agent.clone())
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|e| Error::Message(format!("could not build HTTP client: {e}")))?;
        Ok(Self {
            http,
            settings: settings.clone(),
            terms,
            session: None,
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

    fn signs_in(&self) -> bool {
        !self.settings.handle.is_empty() && !self.settings.app_password.is_empty()
    }

    async fn access_token(&mut self) -> Result<Option<String>> {
        if !self.signs_in() {
            return Ok(None);
        }
        if let Some(token) = &self.session {
            return Ok(Some(token.clone()));
        }
        let res = self
            .http
            .post(format!("{PDS_API}/com.atproto.server.createSession"))
            .json(&json!({
                "identifier": self.settings.handle,
                "password": self.settings.app_password,
            }))
            .send()
            .await
            .map_err(|e| Error::Message(format!("Bluesky sign-in failed: {e}")))?;
        let status = res.status();
        if !status.is_success() {
            return Err(Error::Message(format!("Bluesky sign-in returned {status}")));
        }
        let body: Value = res
            .json()
            .await
            .map_err(|e| Error::Message(format!("Bluesky sign-in response was not JSON: {e}")))?;
        let token = body
            .get("accessJwt")
            .and_then(Value::as_str)
            .ok_or_else(|| Error::Message("Bluesky sign-in gave no token".to_string()))?
            .to_string();
        self.session = Some(token.clone());
        Ok(Some(token))
    }

    /// Up to 100 posts matching `term`, newest first, from `cursor`.
    ///
    /// # Errors
    /// On network or API failures.
    pub async fn search(&mut self, term: &str, cursor: Option<&str>) -> Result<Page> {
        let token = self.access_token().await?;
        let base = if token.is_some() { PDS_API } else { PUBLIC_API };
        let mut query = vec![("q", term), ("sort", "latest"), ("limit", "100")];
        if !self.settings.lang.is_empty() {
            query.push(("lang", self.settings.lang.as_str()));
        }
        if let Some(cursor) = cursor {
            query.push(("cursor", cursor));
        }
        let mut req = self
            .http
            .get(format!("{base}/app.bsky.feed.searchPosts"))
            .query(&query);
        if let Some(token) = &token {
            req = req.bearer_auth(token);
        }
        let res = req
            .send()
            .await
            .map_err(|e| Error::Message(format!("Bluesky search failed: {e}")))?;
        let status = res.status();
        if !status.is_success() {
            return Err(Error::Message(format!("Bluesky search returned {status}")));
        }
        let body: Value = res
            .json()
            .await
            .map_err(|e| Error::Message(format!("Bluesky search response was not JSON: {e}")))?;
        Ok(parse_search(&body, term))
    }
}

/// A search response as a page; each post is filed under `term`.
#[must_use]
pub fn parse_search(body: &Value, term: &str) -> Page {
    let items = body
        .get("posts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|post| parse_post(post, term))
        .collect::<Vec<_>>();
    // The search returns a cursor even on its last page; stop at a short page.
    let next = (items.len() >= 100)
        .then(|| {
            body.get("cursor")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .flatten();
    Page { items, next }
}

fn parse_post(post: &Value, term: &str) -> Option<SourceItem> {
    let uri = post.get("uri")?.as_str()?;
    let record = post.get("record")?;
    let text = record.get("text").and_then(Value::as_str).unwrap_or("");
    let when = record
        .get("createdAt")
        .or_else(|| post.get("indexedAt"))
        .and_then(Value::as_str)?;
    let posted_at = DateTime::parse_from_rfc3339(when).ok()?.with_timezone(&Utc);
    let kind = if record.get("reply").is_some() {
        ItemKind::Comment
    } else {
        ItemKind::Post
    };
    Some(SourceItem {
        source: SOURCE,
        id: format!("bsky_{uri}"),
        kind,
        community: term.to_string(),
        title: None,
        body: text.to_string(),
        posted_at,
        noise: text.trim().is_empty(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_posts_and_replies() {
        let body = json!({"cursor": "c1", "posts": [
            {"uri": "at://did:plc:abc/app.bsky.feed.post/1", "author": {"handle": "jane.bsky.social"},
             "record": {"text": "Asana is too complicated for our tiny team", "createdAt": "2026-11-27T10:15:00Z"},
             "indexedAt": "2026-11-27T10:15:02Z"},
            {"uri": "at://did:plc:def/app.bsky.feed.post/2", "author": {"handle": "sam.bsky.social"},
             "record": {"text": "Same here", "createdAt": "2026-11-27T10:20:00Z",
                        "reply": {"root": {}, "parent": {}}}}
        ]});
        let page = parse_search(&body, "too complicated");
        assert_eq!(page.items.len(), 2);
        assert_eq!(page.next, None, "a short page is the last one");
        let post = &page.items[0];
        assert_eq!(post.id, "bsky_at://did:plc:abc/app.bsky.feed.post/1");
        assert_eq!(post.kind, ItemKind::Post);
        assert_eq!(post.community, "too complicated");
        assert_eq!(page.items[1].kind, ItemKind::Comment);
    }
}
