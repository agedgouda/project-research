//! Moves the single setup that existed before topics into topic #1,
//! "PM tools too complex", and makes every table topic-aware.
//!
//! - Topic #1 gets the keywords and subreddits that used to be in the config
//!   files, and every source.
//! - Its categories start as the two that used to be fixed: `too_complex` and
//!   `no_tool`.
//! - `summaries`, `seen_items` and `prompts` are rebuilt with a `topic_id`;
//!   existing rows go to topic #1. `summaries` also gains `theme`, the
//!   free-form theme categories are proposed from.
//!
//! SQLite cannot add a foreign-key column with a default, so each table is
//! rebuilt and its rows copied across.

use loco_rs::schema::*;
use sea_orm_migration::{
    prelude::*,
    sea_orm::{ConnectionTrait, DbBackend, Statement},
};
use serde_json::json;

#[derive(DeriveMigrationName)]
pub struct Migration;

const SUBREDDITS: &[&str] = &[
    "projectmanagement",
    "agency",
    "smallbusiness",
    "freelance",
    "consulting",
    "Entrepreneur",
    "marketing",
    "asana",
    "mondaydotcom",
    "clickup",
    "trello",
    "notion",
];

const KEYWORDS: &[&str] = &[
    "too complicated",
    "too complex",
    "overcomplicated",
    "over complicated",
    "overwhelming",
    "overkill",
    "too many features",
    "steep learning curve",
    "learning curve",
    "looking for a simple",
    "looking for something simple",
    "simple project management",
    "simpler alternative",
    "need a project management tool",
    "need a pm tool",
    "recommend a project management",
    "project management software recommendation",
    "managing everything in spreadsheets",
    "managing projects in spreadsheets",
    "using spreadsheets to manage",
    "what do you use to manage projects",
    "how do you manage projects",
    "how do you keep track of projects",
    "re:switch(ing|ed)? (away )?from (asana|monday|clickup|jira|trello|notion|wrike|basecamp)",
    "re:(asana|monday|clickup|jira|notion|wrike) (is|feels|seems) (too )?(complicated|complex|bloated|overwhelming|clunky)",
    "re:(alternative|replacement)s? (to|for) (asana|monday|clickup|jira|trello|notion|wrike)",
    "re:(don't|do not|dont) (have|use) (a|any) (project management|pm) (tool|system|software)",
];

const CATEGORIES: &[(&str, &str, &str)] = &[
    (
        "too_complex",
        "Too complex",
        "The content says a project management tool is too complicated, heavy or hard to learn.",
    ),
    (
        "no_tool",
        "No tool yet",
        "The content describes having no PM tool yet (or juggling spreadsheets, email, notes) and wanting one.",
    ),
];

async fn exec(m: &SchemaManager<'_>, sql: &str) -> Result<(), DbErr> {
    m.get_connection().execute_unprepared(sql).await?;
    Ok(())
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        let db = m.get_connection();

        db.execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT INTO topics (id, name, enabled, sources, subreddits, keywords, created_at, updated_at) \
             VALUES (1, ?, 1, ?, ?, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
            [
                "PM tools too complex".into(),
                json!(["reddit", "hackernews", "bluesky", "github"]).to_string().into(),
                json!(SUBREDDITS).to_string().into(),
                json!(KEYWORDS).to_string().into(),
            ],
        ))
        .await?;
        for (key, name, definition) in CATEGORIES {
            db.execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "INSERT INTO topic_categories (topic_id, key, name, definition, origin, active, created_at, updated_at) \
                 VALUES (1, ?, ?, ?, 'initial', 1, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
                [(*key).into(), (*name).into(), (*definition).into()],
            ))
            .await?;
        }
        exec(
            m,
            "CREATE UNIQUE INDEX idx_topic_categories_topic_key ON topic_categories (topic_id, key)",
        )
        .await?;

        // summaries
        exec(m, "ALTER TABLE summaries RENAME TO summaries_old").await?;
        create_table(
            m,
            "summaries",
            &[
                ("id", ColType::PkAuto),
                ("source", ColType::String),
                ("community", ColType::String),
                ("kind", ColType::String),
                ("posted_at", ColType::TimestampWithTimeZone),
                ("category", ColType::String),
                ("theme", ColType::String),
                ("current_tool", ColType::StringNull),
                ("pain_points", ColType::Json),
                ("segment", ColType::String),
                ("team_size", ColType::String),
                ("relevance", ColType::BigInteger),
                ("summary", ColType::Text),
            ],
            &[("topic", "")],
        )
        .await?;
        exec(
            m,
            "INSERT INTO summaries (id, created_at, updated_at, source, community, kind, posted_at, \
             category, theme, current_tool, pain_points, segment, team_size, relevance, summary, topic_id) \
             SELECT id, created_at, updated_at, source, community, kind, posted_at, category, '', \
             current_tool, pain_points, segment, team_size, relevance, summary, 1 FROM summaries_old",
        )
        .await?;
        exec(m, "DROP TABLE summaries_old").await?;

        // seen_items: unique per topic, so one item can count for several topics
        exec(m, "ALTER TABLE seen_items RENAME TO seen_items_old").await?;
        create_table(
            m,
            "seen_items",
            &[
                ("id", ColType::PkAuto),
                ("item_hash", ColType::String),
                ("outcome", ColType::String),
            ],
            &[("topic", "")],
        )
        .await?;
        exec(
            m,
            "INSERT INTO seen_items (id, created_at, updated_at, item_hash, outcome, topic_id) \
             SELECT id, created_at, updated_at, item_hash, outcome, 1 FROM seen_items_old",
        )
        .await?;
        exec(m, "DROP TABLE seen_items_old").await?;
        exec(
            m,
            "CREATE UNIQUE INDEX idx_seen_items_topic_hash ON seen_items (topic_id, item_hash)",
        )
        .await?;

        // prompts: one set per topic
        exec(m, "ALTER TABLE prompts RENAME TO prompts_old").await?;
        create_table(
            m,
            "prompts",
            &[
                ("id", ColType::PkAuto),
                ("key", ColType::String),
                ("body", ColType::Text),
            ],
            &[("topic", "")],
        )
        .await?;
        exec(
            m,
            "INSERT INTO prompts (id, created_at, updated_at, key, body, topic_id) \
             SELECT id, created_at, updated_at, key, body, 1 FROM prompts_old",
        )
        .await?;
        exec(m, "DROP TABLE prompts_old").await?;
        exec(
            m,
            "CREATE UNIQUE INDEX idx_prompts_topic_key ON prompts (topic_id, key)",
        )
        .await
    }

    async fn down(&self, _m: &SchemaManager) -> Result<(), DbErr> {
        Err(DbErr::Migration(
            "moving data into topics cannot be undone automatically".to_string(),
        ))
    }
}
