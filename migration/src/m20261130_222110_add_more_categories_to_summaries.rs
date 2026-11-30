//! Lets a summary count under several categories: `category` stays the main
//! one, and `more_categories` lists the keys of any others.

use loco_rs::schema::*;
use sea_orm_migration::{prelude::*, sea_orm::ConnectionTrait};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        // SQLite needs a default to add a required column to a filled table.
        m.get_connection()
            .execute_unprepared(
                "ALTER TABLE summaries ADD COLUMN more_categories json_text NOT NULL DEFAULT '[]'",
            )
            .await?;
        Ok(())
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        remove_column(m, "summaries", "more_categories").await
    }
}
