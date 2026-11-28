//! `cargo loco task fetch_summaries`: run one content fetch now. The scheduler
//! (`scheduler:` in config/<env>.yaml) runs this same task on a timer.

use loco_rs::prelude::*;

use crate::models::fetch_run;

pub struct FetchSummaries;
#[async_trait]
impl Task for FetchSummaries {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "fetch_summaries".to_string(),
            detail:
                "Fetch new Reddit posts and comments, classify keyword matches, and save summaries"
                    .to_string(),
        }
    }
    async fn run(&self, app_context: &AppContext, _vars: &task::Vars) -> Result<()> {
        let r = fetch_run::run(app_context).await?;
        println!(
            "{} topics: scanned {} items ({} new, {} keyword matches); classified {}; saved {} summaries; {} not relevant; {} failures; {} left for the next run; {} categories added",
            r.topics, r.scanned, r.new_items, r.keyword_matches, r.classified, r.summaries_saved, r.not_relevant, r.failures, r.deferred, r.categories_added
        );
        Ok(())
    }
}
