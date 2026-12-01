//! The Topics tab's API: topics and their categories.

use loco_rs::testing::prelude::*;
use project_research::app::App;
use serde_json::{json, Value};
use serial_test::serial;

use super::support::{clear_secret, create_summary, runtime_secret, test_topic, SummarySpec};

const PASSWORD_VAR: &str = "APP_LOGIN_PASSWORD";
const COOKIE: &str = "project_research_session";

fn keys(topic: &Value, active: bool) -> Vec<String> {
    topic["categories"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["active"] == active)
        .map(|c| c["key"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
#[serial]
async fn creates_and_edits_topics_and_categories() {
    let password = runtime_secret(PASSWORD_VAR);
    request::<App, _, _>(|request, ctx| async move {
        let res = request
            .post("/auth/login")
            .json(&json!({ "password": password }))
            .await;
        let cookie = res.cookie(COOKIE);

        let res = request
            .post("/internal/topics")
            .add_cookie(cookie.clone())
            .json(&json!({
                "name": " CRM pain ",
                "sources": ["hackernews", "bluesky"],
                "keywords": ["crm is too complicated", "re:(hubspot|salesforce) is (too )?(complex|bloated)"]
            }))
            .await;
        assert_eq!(res.status_code(), 200);
        let topic: Value = res.json();
        assert_eq!(topic["name"], "CRM pain");
        assert_eq!(topic["enabled"], true);
        assert_eq!(topic["sources"], json!(["hackernews", "bluesky"]));
        assert_eq!(topic["categories"], json!([]), "categories come from the data");
        let id = topic["id"].as_i64().unwrap();

        let res = request
            .post("/internal/topics")
            .add_cookie(cookie.clone())
            .json(&json!({ "name": "No keywords", "sources": ["hackernews"], "keywords": [] }))
            .await;
        assert_eq!(res.status_code(), 400);

        let res = request
            .put(&format!("/internal/topics/{id}"))
            .add_cookie(cookie.clone())
            .json(&json!({
                "name": "CRM pain", "enabled": false, "sources": ["reddit"],
                "subreddits": ["r/sales"], "keywords": ["crm is too complicated"],
                "feeds": ["https://example.com/feed/"],
                "inspections": ["Silver Diner | 12276 Rockville Pike"]
            }))
            .await;
        let topic: Value = res.json();
        assert_eq!(topic["feeds"], json!(["https://example.com/feed/"]));
        assert_eq!(topic["inspections"], json!(["Silver Diner | 12276 Rockville Pike"]));
        assert_eq!(topic["enabled"], false);
        assert_eq!(topic["subreddits"], json!(["sales"]));

        let base = format!("/internal/topics/{id}/categories");
        for (name, definition) in [
            ("Too many fields", "Setup asks for too much."),
            ("Pricing", "Costs too much for a small team."),
        ] {
            let res = request
                .post(&base)
                .add_cookie(cookie.clone())
                .json(&json!({ "name": name, "definition": definition }))
                .await;
            assert_eq!(res.status_code(), 200);
        }
        let res = request
            .put(&format!("{base}/pricing"))
            .add_cookie(cookie.clone())
            .json(&json!({ "name": "Price", "definition": "Costs too much." }))
            .await;
        let topic: Value = res.json();
        assert_eq!(keys(&topic, true), vec!["too_many_fields", "pricing"], "a rename keeps the key");
        assert_eq!(topic["categories"][1]["name"], "Price");

        let res = request
            .post(&format!("{base}/pricing/merge"))
            .add_cookie(cookie.clone())
            .json(&json!({ "into": "too_many_fields" }))
            .await;
        let topic: Value = res.json();
        assert_eq!(keys(&topic, true), vec!["too_many_fields"]);
        assert_eq!(keys(&topic, false), vec!["pricing"]);

        let res = request
            .delete(&format!("{base}/too_many_fields"))
            .add_cookie(cookie.clone())
            .await;
        assert!(keys(&res.json::<Value>(), true).is_empty());

        let res = request
            .post(&base)
            .add_cookie(cookie.clone())
            .json(&json!({ "name": " ", "definition": "x" }))
            .await;
        assert_eq!(res.status_code(), 400);

        let res = request.get("/internal/topics").add_cookie(cookie.clone()).await;
        let list: Value = res.json();
        assert!(list["topics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["id"] == id));
        assert_eq!(list["sources"], json!(["reddit", "hackernews", "bluesky", "github", "feeds", "inspections"]));

        let res = request
            .get(&format!("/internal/topics/{id}"))
            .add_cookie(cookie.clone())
            .await;
        let one: Value = res.json();
        assert_eq!(one["name"], "CRM pain");
        assert_eq!(one["summary_count"], 0);
        let _ = ctx;
    })
    .await;
    clear_secret(PASSWORD_VAR);
}

#[tokio::test]
#[serial]
async fn merging_moves_existing_summaries() {
    let password = runtime_secret(PASSWORD_VAR);
    request::<App, _, _>(|request, ctx| async move {
        let res = request
            .post("/auth/login")
            .json(&json!({ "password": password }))
            .await;
        let cookie = res.cookie(COOKIE);
        let summary = create_summary(
            &ctx,
            SummarySpec {
                label: "echo",
                community: "agency",
                category: "no_tool",
                relevance: 6,
                day: 12,
            },
        )
        .await;
        let topic = test_topic(&ctx).await;

        let res = request
            .post(&format!(
                "/internal/topics/{}/categories/no_tool/merge",
                topic.id
            ))
            .add_cookie(cookie.clone())
            .json(&json!({ "into": "too_complex" }))
            .await;
        assert_eq!(res.status_code(), 200);

        let res = request
            .get(&format!("/internal/summaries/{}", summary.id))
            .add_cookie(cookie)
            .await;
        assert_eq!(res.json::<Value>()["category"], "too_complex");
    })
    .await;
    clear_secret(PASSWORD_VAR);
}
