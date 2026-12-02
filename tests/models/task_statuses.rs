use loco_rs::testing::prelude::*;
use project_research::{
    app::App,
    models::{
        app_status,
        sources::Feed,
        task_statuses::{topic_key, Model, AI, FAILED, FETCH, OK, REBUILD, RUNNING},
        topics::{self, TopicParams},
    },
};
use serial_test::serial;

async fn find(db: &sea_orm::DatabaseConnection, key: &str) -> Model {
    Model::all(db)
        .await
        .unwrap()
        .into_iter()
        .find(|r| r.key == key)
        .expect("a status")
}

/// A run's result is kept, scrubbed, and an older run cannot overwrite it.
#[tokio::test]
#[serial]
async fn records_how_a_task_went() {
    let boot = boot_test::<App>().await.unwrap();
    let db = &boot.app_context.db;

    let first = Model::start(db, FETCH).await;
    Model::progress(db, FETCH, first, "Reading feed x.test").await;
    let row = find(db, FETCH).await;
    assert_eq!(row.state, RUNNING);
    assert_eq!(row.message.as_deref(), Some("Reading feed x.test"));

    let second = Model::start(db, FETCH).await;
    assert_ne!(first, second);
    Model::finish(db, FETCH, first, &Ok((String::new(), Some(1)))).await;
    assert_eq!(
        find(db, FETCH).await.state,
        RUNNING,
        "the second still runs"
    );
    let failed = Err("no reply from https://x.test/secret-path".to_string());
    Model::finish(db, FETCH, second, &failed).await;
    let row = find(db, FETCH).await;
    assert_eq!(row.state, FAILED);
    assert!(!row.message.unwrap().contains("secret-path"));
    assert!(row.finished_at.is_some());

    Model::note(db, AI, &Ok((String::new(), None))).await;
    assert_eq!(find(db, AI).await.state, OK);
    Model::note(db, AI, &Err("down".to_string())).await;
    assert_eq!(find(db, AI).await.state, FAILED);
}

/// Only finished topic tasks can be cleared.
#[tokio::test]
#[serial]
async fn clears_only_finished_topic_tasks() {
    let boot = boot_test::<App>().await.unwrap();
    let db = &boot.app_context.db;
    let key = topic_key(REBUILD, 1);

    let started = Model::start(db, &key).await;
    Model::dismiss(db, &key).await.unwrap();
    assert_eq!(find(db, &key).await.state, RUNNING);
    Model::finish(db, &key, started, &Err("no".to_string())).await;
    Model::dismiss(db, &key).await.unwrap();
    assert!(Model::all(db).await.unwrap().is_empty());
    Model::dismiss(db, FETCH)
        .await
        .expect_err("not a topic task");
}

/// A listed feed shows up before it is read, and settings that read nothing
/// are pointed out.
#[tokio::test]
#[serial]
async fn lists_what_should_be_read() {
    let boot = boot_test::<App>().await.unwrap();
    let ctx = &boot.app_context;
    let url = "https://example.com/private/feed";
    topics::Model::create(
        &ctx.db,
        &TopicParams {
            name: "Diner".to_string(),
            enabled: true,
            sources: vec!["feeds".to_string()],
            subreddits: vec![],
            feeds: vec![url.to_string()],
            inspections: vec![],
            keywords: vec!["diner".to_string()],
        },
    )
    .await
    .unwrap();

    let status = app_status::load(ctx).await.unwrap();
    assert_eq!(status.problems, 0);
    let source = status.sources.iter().find(|s| s.source == "feeds").unwrap();
    assert!(source.off.is_some(), "off in tests");
    let read = &source.reads[0];
    assert_eq!(read.topics, ["Diner"]);
    assert_eq!(read.name, "feed example.com");
    let key = Feed::Rss {
        url: url.to_string(),
    }
    .status_key("k");
    assert!(!key.contains("private"), "the address is hashed");

    let started = Model::start(&ctx.db, FETCH).await;
    Model::finish(&ctx.db, FETCH, started, &Err("down".to_string())).await;
    assert_eq!(app_status::load(ctx).await.unwrap().problems, 1);
}
