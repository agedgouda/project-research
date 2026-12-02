use async_trait::async_trait;
use loco_rs::{
    app::{AppContext, Hooks, Initializer},
    bgworker::{BackgroundWorker, Queue},
    boot::{create_app, BootResult, StartMode},
    config::Config,
    controller::AppRoutes,
    db::truncate_table,
    environment::Environment,
    task::Tasks,
    Result,
};
use migration::Migrator;
use std::path::Path;

#[allow(unused_imports)]
use crate::{
    controllers,
    models::{
        _entities::{prompts, seen_items, summaries, task_statuses, topic_categories, topics},
        rebuild::Rebuilds,
    },
    tasks, workers,
};

pub struct App;
#[async_trait]
impl Hooks for App {
    fn app_name() -> &'static str {
        env!("CARGO_CRATE_NAME")
    }

    fn app_version() -> String {
        format!(
            "{} ({})",
            env!("CARGO_PKG_VERSION"),
            option_env!("BUILD_SHA")
                .or(option_env!("GITHUB_SHA"))
                .unwrap_or("dev")
        )
    }

    async fn boot(
        mode: StartMode,
        environment: &Environment,
        config: Config,
    ) -> Result<BootResult> {
        create_app::<Self, Migrator>(mode, environment, config).await
    }

    async fn after_context(ctx: AppContext) -> Result<AppContext> {
        ctx.shared_store.insert(Rebuilds::default());
        Ok(ctx)
    }

    async fn initializers(_ctx: &AppContext) -> Result<Vec<Box<dyn Initializer>>> {
        Ok(vec![])
    }

    fn routes(_ctx: &AppContext) -> AppRoutes {
        AppRoutes::with_default_routes() // controller routes below
            .add_route(controllers::status::routes())
            .add_route(controllers::topics::routes())
            .add_route(controllers::prompts::routes())
            .add_route(controllers::complaints::routes())
            .add_route(controllers::summaries::routes())
            .add_route(controllers::session::routes())
    }
    async fn connect_workers(ctx: &AppContext, queue: &Queue) -> Result<()> {
        queue
            .register(crate::workers::refile_others::Worker::build(ctx))
            .await?;
        queue
            .register(crate::workers::rebuild_categories::Worker::build(ctx))
            .await?;
        queue
            .register(crate::workers::fetch_summaries::Worker::build(ctx))
            .await?;
        Ok(())
    }

    #[allow(unused_variables)]
    fn register_tasks(tasks: &mut Tasks) {
        tasks.register(tasks::fetch_summaries::FetchSummaries);
        // tasks-inject (do not remove)
    }
    async fn truncate(ctx: &AppContext) -> Result<()> {
        truncate_table(&ctx.db, task_statuses::Entity).await?;
        truncate_table(&ctx.db, summaries::Entity).await?;
        truncate_table(&ctx.db, seen_items::Entity).await?;
        truncate_table(&ctx.db, prompts::Entity).await?;
        truncate_table(&ctx.db, topic_categories::Entity).await?;
        truncate_table(&ctx.db, topics::Entity).await?;
        Ok(())
    }
    async fn seed(_ctx: &AppContext, _base: &Path) -> Result<()> {
        Ok(())
    }
}
