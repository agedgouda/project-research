use loco_rs::{bgworker::BackgroundWorker, testing::prelude::*};
use project_research::{
    app::App,
    workers::fetch_summaries::{Worker, WorkerArgs},
};
use serial_test::serial;

/// Without credentials the worker fails fast instead of calling Reddit.
#[tokio::test]
#[serial]
async fn fetch_summaries_worker_fails_fast_without_credentials() {
    let boot = boot_test::<App>().await.unwrap();

    let err = Worker::build(&boot.app_context)
        .perform(WorkerArgs {})
        .await
        .expect_err("no credentials configured");
    assert!(err.to_string().contains("REDDIT_CLIENT_ID"), "{err}");
}
