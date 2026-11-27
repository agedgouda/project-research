use loco_rs::schema::*;
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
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
        .await
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        drop_table(m, "leads").await
    }
}
