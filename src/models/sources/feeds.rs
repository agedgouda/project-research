//! RSS and Atom feeds. Each topic lists the addresses it reads; an item is
//! filed under the host of its feed. Authors are never read.

use std::{net::IpAddr, sync::OnceLock, time::Duration};

use chrono::{DateTime, Utc};
use loco_rs::prelude::*;
use regex::Regex;
use reqwest::Url;

use super::{html_to_text, ItemKind, Page, SourceItem};
use crate::models::settings::PlainSettings;

pub const SOURCE: &str = "feeds";
/// Largest feed read.
const MAX_BYTES: usize = 5 * 1024 * 1024;
const MAX_REDIRECTS: usize = 5;

/// Whether a person may list `url`: https, and a public host name rather
/// than an IP address or a name on the server's own network.
#[must_use]
pub fn is_allowed(url: &str) -> bool {
    Url::parse(url).is_ok_and(|u| is_public(&u))
}

fn is_public(url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    url.scheme() == "https"
        && host.contains('.')
        && !host.starts_with('[')
        && host.parse::<IpAddr>().is_err()
        && ![".local", ".internal", ".localhost"]
            .iter()
            .any(|suffix| host.ends_with(suffix))
}

/// The feed's host, e.g. `mocoshow.com`.
#[must_use]
pub fn host(url: &str) -> String {
    Url::parse(url)
        .ok()
        .and_then(|u| {
            u.host_str()
                .map(|h| h.trim_start_matches("www.").to_string())
        })
        .unwrap_or_default()
}

pub struct FeedsClient {
    http: reqwest::Client,
}

impl FeedsClient {
    /// # Errors
    /// When the HTTP client cannot be built.
    pub fn new(settings: &PlainSettings) -> Result<Self> {
        let redirects = reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() <= MAX_REDIRECTS && is_public(attempt.url()) {
                attempt.follow()
            } else {
                attempt.stop()
            }
        });
        let http = reqwest::Client::builder()
            .user_agent(settings.user_agent.clone())
            .timeout(Duration::from_secs(20))
            .redirect(redirects)
            .build()
            .map_err(|e| Error::Message(format!("could not build HTTP client: {e}")))?;
        Ok(Self { http })
    }

    /// Every item the feed lists, newest first. Errors name only the host: a
    /// private feed's address can work as a key.
    ///
    /// # Errors
    /// On network failures, or when the reply is not a feed.
    pub async fn page(&self, url: &str) -> Result<Page> {
        let host = host(url);
        if !is_allowed(url) {
            return Err(Error::Message(format!("feed {host} is not allowed")));
        }
        let failed =
            |e: reqwest::Error| Error::Message(format!("feed {host} failed: {}", e.without_url()));
        let mut res = self.http.get(url).send().await.map_err(failed)?;
        let status = res.status();
        if !status.is_success() {
            return Err(Error::Message(format!("feed {host} returned {status}")));
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = res.chunk().await.map_err(failed)? {
            if bytes.len() + chunk.len() > MAX_BYTES {
                return Err(Error::Message(format!("feed {host} is too large")));
            }
            bytes.extend_from_slice(&chunk);
        }
        parse(&bytes, &host)
    }
}

/// A feed's items, newest first, filed under `host`.
///
/// # Errors
/// When `bytes` is not RSS or Atom.
pub fn parse(bytes: &[u8], host: &str) -> Result<Page> {
    let feed = feed_rs::parser::parse(bytes)
        .map_err(|e| Error::Message(format!("feed {host} could not be read: {e}")))?;
    let mut items: Vec<SourceItem> = feed
        .entries
        .into_iter()
        .map(|entry| {
            let content = entry.content.and_then(|c| c.body);
            let body = content
                .filter(|b| !b.trim().is_empty())
                .or_else(|| entry.summary.map(|s| s.content))
                .map(|b| text(&b))
                .unwrap_or_default();
            let title = entry
                .title
                .map(|t| text(&t.content))
                .filter(|t| !t.is_empty());
            SourceItem {
                source: SOURCE,
                id: format!("feed_{host}_{}", entry.id),
                kind: ItemKind::Post,
                community: host.to_string(),
                noise: title.is_none() && body.is_empty(),
                title,
                body,
                posted_at: entry
                    .published
                    .or(entry.updated)
                    .and_then(|t| DateTime::from_timestamp(t.timestamp().as_second(), 0))
                    .unwrap_or_else(Utc::now),
            }
        })
        .collect();
    items.sort_by_key(|i| std::cmp::Reverse(i.posted_at));
    Ok(Page { items, next: None })
}

/// Plain text, with a space wherever a block ends so words do not run
/// together.
fn text(html: &str) -> String {
    static BLOCK: OnceLock<Regex> = OnceLock::new();
    let block = BLOCK.get_or_init(|| {
        Regex::new(r"(?i)</?(p|br|div|li|ul|ol|h[1-6]|tr|td|blockquote|figcaption)\b[^>]*>")
            .unwrap_or_else(|e| unreachable!("built-in pattern: {e}"))
    });
    html_to_text(&block.replace_all(html, " "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_rss_and_atom() {
        let rss = br#"<?xml version="1.0"?><rss version="2.0"
            xmlns:content="http://purl.org/rss/1.0/modules/content/"
            xmlns:dc="http://purl.org/dc/elements/1.1/"><channel><title>News</title>
            <item><title>Older &amp; wiser</title><guid isPermaLink="false">https://x.test/?p=1</guid>
              <dc:creator>Jane Doe</dc:creator>
              <pubDate>Mon, 30 Nov 2026 10:00:00 +0000</pubDate>
              <description>Short</description>
              <content:encoded><![CDATA[<p class="a">Slow at Silver Diner</p><p class="b">Cold food</p>]]></content:encoded></item>
            <item><title>Newer</title><guid isPermaLink="false">https://x.test/?p=2</guid>
              <pubDate>Tue, 01 Dec 2026 10:00:00 +0000</pubDate>
              <description>Only an excerpt</description></item>
            </channel></rss>"#;
        let page = parse(rss, "x.test").unwrap();
        assert_eq!(page.next, None);
        assert_eq!(page.items[0].title.as_deref(), Some("Newer"));
        assert_eq!(page.items[0].body, "Only an excerpt");
        let older = &page.items[1];
        assert_eq!(older.id, "feed_x.test_https://x.test/?p=1");
        assert_eq!(older.title.as_deref(), Some("Older & wiser"));
        assert!(older.body.contains("Silver Diner"), "{}", older.body);
        assert!(!older.body.contains("DinerCold"), "{}", older.body);
        assert!(!older.searchable_text().contains("Jane"));

        let atom = br#"<?xml version="1.0"?><feed xmlns="http://www.w3.org/2005/Atom">
            <id>f</id><title>Alert</title><updated>2026-12-01T00:00:00Z</updated>
            <entry><id>tag:google.com,2013:1</id><title type="html">&lt;b&gt;Silver Diner&lt;/b&gt; opens</title>
              <published>2026-12-01T09:00:00Z</published><updated>2026-12-01T09:00:00Z</updated>
              <content type="html">A &lt;b&gt;diner&lt;/b&gt; story</content></entry></feed>"#;
        let page = parse(atom, "google.com").unwrap();
        assert_eq!(page.items[0].title.as_deref(), Some("Silver Diner opens"));
        assert_eq!(page.items[0].body, "A diner story");

        assert!(parse(b"<html>Not a feed</html>", "x.test").is_err());
    }

    #[test]
    fn allows_only_public_https_addresses() {
        assert!(is_allowed("https://mocoshow.com/feed/"));
        for bad in [
            "http://mocoshow.com/feed/",
            "https://localhost/feed",
            "https://127.0.0.1/feed",
            "https://[::1]/feed",
            "https://2130706433/feed",
            "https://db.internal/feed",
            "file:///etc/passwd",
            "mocoshow.com/feed",
        ] {
            assert!(!is_allowed(bad), "{bad}");
        }
        assert_eq!(host("https://www.mymcmedia.org/feed/"), "mymcmedia.org");
    }
}
