//! How each background task last went, for the Status page.

use loco_rs::schema::*;
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        create_table(
            m,
            "task_statuses",
            &[
                ("id", ColType::PkAuto),
                ("key", ColType::StringUniq),
                ("state", ColType::String),
                ("message", ColType::TextNull),
                ("items", ColType::BigIntegerNull),
                ("started_at", ColType::TimestampWithTimeZoneNull),
                ("finished_at", ColType::TimestampWithTimeZoneNull),
            ],
            &[],
        )
        .await
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        drop_table(m, "task_statuses").await
    }
}
