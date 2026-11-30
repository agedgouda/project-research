use loco_rs::{bgworker::BackgroundWorker, testing::prelude::*};
use project_research::{
    app::App,
    models::rebuild::{Rebuilds, Status},
    workers::rebuild_categories::{Worker, WorkerArgs},
};
use serial_test::serial;

/// A failed rebuild is recorded for the Settings tab.
#[tokio::test]
#[serial]
async fn records_a_failed_rebuild() {
    let boot = boot_test::<App>().await.unwrap();
    let topic_id = i64::MAX;

    Worker::build(&boot.app_context)
        .perform(WorkerArgs { topic_id })
        .await
        .expect("a failure is recorded, not raised");
    assert!(matches!(
        Rebuilds::from_context(&boot.app_context).get(topic_id),
        Some(Status::Failed { .. })
    ));
}
