use loco_rs::{bgworker::BackgroundWorker, testing::prelude::*};
use project_research::{
    app::App,
    workers::refile_others::{Worker, WorkerArgs},
};
use serial_test::serial;

/// A failure is logged, so adding a category never fails because of it.
#[tokio::test]
#[serial]
async fn a_failure_is_not_raised() {
    let boot = boot_test::<App>().await.unwrap();

    Worker::build(&boot.app_context)
        .perform(WorkerArgs { topic_id: i64::MAX })
        .await
        .expect("logged, not raised");
}
