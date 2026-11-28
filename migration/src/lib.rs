#![allow(elided_lifetimes_in_paths)]
#![allow(clippy::wildcard_imports)]
pub use sea_orm_migration::prelude::*;

mod m20261128_000001_summaries;
mod m20261128_000002_seen_items;

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20261128_000001_summaries::Migration),
            Box::new(m20261128_000002_seen_items::Migration),
            // inject-above (do not remove this comment)
        ]
    }
}
