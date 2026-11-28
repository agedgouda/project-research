//! Anonymous summaries of public content, for market research.
//!
//! Each row describes a piece of content, never a person: no usernames,
//! links, ids, titles or text from the source, and no contact or follow-up
//! fields. `posted_at` is rounded down to the hour.

use loco_rs::schema::*;
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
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
                ("current_tool", ColType::StringNull),
                ("pain_points", ColType::Json),
                ("segment", ColType::String),
                ("team_size", ColType::String),
                ("relevance", ColType::BigInteger),
                ("summary", ColType::Text),
            ],
            &[],
        )
        .await
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        drop_table(m, "summaries").await
    }
}
