//! Helpers shared by the request tests. Secrets are generated per test run
//! and passed in through the environment variables the test config reads;
//! none are written to any file.

use chrono::{TimeZone, Utc};
use loco_rs::app::AppContext;
use project_research::models::{
    classifier::{Category, Classification, Segment, TeamSize},
    reddit::{ItemKind, RedditItem},
    summaries,
};

/// Fields that would identify a person or an item, or that would make a
/// summary look like a sales lead. None may appear in a response.
pub const FORBIDDEN_FIELDS: &[&str] = &[
    "author",
    "username",
    "url",
    "permalink",
    "reddit_id",
    "item_hash",
    "title",
    "body",
    "status",
    "notes",
    "suggested_angle",
    "fit_score",
];

/// A fresh random secret, set as `var` for the app the test is about to boot.
pub fn runtime_secret(var: &str) -> String {
    let secret = loco_rs::hash::random_string(48);
    std::env::set_var(var, &secret);
    secret
}

pub fn clear_secret(var: &str) {
    std::env::remove_var(var);
}

pub struct SummarySpec<'a> {
    /// A word put in the summary so a test can find this summary by search.
    pub label: &'a str,
    pub community: &'a str,
    pub category: Category,
    pub relevance: i64,
    pub day: u32,
}

pub async fn create_summary(ctx: &AppContext, spec: SummarySpec<'_>) -> summaries::Model {
    let reddit_id = format!("t3_{}", spec.label);
    let item = RedditItem {
        reddit_id: reddit_id.clone(),
        kind: ItemKind::Post,
        subreddit: spec.community.to_string(),
        title: Some("Asana is too complicated".to_string()),
        body: "We are a 4 person agency. Email me at jane@example.com, u/jane_pm".to_string(),
        author: "jane_pm".to_string(),
        created_at: Utc
            .with_ymd_and_hms(2026, 11, spec.day, 12, 34, 56)
            .single()
            .expect("valid date"),
    };
    let classification = Classification {
        category: spec.category,
        current_tool: Some("Asana".to_string()),
        pain_points: vec!["too many settings".to_string(), "ask u/jane_pm".to_string()],
        segment: Segment::Agency,
        team_size: TeamSize::Small,
        relevance: spec.relevance,
        summary: format!(
            "A small agency ({}) finds Asana heavy. Contact jane@example.com.",
            spec.label
        ),
    };
    summaries::Model::create_from(&ctx.db, &item, &classification)
        .await
        .expect("summary saved")
}

/// Fails the test if `json` contains any identifying field or value.
pub fn assert_anonymous(json: &serde_json::Value) {
    let text = json.to_string();
    for field in FORBIDDEN_FIELDS {
        assert!(
            !text.contains(&format!("\"{field}\"")),
            "response exposes `{field}`: {text}"
        );
    }
    for leaked in ["jane_pm", "jane@example.com", "reddit.com"] {
        assert!(!text.contains(leaked), "response leaks `{leaked}`: {text}");
    }
}
