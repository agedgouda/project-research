//! The internal API behind the web pages.

use loco_rs::testing::prelude::*;
use project_research::app::App;
use serde_json::{json, Value};
use serial_test::serial;

use super::support::{
    assert_anonymous, clear_secret, create_summary, runtime_secret, test_topic, SummarySpec,
};

const PASSWORD_VAR: &str = "APP_LOGIN_PASSWORD";
const COOKIE: &str = "project_research_session";

#[tokio::test]
#[serial]
async fn requires_sign_in() {
    request::<App, _, _>(|request, _ctx| async move {
        assert_eq!(request.get("/internal/summaries").await.status_code(), 401);
        assert_eq!(
            request.get("/internal/summaries/1").await.status_code(),
            401
        );
        assert_eq!(request.post("/internal/fetch").await.status_code(), 401);
        assert_eq!(
            request
                .get("/internal/trends?topic_id=1")
                .await
                .status_code(),
            401
        );
        assert_eq!(request.get("/internal/topics").await.status_code(), 401);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn lists_and_searches_summaries() {
    let password = runtime_secret(PASSWORD_VAR);
    request::<App, _, _>(|request, ctx| async move {
        let res = request
            .post("/auth/login")
            .json(&json!({ "password": password }))
            .await;
        assert_eq!(res.status_code(), 200);
        let cookie = res.cookie(COOKIE);

        let summary = create_summary(
            &ctx,
            SummarySpec {
                label: "xray",
                community: "agency",
                category: "too_complex",
                relevance: 8,
                day: 10,
            },
        )
        .await;
        create_summary(
            &ctx,
            SummarySpec {
                label: "yankee",
                community: "freelance",
                category: "no_tool",
                relevance: 5,
                day: 11,
            },
        )
        .await;

        let res = request
            .get("/internal/summaries?page=1&page_size=10")
            .add_cookie(cookie.clone())
            .await;
        assert_eq!(res.status_code(), 200);
        let body: Value = res.json();
        assert_anonymous(&body);
        assert_eq!(body["total_items"], 2);
        assert_ne!(body["items"][0]["id"], summary.id, "newest first");

        let res = request
            .get("/internal/summaries?q=xray&min_relevance=")
            .add_cookie(cookie.clone())
            .await;
        let body: Value = res.json();
        assert_eq!(body["total_items"], 1);
        assert_eq!(body["items"][0]["id"], summary.id);

        for (query, found) in [
            ("tool=asana", 2),
            ("tool=Asan", 0),
            ("tool=ASANA&since=2026-11-11&until=2026-11-11", 1),
        ] {
            let res = request
                .get(&format!("/internal/summaries?{query}"))
                .add_cookie(cookie.clone())
                .await;
            assert_eq!(res.json::<Value>()["total_items"], found, "{query}");
        }

        let res = request
            .get("/internal/summaries?until=2026-11-10")
            .add_cookie(cookie.clone())
            .await;
        assert_eq!(res.json::<Value>()["total_items"], 1);

        let res = request
            .get("/internal/summaries?min_relevance=7")
            .add_cookie(cookie.clone())
            .await;
        assert_eq!(res.json::<Value>()["total_items"], 1);

        let res = request
            .patch(&format!("/internal/summaries/{}", summary.id))
            .add_cookie(cookie.clone())
            .json(&json!({ "notes": "x" }))
            .await;
        assert!(
            res.status_code().is_client_error(),
            "summaries cannot be edited"
        );

        let res = request
            .get(&format!("/internal/summaries/{}", summary.id))
            .add_cookie(cookie.clone())
            .await;
        let detail: Value = res.json();
        assert_anonymous(&detail);
        assert_eq!(detail["team_size"], "2-10");
        assert_eq!(detail["segment"], "agency");

        let res = request
            .get("/internal/meta")
            .add_cookie(cookie.clone())
            .await;
        let meta: Value = res.json();
        assert_eq!(meta["sources"], json!(["reddit"]));
        assert!(meta["communities"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c == &json!({ "source": "reddit", "community": "freelance" })));

        let res = request
            .get("/internal/summaries?source=reddit&community=freelance")
            .add_cookie(cookie.clone())
            .await;
        let body: Value = res.json();
        assert_eq!(body["total_items"], 1);
        assert_eq!(body["items"][0]["source"], "reddit");
        assert_eq!(body["items"][0]["community"], "freelance");

        let path = format!("/internal/summaries/{}", summary.id);
        assert_eq!(request.delete(&path).await.status_code(), 401);
        let bulk = "/internal/summaries/bulk-delete";
        let res = request
            .post(bulk)
            .json(&json!({ "ids": [summary.id] }))
            .await;
        assert_eq!(res.status_code(), 401);
        let res = request
            .post(bulk)
            .add_cookie(cookie.clone())
            .json(&json!({ "ids": [i64::MAX] }))
            .await;
        assert_eq!(res.json::<Value>()["deleted"], 0);

        let place = format!("{path}/categories");
        let body = json!({ "categories": ["no_tool", "too_complex"] });
        let res = request.put(&place).json(&body).await;
        assert_eq!(res.status_code(), 401);
        let res = request
            .put(&place)
            .add_cookie(cookie.clone())
            .json(&body)
            .await;
        assert_eq!(res.status_code(), 200);
        let moved: Value = res.json();
        assert_eq!(moved["category"], "no_tool");
        assert_eq!(moved["categories"], json!(["no_tool", "too_complex"]));
        let res = request
            .put(&place)
            .add_cookie(cookie.clone())
            .json(&json!({ "categories": ["nope"] }))
            .await;
        assert_eq!(res.status_code(), 400, "not one of the topic's categories");

        let res = request.delete(&path).add_cookie(cookie.clone()).await;
        assert_eq!(res.status_code(), 200);
        let res = request.get(&path).add_cookie(cookie.clone()).await;
        assert_eq!(res.status_code(), 404, "deleted");
        let res = request.delete(&path).add_cookie(cookie.clone()).await;
        assert_eq!(res.status_code(), 404, "already deleted");
        let res = request.get("/internal/summaries").add_cookie(cookie).await;
        assert_eq!(res.json::<Value>()["total_items"], 1, "the other one stays");
    })
    .await;
    clear_secret(PASSWORD_VAR);
}

#[tokio::test]
#[serial]
async fn summarises_trends_by_week() {
    let password = runtime_secret(PASSWORD_VAR);
    request::<App, _, _>(|request, ctx| async move {
        let res = request
            .post("/auth/login")
            .json(&json!({ "password": password }))
            .await;
        let cookie = res.cookie(COOKIE);

        for (label, community, category, relevance, day) in [
            ("alpha", "agency", "too_complex", 8, 10),
            ("bravo", "freelance", "no_tool", 4, 17),
            ("charlie", "agency", "no_tool", 7, 23),
            // outside the four weeks asked for
            ("delta", "agency", "too_complex", 9, 1),
        ] {
            create_summary(
                &ctx,
                SummarySpec {
                    label,
                    community,
                    category,
                    relevance,
                    day,
                },
            )
            .await;
        }

        let topic = test_topic(&ctx).await;
        let res = request
            .get(&format!(
                "/internal/trends?topic_id={}&weeks=4&until=2026-11-27",
                topic.id
            ))
            .add_cookie(cookie.clone())
            .await;
        assert_eq!(res.status_code(), 200);
        let body: Value = res.json();
        assert_anonymous(&body);
        assert_eq!(body["since"], "2026-11-02");
        assert_eq!(body["total"], 3);
        assert_eq!(body["avg_relevance"], 6.3);
        assert_eq!(
            body["categories"],
            json!([
                { "key": "too_complex", "name": "Too complex", "active": true, "count": 1 },
                { "key": "no_tool", "name": "No tool", "active": true, "count": 2 },
                { "key": "other", "name": "Other", "active": true, "count": 0 }
            ])
        );

        let weeks: Vec<(String, u64, u64)> = body["weeks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| {
                (
                    w["week_start"].as_str().unwrap().to_string(),
                    w["counts"]["too_complex"].as_u64().unwrap_or(0),
                    w["counts"]["no_tool"].as_u64().unwrap_or(0),
                )
            })
            .collect();
        assert_eq!(
            weeks,
            vec![
                ("2026-11-02".to_string(), 0, 0),
                ("2026-11-09".to_string(), 1, 0),
                ("2026-11-16".to_string(), 0, 1),
                ("2026-11-23".to_string(), 0, 1),
            ]
        );
        assert!(body["weeks"][0]["avg_relevance"].is_null());

        assert_eq!(body["tools"], json!([{ "name": "Asana", "count": 3 }]));
        assert_eq!(
            body["communities"],
            json!([
                { "source": "reddit", "community": "agency", "count": 2 },
                { "source": "reddit", "community": "freelance", "count": 1 }
            ])
        );

        let res = request
            .get("/internal/trends?topic_id=999999")
            .add_cookie(cookie)
            .await;
        assert_eq!(res.status_code(), 404, "unknown topic");
    })
    .await;
    clear_secret(PASSWORD_VAR);
}
