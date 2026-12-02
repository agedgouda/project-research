#![allow(elided_lifetimes_in_paths)]
#![allow(clippy::wildcard_imports)]
pub use sea_orm_migration::prelude::*;

mod m20261128_000001_summaries;
mod m20261128_000002_seen_items;

mod m20261128_181835_prompts;
mod m20261128_190728_topics;
mod m20261128_191154_topic_categories;
mod m20261128_192500_move_into_topics;
mod m20261128_193000_topic_one_prompts;
mod m20261130_211113_add_category_locked_to_summaries;
mod m20261130_222110_add_more_categories_to_summaries;
mod m20261201_191217_add_feeds_and_inspections_to_topics;
mod m20261201_201336_task_statuses;
pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20261128_000001_summaries::Migration),
            Box::new(m20261128_000002_seen_items::Migration),
            Box::new(m20261128_181835_prompts::Migration),
            Box::new(m20261128_190728_topics::Migration),
            Box::new(m20261128_191154_topic_categories::Migration),
            Box::new(m20261128_192500_move_into_topics::Migration),
            Box::new(m20261128_193000_topic_one_prompts::Migration),
            Box::new(m20261130_211113_add_category_locked_to_summaries::Migration),
            Box::new(m20261130_222110_add_more_categories_to_summaries::Migration),
            Box::new(m20261201_191217_add_feeds_and_inspections_to_topics::Migration),
            Box::new(m20261201_201336_task_statuses::Migration),
            // inject-above (do not remove this comment)
        ]
    }
}
