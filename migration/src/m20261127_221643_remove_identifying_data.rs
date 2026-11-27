//! Removes everything that could identify a Reddit user.
//!
//! - `author_contexts` (usernames, account age, karma, post history) is dropped.
//! - `leads` loses `reddit_id`, `title`, `body`, `permalink` and `author`, and
//!   keeps only an HMAC hash of the item id for de-duplication.
//! - `seen_items` keeps only that hash too.
//!
//! SQLite cannot drop a UNIQUE column in place, and no existing row should
//! survive with identifying data, so `leads` and `seen_items` are recreated
//! empty. Any rows saved before this migration are deleted.

use loco_rs::schema::*;
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        drop_table(m, "author_contexts").await?;
        drop_table(m, "leads").await?;
        drop_table(m, "seen_items").await?;

        create_table(
            m,
            "leads",
            &[
                ("id", ColType::PkAuto),
                ("item_hash", ColType::StringUniq),
                ("kind", ColType::String),
                ("subreddit", ColType::String),
                ("fetched_at", ColType::TimestampWithTimeZone),
                ("category", ColType::String),
                ("current_tool", ColType::StringNull),
                ("pain_points", ColType::Json),
                ("work_type", ColType::String),
                ("team_size", ColType::StringNull),
                ("fit_score", ColType::BigInteger),
                ("summary", ColType::Text),
                ("suggested_angle", ColType::Text),
                ("status", ColType::String),
                ("notes", ColType::TextNull),
            ],
            &[],
        )
        .await?;

        create_table(
            m,
            "seen_items",
            &[
                ("id", ColType::PkAuto),
                ("item_hash", ColType::StringUniq),
                ("outcome", ColType::String),
            ],
            &[],
        )
        .await
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        // The identifying data is gone; restore the old, empty table shapes.
        drop_table(m, "leads").await?;
        drop_table(m, "seen_items").await?;
        create_table(
            m,
            "leads",
            &[
                ("id", ColType::PkAuto),
                ("reddit_id", ColType::StringUniq),
                ("kind", ColType::String),
                ("subreddit", ColType::String),
                ("title", ColType::TextNull),
                ("body", ColType::Text),
                ("permalink", ColType::String),
                ("author", ColType::String),
                ("fetched_at", ColType::TimestampWithTimeZone),
                ("category", ColType::String),
                ("current_tool", ColType::StringNull),
                ("pain_points", ColType::Json),
                ("work_type", ColType::String),
                ("team_size", ColType::StringNull),
                ("fit_score", ColType::BigInteger),
                ("summary", ColType::Text),
                ("suggested_angle", ColType::Text),
                ("status", ColType::String),
                ("notes", ColType::TextNull),
            ],
            &[],
        )
        .await?;
        create_table(
            m,
            "seen_items",
            &[
                ("id", ColType::PkAuto),
                ("reddit_id", ColType::StringUniq),
                ("outcome", ColType::String),
            ],
            &[],
        )
        .await?;
        create_table(
            m,
            "author_contexts",
            &[
                ("id", ColType::PkAuto),
                ("author", ColType::StringUniq),
                ("account_created", ColType::TimestampWithTimeZoneNull),
                ("karma", ColType::BigIntegerNull),
                ("recent_activity", ColType::Json),
                ("fetched_at", ColType::TimestampWithTimeZone),
            ],
            &[],
        )
        .await
    }
}
