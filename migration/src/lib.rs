#![allow(elided_lifetimes_in_paths)]
#![allow(clippy::wildcard_imports)]
pub use sea_orm_migration::prelude::*;

mod m20261127_211136_leads;
mod m20261127_211704_author_contexts;
mod m20261127_212427_seen_items;
mod m20261127_221643_remove_identifying_data;
pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20261127_211136_leads::Migration),
            Box::new(m20261127_211704_author_contexts::Migration),
            Box::new(m20261127_212427_seen_items::Migration),
            Box::new(m20261127_221643_remove_identifying_data::Migration),
            // inject-above (do not remove this comment)
        ]
    }
}
