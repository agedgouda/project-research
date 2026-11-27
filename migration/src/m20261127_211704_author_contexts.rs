use loco_rs::schema::*;
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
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

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        drop_table(m, "author_contexts").await
    }
}
