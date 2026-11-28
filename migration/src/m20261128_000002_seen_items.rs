//! Which source items have been looked at, so none is processed twice.
//!
//! An item is recorded only as an HMAC-SHA256 hash of its id, keyed with
//! `ID_HASH_KEY`, so this table cannot be used to find the original item.

use loco_rs::schema::*;
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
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
        drop_table(m, "seen_items").await
    }
}
