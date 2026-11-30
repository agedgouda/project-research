//! Rebuilds a topic's categories in the background (the "Rebuild categories"
//! button).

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
        "RebuildCategories".to_string()
    }

    /// A failure is logged and shown on the Settings tab, not retried.
    async fn perform(&self, args: WorkerArgs) -> Result<()> {
        crate::models::rebuild::run(&self.ctx, args.topic_id).await;
        Ok(())
    }
}
