//! The feed addresses and inspected businesses a topic reads.

use loco_rs::schema::*;
use sea_orm_migration::{prelude::*, sea_orm::ConnectionTrait};

#[derive(DeriveMigrationName)]
pub struct Migration;

const COLUMNS: &[&str] = &["feeds", "inspections"];

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        for column in COLUMNS {
            // SQLite needs a default to add a required column to a filled table.
            m.get_connection()
                .execute_unprepared(&format!(
                    "ALTER TABLE topics ADD COLUMN {column} json_text NOT NULL DEFAULT '[]'"
                ))
                .await?;
        }
        Ok(())
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        for column in COLUMNS {
            remove_column(m, "topics", column).await?;
        }
        Ok(())
    }
}
