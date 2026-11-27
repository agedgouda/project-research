//! Integration tests for the public `/api/complaints` API. The API key is
//! generated at runtime for each test.

use loco_rs::testing::prelude::*;
use project_hell::{
    app::App,
    models::{classifier::Category, leads::LeadStatus},
};
use sea_orm::IntoActiveModel;
use serde_json::Value;
use serial_test::serial;

use super::support::{assert_anonymous, clear_secret, create_lead, runtime_secret, LeadSpec};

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
        let a = create_lead(
            &ctx,
            LeadSpec {
                label: "alpha",
                subreddit: "agency",
                category: Category::TooComplex,
                fit_score: 9,
                day: 20,
            },
        )
        .await;
        let b = create_lead(
            &ctx,
            LeadSpec {
                label: "bravo",
                subreddit: "freelance",
                category: Category::NoTool,
                fit_score: 4,
                day: 21,
            },
        )
        .await;
        let c = create_lead(
            &ctx,
            LeadSpec {
                label: "charlie",
                subreddit: "agency",
                category: Category::NoTool,
                fit_score: 7,
                day: 22,
            },
        )
        .await;
        c.clone()
            .into_active_model()
            .set_status(&ctx.db, LeadStatus::Replied)
            .await
            .expect("status set");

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
            .get("/api/complaints?min_score=7")
            .authorization_bearer(&key)
            .await;
        assert_eq!(res.json::<Value>()["total"], 2);

        let res = request
            .get("/api/complaints?status=new&subreddit=agency")
            .authorization_bearer(&key)
            .await;
        assert_eq!(ids(&res.json::<Value>()), vec![a.id]);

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
        let lead = create_lead(
            &ctx,
            LeadSpec {
                label: "delta",
                subreddit: "agency",
                category: Category::TooComplex,
                fit_score: 8,
                day: 23,
            },
        )
        .await;

        let res = request
            .get(&format!("/api/complaints/{}", lead.id))
            .authorization_bearer(&key)
            .await;
        assert_eq!(res.status_code(), 200);
        let body: Value = res.json();
        assert_anonymous(&body);
        assert_eq!(body["id"], lead.id);
        assert_eq!(
            body["suggested_angle"],
            "Show how quickly a 4 person team can get going."
        );
        assert_eq!(body["pain_points"].as_array().unwrap().len(), 2);
        assert_eq!(body["pain_points"][1], "ask [removed]");
        let created_at = chrono::DateTime::parse_from_rfc3339(body["created_at"].as_str().unwrap())
            .expect("RFC 3339 timestamp");
        assert_eq!(
            created_at,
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
