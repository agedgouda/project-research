//! Integration tests for the public `/api/complaints` API. The API key is
//! generated at runtime for each test.

use loco_rs::testing::prelude::*;
use project_research::{app::App, models::classifier::Category};
use serde_json::Value;
use serial_test::serial;

use super::support::{assert_anonymous, clear_secret, create_summary, runtime_secret, SummarySpec};

const KEY_VAR: &str = "APP_API_KEY";

fn ids(body: &Value) -> Vec<i64> {
    body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_i64().unwrap())
        .collect()
}

#[tokio::test]
#[serial]
async fn rejects_requests_without_a_valid_key() {
    let _key = runtime_secret(KEY_VAR);
    request::<App, _, _>(|request, _ctx| async move {
        let res = request.get("/api/complaints").await;
        assert_eq!(res.status_code(), 401);

        let res = request
            .get("/api/complaints")
            .authorization_bearer("not-the-key")
            .await;
        assert_eq!(res.status_code(), 401);

        let res = request.get("/api/complaints/1").await;
        assert_eq!(res.status_code(), 401);
    })
    .await;
    clear_secret(KEY_VAR);
}

#[tokio::test]
#[serial]
async fn rejects_everything_when_no_key_is_configured() {
    clear_secret(KEY_VAR);
    request::<App, _, _>(|request, _ctx| async move {
        let res = request
            .get("/api/complaints")
            .authorization_bearer("")
            .await;
        assert_eq!(res.status_code(), 401);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn lists_and_filters_complaints() {
    let key = runtime_secret(KEY_VAR);
    request::<App, _, _>(|request, ctx| async move {
        let a = create_summary(
            &ctx,
            SummarySpec {
                label: "alpha",
                community: "agency",
                category: Category::TooComplex,
                relevance: 9,
                day: 20,
            },
        )
        .await;
        let b = create_summary(
            &ctx,
            SummarySpec {
                label: "bravo",
                community: "freelance",
                category: Category::NoTool,
                relevance: 4,
                day: 21,
            },
        )
        .await;
        let c = create_summary(
            &ctx,
            SummarySpec {
                label: "charlie",
                community: "agency",
                category: Category::NoTool,
                relevance: 7,
                day: 22,
            },
        )
        .await;

        let res = request
            .get("/api/complaints")
            .authorization_bearer(&key)
            .await;
        assert_eq!(res.status_code(), 200);
        let body: Value = res.json();
        assert_anonymous(&body);
        assert_eq!(body["total"], 3);
        assert_eq!(ids(&body), vec![c.id, b.id, a.id], "newest first");
        assert_eq!(body["items"][0]["pain_points"][0], "too many settings");

        let res = request
            .get("/api/complaints?min_relevance=7")
            .authorization_bearer(&key)
            .await;
        assert_eq!(res.json::<Value>()["total"], 2);

        let res = request
            .get("/api/complaints?community=agency")
            .authorization_bearer(&key)
            .await;
        assert_eq!(ids(&res.json::<Value>()), vec![c.id, a.id]);

        let res = request
            .get("/api/complaints?category=no_tool")
            .authorization_bearer(&key)
            .await;
        assert_eq!(res.json::<Value>()["total"], 2);

        let res = request
            .get("/api/complaints?since=2026-11-21")
            .authorization_bearer(&key)
            .await;
        assert_eq!(res.json::<Value>()["total"], 2);

        let res = request
            .get("/api/complaints?limit=1&offset=1")
            .authorization_bearer(&key)
            .await;
        let body: Value = res.json();
        assert_eq!(body["total"], 3);
        assert_eq!(body["limit"], 1);
        assert_eq!(ids(&body), vec![b.id]);

        let res = request
            .get("/api/complaints?since=yesterday")
            .authorization_bearer(&key)
            .await;
        assert_eq!(res.status_code(), 400);
    })
    .await;
    clear_secret(KEY_VAR);
}

#[tokio::test]
#[serial]
async fn shows_one_complaint_without_identifying_data() {
    let key = runtime_secret(KEY_VAR);
    request::<App, _, _>(|request, ctx| async move {
        let summary = create_summary(
            &ctx,
            SummarySpec {
                label: "delta",
                community: "agency",
                category: Category::TooComplex,
                relevance: 8,
                day: 23,
            },
        )
        .await;

        let res = request
            .get(&format!("/api/complaints/{}", summary.id))
            .authorization_bearer(&key)
            .await;
        assert_eq!(res.status_code(), 200);
        let body: Value = res.json();
        assert_anonymous(&body);
        assert_eq!(body["id"], summary.id);
        assert_eq!(body["team_size"], "2-10", "a band, never an exact number");
        assert_eq!(body["relevance"], 8);
        assert_eq!(body["pain_points"].as_array().unwrap().len(), 2);
        assert_eq!(body["pain_points"][1], "ask [removed]");
        let posted_at = chrono::DateTime::parse_from_rfc3339(body["posted_at"].as_str().unwrap())
            .expect("RFC 3339 timestamp");
        assert_eq!(
            posted_at,
            chrono::DateTime::parse_from_rfc3339("2026-11-23T12:00:00Z").unwrap(),
            "rounded to the hour"
        );

        let res = request
            .get("/api/complaints/999999")
            .authorization_bearer(&key)
            .await;
        assert_eq!(res.status_code(), 404);
    })
    .await;
    clear_secret(KEY_VAR);
}
