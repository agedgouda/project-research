use loco_rs::{task, testing::prelude::*};
use project_research::app::App;

use loco_rs::boot::run_task;
use serial_test::serial;

/// The test config has no Reddit credentials and Hacker News switched off,
/// so no source is enabled: the task must stop with a clear error before
/// making any network call.
#[tokio::test]
#[serial]
async fn fetch_summaries_refuses_to_run_without_credentials() {
    let boot = boot_test::<App>().await.unwrap();

    let err = run_task::<App>(
        &boot.app_context,
        Some(&"fetch_summaries".to_string()),
        &task::Vars::default(),
    )
    .await
    .expect_err("no credentials configured");
    assert!(err.to_string().contains("REDDIT_CLIENT_ID"), "{err}");
}
