//! `cargo loco task fetch_leads`: run one lead fetch now. The scheduler
//! (`scheduler:` in config/<env>.yaml) runs this same task on a timer.

use loco_rs::prelude::*;

use crate::models::fetch_run;

pub struct FetchLeads;
#[async_trait]
impl Task for FetchLeads {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "fetch_leads".to_string(),
            detail: "Fetch new Reddit posts and comments, classify keyword matches, and save leads"
                .to_string(),
        }
    }
    async fn run(&self, app_context: &AppContext, _vars: &task::Vars) -> Result<()> {
        let r = fetch_run::run(app_context).await?;
        println!(
            "scanned {} items ({} new, {} keyword matches); classified {}; saved {} leads; {} not relevant; {} failures",
            r.scanned, r.new_items, r.keyword_matches, r.classified, r.leads_saved, r.not_relevant, r.failures
        );
        Ok(())
    }
}
