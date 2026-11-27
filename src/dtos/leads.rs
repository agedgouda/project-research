//! The JSON shapes for leads, shared by the web pages and the public API.
//! Entities never go on the wire directly.
//!
//! None of these carry anything that identifies a Reddit user: no username,
//! link, Reddit id, title or post text. The internal `item_hash` is not
//! exposed either.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::models::_entities::leads;

type Timestamp = chrono::DateTime<chrono::FixedOffset>;

/// One row of the lead list.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct LeadSummary {
    #[ts(type = "number")]
    pub id: i64,
    pub kind: String,
    pub subreddit: String,
    /// When it was posted, rounded down to the hour.
    pub created_at: Timestamp,
    pub current_tool: Option<String>,
    pub category: String,
    pub work_type: String,
    #[ts(type = "number")]
    pub fit_score: i64,
    pub summary: String,
    pub status: String,
}

impl From<leads::Model> for LeadSummary {
    fn from(m: leads::Model) -> Self {
        Self {
            id: m.id,
            kind: m.kind,
            subreddit: m.subreddit,
            created_at: m.created_at,
            current_tool: m.current_tool,
            category: m.category,
            work_type: m.work_type,
            fit_score: m.fit_score,
            summary: m.summary,
            status: m.status,
        }
    }
}

/// Every stored field of a lead.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct LeadDetail {
    #[ts(type = "number")]
    pub id: i64,
    pub kind: String,
    pub subreddit: String,
    /// When it was posted, rounded down to the hour.
    pub created_at: Timestamp,
    pub fetched_at: Timestamp,
    pub updated_at: Timestamp,
    pub category: String,
    pub current_tool: Option<String>,
    pub pain_points: Vec<String>,
    pub work_type: String,
    pub team_size: Option<String>,
    #[ts(type = "number")]
    pub fit_score: i64,
    pub summary: String,
    pub suggested_angle: String,
    pub status: String,
    pub notes: Option<String>,
}

impl From<leads::Model> for LeadDetail {
    fn from(m: leads::Model) -> Self {
        let pain_points = m.pain_points();
        Self {
            id: m.id,
            kind: m.kind,
            subreddit: m.subreddit,
            created_at: m.created_at,
            fetched_at: m.fetched_at,
            updated_at: m.updated_at,
            category: m.category,
            current_tool: m.current_tool,
            pain_points,
            work_type: m.work_type,
            team_size: m.team_size,
            fit_score: m.fit_score,
            summary: m.summary,
            suggested_angle: m.suggested_angle,
            status: m.status,
            notes: m.notes,
        }
    }
}

/// The public list response.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct ComplaintList {
    pub items: Vec<LeadDetail>,
    #[ts(type = "number")]
    pub total: u64,
    #[ts(type = "number")]
    pub limit: u64,
    #[ts(type = "number")]
    pub offset: u64,
}
