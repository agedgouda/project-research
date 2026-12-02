//! Where content comes from. Each source turns its own API into the same
//! [`SourceItem`], so filtering, summarising and saving are shared.
//!
//! Adding a source: write a client module with a `page` method that returns
//! items newest first, add it to [`SourceClient`], [`Feed`] and
//! [`feeds_for`], give it a settings block, and list it in
//! `topics::SOURCES`. Nothing after the fetch needs to change.
//!
//! Every source is read-only and uses an official API or a published feed.

pub mod bluesky;
pub mod feeds;
pub mod github;
pub mod hackernews;
pub mod inspections;
pub mod reddit;

use std::sync::OnceLock;

use chrono::{DateTime, Utc};
use loco_rs::prelude::*;
use regex::Regex;

use self::{
    bluesky::BlueskyClient,
    feeds::FeedsClient,
    github::{GitHubClient, GitHubKind},
    hackernews::HackerNewsClient,
    inspections::{InspectionsClient, Place},
    reddit::RedditClient,
};
use super::{keywords::search_terms, privacy::hash_item_id, settings::Settings, topics};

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

/// A post or comment from any source. Held in memory only while it is
/// filtered and summarised; only an anonymous summary is ever stored.
/// It carries no author: a source marks bots and deleted items as `noise`
/// instead.
#[derive(Debug, Clone)]
pub struct SourceItem {
    /// The source's key, e.g. `reddit` or `hackernews`.
    pub source: &'static str,
    /// The source's own id, prefixed so ids from different sources never
    /// collide. Only ever stored as a keyed hash.
    pub id: String,
    pub kind: ItemKind,
    /// Where on the source it was posted, e.g. a subreddit.
    pub community: String,
    /// The post title; for a comment, the thread title when the source gives it.
    pub title: Option<String>,
    pub body: String,
    pub posted_at: DateTime<Utc>,
    /// Deleted, removed, or written by a bot: skipped without summarising.
    pub noise: bool,
}

impl SourceItem {
    /// The text the keyword filter and classifier look at.
    #[must_use]
    pub fn searchable_text(&self) -> String {
        match (self.kind, &self.title) {
            (ItemKind::Post, Some(title)) => format!("{title}\n\n{}", self.body),
            _ => self.body.clone(),
        }
    }

    /// How the source is named to people, e.g. "Reddit".
    #[must_use]
    pub fn source_label(&self) -> &'static str {
        source_label(self.source)
    }

    /// How the community is usually written, e.g. "r/agency" or "Ask HN".
    #[must_use]
    pub fn community_label(&self) -> String {
        community_label(self.source, &self.community)
    }
}

#[must_use]
pub fn source_label(source: &str) -> &'static str {
    match source {
        reddit::SOURCE => "Reddit",
        hackernews::SOURCE => "Hacker News",
        bluesky::SOURCE => "Bluesky",
        github::SOURCE => "GitHub",
        feeds::SOURCE => "Feeds",
        inspections::SOURCE => "Food inspections",
        _ => "Unknown source",
    }
}

#[must_use]
pub fn community_label(source: &str, community: &str) -> String {
    match source {
        reddit::SOURCE => format!("r/{community}"),
        hackernews::SOURCE => hackernews::community_label(community).to_string(),
        bluesky::SOURCE => format!("\"{community}\""),
        github::SOURCE => github::community_label(community).to_string(),
        _ => community.to_string(),
    }
}

/// One newest-first page of items, and where the next older page starts.
#[derive(Debug, Clone)]
pub struct Page {
    pub items: Vec<SourceItem>,
    pub next: Option<String>,
}

/// One newest-first stream within a source.
#[derive(Debug, Clone)]
pub enum Feed {
    Reddit {
        subreddit: String,
        kind: ItemKind,
    },
    /// Every new Hacker News item, posts and comments together.
    HackerNews,
    /// Bluesky posts matching one keyword.
    Bluesky {
        term: String,
    },
    /// GitHub issues or discussions matching one keyword.
    GitHub {
        term: String,
        kind: GitHubKind,
    },
    /// One RSS or Atom feed.
    Rss {
        url: String,
    },
    /// One business's food inspections.
    Inspections {
        place: Place,
    },
}

impl Feed {
    /// For logs.
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::Reddit { subreddit, kind } => format!("reddit r/{subreddit} {}s", kind.as_str()),
            Self::HackerNews => "hackernews".to_string(),
            Self::Bluesky { term } => format!("bluesky \"{term}\""),
            Self::GitHub { term, kind } => format!("github {kind:?} \"{term}\""),
            // The host only: a private feed's address can work as a key.
            Self::Rss { url } => format!("feed {}", feeds::host(url)),
            Self::Inspections { place } => format!("inspections {}", place.name),
        }
    }
}

impl Feed {
    /// Its key on the Status page. Hashed, because a private feed's address
    /// can work as a key.
    #[must_use]
    pub fn status_key(&self, hash_key: &str) -> String {
        format!("read:{}", hash_item_id(hash_key, &format!("{self:?}")))
    }
}

pub enum SourceClient {
    Reddit(Box<RedditClient>),
    HackerNews(HackerNewsClient),
    Bluesky(BlueskyClient),
    GitHub(Box<GitHubClient>),
    Feeds(FeedsClient),
    Inspections(InspectionsClient),
}

/// Why `source` is off, when [`is_enabled`] says it is.
#[must_use]
pub fn off_reason(source: &str) -> &'static str {
    match source {
        reddit::SOURCE => "set REDDIT_CLIENT_ID and REDDIT_CLIENT_SECRET to read it",
        hackernews::SOURCE => "settings.hackernews.enabled is false",
        bluesky::SOURCE => "settings.bluesky.enabled is false",
        github::SOURCE => "set GITHUB_TOKEN to read it",
        feeds::SOURCE => "settings.feeds.enabled is false",
        inspections::SOURCE => "settings.inspections.enabled is false",
        _ => "not a known source",
    }
}

fn skip_note(source: &str) -> String {
    format!("{}: {}", source_label(source), off_reason(source))
}

/// The sources that are switched on and configured, and a reason for each
/// one that is not.
///
/// # Errors
/// When an HTTP client cannot be built.
pub fn enabled(settings: &Settings) -> Result<(Vec<SourceClient>, Vec<String>)> {
    let mut clients = Vec::new();
    let mut skipped = Vec::new();
    if settings.reddit.is_configured() {
        clients.push(SourceClient::Reddit(Box::new(RedditClient::new(
            &settings.reddit,
        )?)));
    } else {
        skipped.push(skip_note(reddit::SOURCE));
    }
    if settings.hackernews.enabled {
        clients.push(SourceClient::HackerNews(HackerNewsClient::new(
            &settings.hackernews,
        )?));
    } else {
        skipped.push(skip_note(hackernews::SOURCE));
    }
    if settings.bluesky.enabled {
        clients.push(SourceClient::Bluesky(BlueskyClient::new(
            &settings.bluesky,
        )?));
    } else {
        skipped.push(skip_note(bluesky::SOURCE));
    }
    if settings.github.is_configured() {
        clients.push(SourceClient::GitHub(Box::new(GitHubClient::new(
            &settings.github,
        )?)));
    } else {
        skipped.push(skip_note(github::SOURCE));
    }
    if settings.feeds.enabled {
        clients.push(SourceClient::Feeds(FeedsClient::new(&settings.feeds)?));
    } else {
        skipped.push(skip_note(feeds::SOURCE));
    }
    if settings.inspections.enabled {
        clients.push(SourceClient::Inspections(InspectionsClient::new(
            &settings.inspections,
        )?));
    } else {
        skipped.push(skip_note(inspections::SOURCE));
    }
    Ok((clients, skipped))
}

/// Whether `source` is switched on and configured.
#[must_use]
pub fn is_enabled(settings: &Settings, source: &str) -> bool {
    match source {
        reddit::SOURCE => settings.reddit.is_configured(),
        hackernews::SOURCE => settings.hackernews.enabled,
        bluesky::SOURCE => settings.bluesky.enabled,
        github::SOURCE => settings.github.is_configured(),
        feeds::SOURCE => settings.feeds.enabled,
        inspections::SOURCE => settings.inspections.enabled,
        _ => false,
    }
}

/// The feeds `source` must read for these topics, each with the indexes
/// (into `topics`) of the topics that want its items.
#[must_use]
pub fn feeds_for(source: &str, topics: &[topics::Model]) -> Vec<(Feed, Vec<usize>)> {
    let readers: Vec<usize> = (0..topics.len())
        .filter(|&i| topics[i].reads(source))
        .collect();
    if readers.is_empty() {
        return vec![];
    }
    let mut feeds: Vec<(Feed, Vec<usize>)> = Vec::new();
    match source {
        reddit::SOURCE => {
            let mut subs: Vec<String> = Vec::new();
            for &i in &readers {
                for sub in topics[i].subreddits() {
                    if !subs.iter().any(|s| s.eq_ignore_ascii_case(&sub)) {
                        subs.push(sub);
                    }
                }
            }
            for sub in subs {
                let wanted: Vec<usize> = readers
                    .iter()
                    .copied()
                    .filter(|&i| {
                        topics[i]
                            .subreddits()
                            .iter()
                            .any(|s| s.eq_ignore_ascii_case(&sub))
                    })
                    .collect();
                for kind in [ItemKind::Post, ItemKind::Comment] {
                    feeds.push((
                        Feed::Reddit {
                            subreddit: sub.clone(),
                            kind,
                        },
                        wanted.clone(),
                    ));
                }
            }
        }
        hackernews::SOURCE => feeds.push((Feed::HackerNews, readers)),
        feeds::SOURCE => {
            for (url, wanted) in lines_wanted(topics, &readers, topics::Model::feeds) {
                feeds.push((Feed::Rss { url }, wanted));
            }
        }
        inspections::SOURCE => {
            for (line, wanted) in lines_wanted(topics, &readers, topics::Model::inspections) {
                if let Some(place) = Place::parse(&line) {
                    feeds.push((Feed::Inspections { place }, wanted));
                }
            }
        }
        bluesky::SOURCE | github::SOURCE => {
            // An item found by one topic's keyword may fit another topic too,
            // so every reading topic looks at every search's results.
            let mut terms: Vec<String> = Vec::new();
            for &i in &readers {
                for term in search_terms(&topics[i].keywords()) {
                    if !terms.iter().any(|t| t.eq_ignore_ascii_case(&term)) {
                        terms.push(term);
                    }
                }
            }
            for term in terms {
                if source == bluesky::SOURCE {
                    feeds.push((Feed::Bluesky { term }, readers.clone()));
                } else {
                    for kind in [GitHubKind::Issues, GitHubKind::Discussions] {
                        feeds.push((
                            Feed::GitHub {
                                term: term.clone(),
                                kind,
                            },
                            readers.clone(),
                        ));
                    }
                }
            }
        }
        _ => {}
    }
    feeds
}

/// Each distinct line the topics in `readers` list, with the topics that
/// list it.
fn lines_wanted(
    topics: &[topics::Model],
    readers: &[usize],
    lines: fn(&topics::Model) -> Vec<String>,
) -> Vec<(String, Vec<usize>)> {
    let mut out: Vec<(String, Vec<usize>)> = Vec::new();
    for &i in readers {
        for line in lines(&topics[i]) {
            match out.iter_mut().find(|(l, _)| *l == line) {
                Some((_, wanted)) => wanted.push(i),
                None => out.push((line, vec![i])),
            }
        }
    }
    out
}

/// Every (source, community) a topic reads from enabled sources, for filter
/// lists.
#[must_use]
pub fn communities_for(settings: &Settings, topic: &topics::Model) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for source in topic.sources() {
        if !is_enabled(settings, &source) {
            continue;
        }
        let names: Vec<String> = match source.as_str() {
            reddit::SOURCE => topic.subreddits(),
            hackernews::SOURCE => hackernews::COMMUNITIES
                .iter()
                .map(|c| (*c).to_string())
                .collect(),
            bluesky::SOURCE => search_terms(&topic.keywords()),
            github::SOURCE => github::COMMUNITIES
                .iter()
                .map(|c| (*c).to_string())
                .collect(),
            feeds::SOURCE => {
                let mut hosts: Vec<String> = Vec::new();
                for url in topic.feeds() {
                    let host = feeds::host(&url);
                    if !hosts.contains(&host) {
                        hosts.push(host);
                    }
                }
                hosts
            }
            inspections::SOURCE if !topic.inspections().is_empty() => {
                vec![inspections::COMMUNITY.to_string()]
            }
            _ => vec![],
        };
        out.extend(names.into_iter().map(|n| (source.clone(), n)));
    }
    out
}

impl SourceClient {
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::Reddit(_) => reddit::SOURCE,
            Self::HackerNews(_) => hackernews::SOURCE,
            Self::Bluesky(_) => bluesky::SOURCE,
            Self::GitHub(_) => github::SOURCE,
            Self::Feeds(_) => feeds::SOURCE,
            Self::Inspections(_) => inspections::SOURCE,
        }
    }

    /// Pages to walk back per feed when no already-seen item is reached.
    #[must_use]
    pub fn max_pages(&self) -> u32 {
        match self {
            Self::Reddit(c) => c.max_pages(),
            Self::HackerNews(c) => c.max_pages(),
            Self::Bluesky(c) => c.max_pages(),
            Self::GitHub(c) => c.max_pages(),
            // Everything comes in one page.
            Self::Feeds(_) | Self::Inspections(_) => 1,
        }
    }

    /// One page of `feed`, newest first, starting at `cursor` (`None` for
    /// the newest).
    ///
    /// # Errors
    /// On network, auth or rate-limit failures.
    pub async fn page(&mut self, feed: &Feed, cursor: Option<&str>) -> Result<Page> {
        match (self, feed) {
            (Self::Reddit(c), Feed::Reddit { subreddit, kind }) => {
                c.listing(subreddit, *kind, cursor).await
            }
            (Self::HackerNews(c), Feed::HackerNews) => c.page(cursor).await,
            (Self::Bluesky(c), Feed::Bluesky { term }) => c.search(term, cursor).await,
            (Self::GitHub(c), Feed::GitHub { term, kind }) => match kind {
                GitHubKind::Issues => c.issues(term, cursor).await,
                GitHubKind::Discussions => c.discussions(term, cursor).await,
            },
            (Self::Feeds(c), Feed::Rss { url }) => c.page(url).await,
            (Self::Inspections(c), Feed::Inspections { place }) => c.page(place).await,
            (_, feed) => Err(Error::Message(format!(
                "feed {} does not belong to this source",
                feed.label()
            ))),
        }
    }
}

/// Plain text from the small subset of HTML that APIs put in post bodies:
/// paragraphs, links, emphasis, code and character entities.
#[must_use]
pub fn html_to_text(html: &str) -> String {
    static TAG: OnceLock<Regex> = OnceLock::new();
    static ENTITY: OnceLock<Regex> = OnceLock::new();
    let tag = TAG.get_or_init(|| {
        Regex::new(r"<[^>]*>").unwrap_or_else(|e| unreachable!("built-in pattern: {e}"))
    });
    let entity = ENTITY.get_or_init(|| {
        Regex::new(r"&(#x[0-9a-fA-F]+|#[0-9]+|[a-zA-Z]+);")
            .unwrap_or_else(|e| unreachable!("built-in pattern: {e}"))
    });
    let text = html.replace("<p>", "\n\n").replace("<br>", "\n");
    let text = tag.replace_all(&text, "");
    let text = entity.replace_all(&text, |caps: &regex::Captures<'_>| {
        let name = &caps[1];
        let decoded = if let Some(hex) = name.strip_prefix("#x") {
            u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
        } else if let Some(dec) = name.strip_prefix('#') {
            dec.parse::<u32>().ok().and_then(char::from_u32)
        } else {
            match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                _ => None,
            }
        };
        decoded.map_or_else(|| caps[0].to_string(), String::from)
    });
    text.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_api_html_into_text() {
        assert_eq!(
            html_to_text(
                "We tried Asana.<p>It&#x27;s &quot;too much&quot; &amp; slow <i>for us</i>."
            ),
            "We tried Asana.\n\nIt's \"too much\" & slow for us."
        );
        assert_eq!(html_to_text("&unknown; stays"), "&unknown; stays");
    }

    #[test]
    fn labels_sources_and_communities() {
        assert_eq!(community_label("reddit", "agency"), "r/agency");
        assert_eq!(community_label("hackernews", "ask"), "Ask HN");
        assert_eq!(source_label("hackernews"), "Hacker News");
    }
}
