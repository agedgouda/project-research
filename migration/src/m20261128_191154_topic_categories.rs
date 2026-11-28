use loco_rs::schema::*;
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        create_table(
            m,
            "topic_categories",
            &[
                ("id", ColType::PkAuto),
                ("key", ColType::String),
                ("name", ColType::String),
                ("definition", ColType::Text),
                ("origin", ColType::String),
                ("active", ColType::Boolean),
            ],
            &[("topic", "")],
        )
        .await
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        drop_table(m, "topic_categories").await
    }
}
