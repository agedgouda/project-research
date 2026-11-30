use loco_rs::testing::prelude::*;
use project_research::{
    app::App,
    models::{
        _entities::summaries,
        summaries::{Model, SummaryFilter},
    },
};
use sea_orm::EntityTrait;
use serial_test::serial;

use crate::requests::support::{create_summary, SummarySpec};

macro_rules! configure_insta {
    ($($expr:expr),*) => {
        let mut settings = insta::Settings::clone_current();
        settings.set_prepend_module_to_snapshot(false);
        let _guard = settings.bind_to_scope();
    };
}

/// The `Summaries` entity matches the table its migration created.
///
/// Selecting every column is the cheapest assertion that says something true:
/// it fails if the migration and the entity disagree — a renamed column, a
/// type that does not round-trip, a migration that never ran — which is the
/// most common way a generated model breaks. Extend it as the model grows.
#[tokio::test]
#[serial]
async fn can_query_summaries() {
    configure_insta!();

    let boot = boot_test::<App>().await.unwrap();
    seed::<App>(&boot.app_context).await.unwrap();

    // The query is the assertion. Bind the result and compare it once you have
    // seed data to compare against, e.g.:
    //
    // let items = summaries::Entity::find().all(&boot.app_context.db).await.unwrap();
    // assert_debug_snapshot!(items);
    summaries::Entity::find()
        .all(&boot.app_context.db)
        .await
        .expect("`summaries` should be queryable — entity and migration must agree");
}

/// The tool filter matches the whole name in any case.
#[tokio::test]
#[serial]
async fn filters_by_tool() {
    let boot = boot_test::<App>().await.unwrap();
    let ctx = &boot.app_context;
    for (label, day) in [("one", 10), ("two", 11)] {
        let spec = SummarySpec {
            label,
            community: "agency",
            category: "no_tool",
            relevance: 6,
            day,
        };
        create_summary(ctx, spec).await;
    }
    for (tool, since, found) in [
        ("ASANA", None, 2),
        ("Asan", None, 0),
        ("asana", Some("2026-11-11".to_string()), 1),
    ] {
        let filter = SummaryFilter {
            tool: Some(tool.to_string()),
            since,
            ..SummaryFilter::default()
        };
        let (_, total) = Model::search(&ctx.db, &filter, 10, 0).await.unwrap();
        assert_eq!(total, found, "{tool}");
    }
}

/// Bulk delete removes only the summaries it is given.
#[tokio::test]
#[serial]
async fn removes_several_at_once() {
    let boot = boot_test::<App>().await.unwrap();
    let ctx = &boot.app_context;
    let mut ids = Vec::new();
    for label in ["one", "two", "three"] {
        let spec = SummarySpec {
            label,
            community: "agency",
            category: "no_tool",
            relevance: 6,
            day: 10,
        };
        ids.push(create_summary(ctx, spec).await.id);
    }
    let gone = [ids[0], ids[1], i64::MAX];
    assert_eq!(Model::remove_many(&ctx.db, &gone).await.unwrap(), 2);
    assert_eq!(Model::remove_many(&ctx.db, &[]).await.unwrap(), 0);
    let (rows, _) = Model::search(&ctx.db, &SummaryFilter::default(), 10, 0)
        .await
        .unwrap();
    let left: Vec<i64> = rows.iter().map(|r| r.id).collect();
    assert_eq!(left, [ids[2]]);

    let too_many: Vec<i64> = (0..501).collect();
    Model::remove_many(&ctx.db, &too_many)
        .await
        .expect_err("over the limit");
}
