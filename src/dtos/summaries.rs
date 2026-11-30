//! The JSON shapes for summaries, shared by the web pages and the public API.
//! Entities never go on the wire directly.
//!
//! A summary describes a piece of content, never a person: there is no
//! username, link, source id, title or text from the source.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::models::_entities::summaries;

type Timestamp = chrono::DateTime<chrono::FixedOffset>;

/// One row of the summary list.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct SummaryItem {
    #[ts(type = "number")]
    pub id: i64,
    #[ts(type = "number")]
    pub topic_id: i64,
    /// The site, e.g. `reddit`.
    pub source: String,
    /// The community within the source, e.g. the subreddit for Reddit.
    pub community: String,
    /// `post` or `comment`.
    pub kind: String,
    /// When the content was posted, rounded down to the hour.
    pub posted_at: Timestamp,
    /// The main category.
    pub category: String,
    /// Every category, the main one first.
    pub categories: Vec<String>,
    pub current_tool: Option<String>,
    pub segment: String,
    #[ts(type = "number")]
    pub relevance: i64,
    pub summary: String,
}

impl From<summaries::Model> for SummaryItem {
    fn from(m: summaries::Model) -> Self {
        let categories = m.categories();
        Self {
            id: m.id,
            topic_id: m.topic_id,
            source: m.source,
            community: m.community,
            kind: m.kind,
            posted_at: m.posted_at,
            category: m.category,
            categories,
            current_tool: m.current_tool,
            segment: m.segment,
            relevance: m.relevance,
            summary: m.summary,
        }
    }
}

/// Every stored field of a summary.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct SummaryDetail {
    #[ts(type = "number")]
    pub id: i64,
    #[ts(type = "number")]
    pub topic_id: i64,
    /// The site, e.g. `reddit`.
    pub source: String,
    /// The community within the source, e.g. the subreddit for Reddit.
    pub community: String,
    /// `post` or `comment`.
    pub kind: String,
    /// When the content was posted, rounded down to the hour.
    pub posted_at: Timestamp,
    /// When this app saved the summary.
    pub created_at: Timestamp,
    /// The main category.
    pub category: String,
    /// Every category, the main one first.
    pub categories: Vec<String>,
    /// A short, general phrase for the main problem or need.
    pub theme: String,
    pub current_tool: Option<String>,
    pub pain_points: Vec<String>,
    pub segment: String,
    /// A band: `solo`, `2-10`, `11-50`, `51+` or `unknown`.
    pub team_size: String,
    #[ts(type = "number")]
    pub relevance: i64,
    pub summary: String,
}

impl From<summaries::Model> for SummaryDetail {
    fn from(m: summaries::Model) -> Self {
        let categories = m.categories();
        let pain_points = m.pain_points();
        Self {
            id: m.id,
            topic_id: m.topic_id,
            source: m.source,
            community: m.community,
            kind: m.kind,
            posted_at: m.posted_at,
            created_at: m.created_at,
            category: m.category,
            categories,
            theme: m.theme,
            current_tool: m.current_tool,
            pain_points,
            segment: m.segment,
            team_size: m.team_size,
            relevance: m.relevance,
            summary: m.summary,
        }
    }
}

/// The public list response.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct ComplaintList {
    pub items: Vec<SummaryDetail>,
    #[ts(type = "number")]
    pub total: u64,
    #[ts(type = "number")]
    pub limit: u64,
    #[ts(type = "number")]
    pub offset: u64,
}
