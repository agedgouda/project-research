use loco_rs::testing::prelude::*;
use project_research::{
    app::App,
    models::{
        _entities::topic_categories,
        summaries,
        topic_categories::{CategoryParams, Model, ORIGIN_PERSON},
    },
};
use sea_orm::EntityTrait;
use serial_test::serial;

use crate::requests::support::{create_summary, test_topic, SummarySpec};

macro_rules! configure_insta {
    ($($expr:expr),*) => {
        let mut settings = insta::Settings::clone_current();
        settings.set_prepend_module_to_snapshot(false);
        let _guard = settings.bind_to_scope();
    };
}

/// The `TopicCategories` entity matches the table its migration created.
///
/// Selecting every column is the cheapest assertion that says something true:
/// it fails if the migration and the entity disagree — a renamed column, a
/// type that does not round-trip, a migration that never ran — which is the
/// most common way a generated model breaks. Extend it as the model grows.
#[tokio::test]
#[serial]
async fn can_query_topic_categories() {
    configure_insta!();

    let boot = boot_test::<App>().await.unwrap();
    seed::<App>(&boot.app_context).await.unwrap();

    // The query is the assertion. Bind the result and compare it once you have
    // seed data to compare against, e.g.:
    //
    // let items = topic_categories::Entity::find().all(&boot.app_context.db).await.unwrap();
    // assert_debug_snapshot!(items);
    topic_categories::Entity::find()
        .all(&boot.app_context.db)
        .await
        .expect("`topic_categories` should be queryable — entity and migration must agree");
}

/// A rebuild keeps the categories a person added or edited, and the summaries
/// a person placed in a category that is still in use.
#[tokio::test]
#[serial]
async fn rebuild_keeps_a_persons_choices() {
    let boot = boot_test::<App>().await.unwrap();
    let ctx = &boot.app_context;
    let db = &ctx.db;
    let mut ids = Vec::new();
    for label in ["one", "two", "three", "four"] {
        let spec = SummarySpec {
            label,
            community: "agency",
            category: "no_tool",
            relevance: 6,
            day: 12,
        };
        ids.push(create_summary(ctx, spec).await.id);
    }
    let topic = test_topic(ctx).await;
    let params = |name: &str| CategoryParams {
        name: name.to_string(),
        definition: "A definition.".to_string(),
    };
    let keys = |list: &[&str]| list.iter().map(|k| (*k).to_string()).collect::<Vec<_>>();
    Model::add(db, topic.id, &params("No reply"), ORIGIN_PERSON)
        .await
        .unwrap();
    summaries::Model::place(db, ids[0], &keys(&["no_reply", "no_tool"]))
        .await
        .unwrap();
    summaries::Model::place(db, ids[1], &[]).await.unwrap();
    summaries::Model::place(db, ids[2], &keys(&["no_tool"]))
        .await
        .unwrap();
    summaries::Model::place(db, ids[3], &keys(&["nope"]))
        .await
        .expect_err("not a category");

    // "too_complex" is edited, so it is kept; "no_tool" is replaced.
    Model::edit(db, topic.id, "too_complex", &params("Too complex"))
        .await
        .unwrap();
    let set = [
        CategoryParams {
            name: "No reply".to_string(),
            definition: "Ignored: it is the person's own.".to_string(),
        },
        params("Costs too much"),
    ];
    let mut sorted: Vec<_> = ids.iter().map(|id| (*id, vec![1])).collect();
    sorted[3].1 = vec![0, 1];
    Model::replace_all(db, topic.id, &set, &sorted)
        .await
        .unwrap();

    let active = Model::active_for(db, topic.id).await.unwrap();
    let mut names: Vec<&str> = active.iter().map(|c| c.key.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["costs_too_much", "no_reply", "too_complex"]);
    let own = active.iter().find(|c| c.key == "no_reply").unwrap();
    assert_eq!(own.definition, "A definition.");
    assert_eq!(own.origin, ORIGIN_PERSON);

    let mut filed = Vec::new();
    for id in ids {
        let s = summaries::Model::find_by_id(db, id).await.unwrap();
        filed.push((s.categories().join(","), s.category_locked));
    }
    let expected = [
        ("no_reply", true),
        ("other", true),
        ("costs_too_much", false),
        ("no_reply,costs_too_much", false),
    ]
    .map(|(c, l)| (c.to_string(), l));
    assert_eq!(filed, expected);
}

/// Only summaries still in "other", and not placed by hand, can be moved out.
#[tokio::test]
#[serial]
async fn moves_only_unplaced_others() {
    let boot = boot_test::<App>().await.unwrap();
    let ctx = &boot.app_context;
    let db = &ctx.db;
    let mut ids = Vec::new();
    for (label, category) in [("one", "other"), ("two", "other"), ("three", "no_tool")] {
        let spec = SummarySpec {
            label,
            community: "agency",
            category,
            relevance: 6,
            day: 12,
        };
        ids.push(create_summary(ctx, spec).await.id);
    }
    summaries::Model::place(db, ids[1], &[]).await.unwrap();
    let topic = test_topic(ctx).await;
    let unplaced = summaries::Model::unplaced(db, topic.id, 10).await.unwrap();
    assert_eq!(unplaced.iter().map(|s| s.id).collect::<Vec<_>>(), [ids[0]]);

    let keys = ["too_complex".to_string(), "no_tool".to_string()];
    assert!(!summaries::Model::move_from_other(db, ids[0], &[])
        .await
        .unwrap());
    let mut filed = Vec::new();
    for id in ids {
        let moved = summaries::Model::move_from_other(db, id, &keys)
            .await
            .unwrap();
        let s = summaries::Model::find_by_id(db, id).await.unwrap();
        filed.push((moved, s.categories().join(","), s.category_locked));
    }
    let expected = [
        (true, "too_complex,no_tool", false),
        (false, "other", true),
        (false, "no_tool", false),
    ]
    .map(|(m, c, l)| (m, c.to_string(), l));
    assert_eq!(filed, expected);
}

/// A rebuild keeps a category whose name comes back, drops the rest, and
/// files every summary, sending unsorted ones to "other".
#[tokio::test]
#[serial]
async fn replaces_categories_and_moves_summaries() {
    let boot = boot_test::<App>().await.unwrap();
    let ctx = &boot.app_context;
    let mut ids = Vec::new();
    for label in ["one", "two", "three"] {
        let spec = SummarySpec {
            label,
            community: "agency",
            category: "no_tool",
            relevance: 6,
            day: 12,
        };
        ids.push(create_summary(ctx, spec).await.id);
    }
    let topic = test_topic(ctx).await;
    let params = |name: &str| CategoryParams {
        name: name.to_string(),
        definition: "New definition.".to_string(),
    };

    // An invalid set changes nothing.
    let invalid = [params("Teammates don't respond"), params(" ")];
    Model::replace_all(&ctx.db, topic.id, &invalid, &[])
        .await
        .expect_err("a name is empty");
    let active = Model::active_for(&ctx.db, topic.id).await.unwrap();
    let keys: Vec<&str> = active.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(keys, ["too_complex", "no_tool"], "rolled back");

    let set = [params("Teammates don't respond"), params("too complex")];
    let sorted = [(ids[0], vec![0]), (ids[1], vec![1])];
    Model::replace_all(&ctx.db, topic.id, &set, &sorted)
        .await
        .unwrap();
    let active = Model::active_for(&ctx.db, topic.id).await.unwrap();
    let keys: Vec<&str> = active.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(keys, ["too_complex", "teammates_don_t_respond"]);
    assert_eq!(active[0].definition, "New definition.");
    assert!(!Model::is_active(&ctx.db, topic.id, "no_tool")
        .await
        .unwrap());

    let mut filed = Vec::new();
    for id in ids {
        filed.push(
            summaries::Model::find_by_id(&ctx.db, id)
                .await
                .unwrap()
                .category,
        );
    }
    assert_eq!(filed, ["teammates_don_t_respond", "too_complex", "other"]);
}

/// A merge moves summaries whether the category is their main one or not,
/// and never lists one twice.
#[tokio::test]
#[serial]
async fn merges_every_category_a_summary_has() {
    let boot = boot_test::<App>().await.unwrap();
    let ctx = &boot.app_context;
    let db = &ctx.db;
    let spec = SummarySpec {
        label: "one",
        community: "agency",
        category: "too_complex",
        relevance: 6,
        day: 12,
    };
    let id = create_summary(ctx, spec).await.id;
    let topic = test_topic(ctx).await;
    let both = ["too_complex".to_string(), "no_tool".to_string()];
    summaries::Model::place(db, id, &both).await.unwrap();

    for (category, found) in [
        ("too_complex", 1),
        ("no_tool", 1),
        ("tool", 0),
        ("other", 0),
    ] {
        let filter = summaries::SummaryFilter {
            category: Some(category.to_string()),
            ..Default::default()
        };
        let (_, total) = summaries::Model::search(db, &filter, 10, 0).await.unwrap();
        assert_eq!(total, found, "{category}");
    }
    let until = chrono::NaiveDate::from_ymd_opt(2026, 11, 27).unwrap();
    let trends = summaries::Model::trends(db, topic.id, 4, until)
        .await
        .unwrap();
    assert_eq!(trends.total, 1, "one summary, counted under two categories");
    let counts: Vec<u64> = trends.categories.iter().map(|c| c.count).collect();
    assert_eq!(counts, [1, 1, 0]);

    Model::merge(db, topic.id, "no_tool", "too_complex")
        .await
        .unwrap();
    let s = summaries::Model::find_by_id(db, id).await.unwrap();
    assert_eq!(s.categories(), ["too_complex"]);
}
