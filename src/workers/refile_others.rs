//! Re-checks a topic's "other" summaries in the background after a category
//! is added.

use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

pub struct Worker {
    pub ctx: AppContext,
}

#[derive(Deserialize, Debug, Serialize)]
pub struct WorkerArgs {
    pub topic_id: i64,
}

#[async_trait]
impl BackgroundWorker<WorkerArgs> for Worker {
    fn build(ctx: &AppContext) -> Self {
        Self { ctx: ctx.clone() }
    }

    fn class_name() -> String {
        "RefileOthers".to_string()
    }

    /// A failure is logged, not retried.
    async fn perform(&self, args: WorkerArgs) -> Result<()> {
        crate::models::refile::run(&self.ctx, args.topic_id).await;
        Ok(())
    }
}
