//! The internal API behind the web pages.

use loco_rs::testing::prelude::*;
use project_hell::{app::App, models::classifier::Category};
use serde_json::{json, Value};
use serial_test::serial;

use super::support::{assert_anonymous, clear_secret, create_lead, runtime_secret, LeadSpec};

const PASSWORD_VAR: &str = "APP_LOGIN_PASSWORD";
const COOKIE: &str = "project_research_session";

#[tokio::test]
#[serial]
async fn requires_sign_in() {
    request::<App, _, _>(|request, _ctx| async move {
        assert_eq!(request.get("/internal/leads").await.status_code(), 401);
        assert_eq!(request.get("/internal/leads/1").await.status_code(), 401);
        assert_eq!(
            request
                .patch("/internal/leads/1")
                .json(&json!({"status": "replied"}))
                .await
                .status_code(),
            401
        );
        assert_eq!(request.post("/internal/fetch").await.status_code(), 401);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn lists_searches_and_updates_leads() {
    let password = runtime_secret(PASSWORD_VAR);
    request::<App, _, _>(|request, ctx| async move {
        let res = request
            .post("/auth/login")
            .json(&json!({ "password": password }))
            .await;
        assert_eq!(res.status_code(), 200);
        let cookie = res.cookie(COOKIE);

        let lead = create_lead(
            &ctx,
            LeadSpec {
                label: "xray",
                subreddit: "agency",
                category: Category::TooComplex,
                fit_score: 8,
                day: 10,
            },
        )
        .await;
        create_lead(
            &ctx,
            LeadSpec {
                label: "yankee",
                subreddit: "freelance",
                category: Category::NoTool,
                fit_score: 5,
                day: 11,
            },
        )
        .await;

        let res = request
            .get("/internal/leads?page=1&page_size=10")
            .add_cookie(cookie.clone())
            .await;
        assert_eq!(res.status_code(), 200);
        let body: Value = res.json();
        assert_anonymous(&body);
        assert_eq!(body["total_items"], 2);
        assert_ne!(body["items"][0]["id"], lead.id, "newest first");

        let res = request
            .get("/internal/leads?q=xray&min_score=")
            .add_cookie(cookie.clone())
            .await;
        let body: Value = res.json();
        assert_eq!(body["total_items"], 1);
        assert_eq!(body["items"][0]["id"], lead.id);

        let res = request
            .get("/internal/leads?until=2026-11-10")
            .add_cookie(cookie.clone())
            .await;
        assert_eq!(res.json::<Value>()["total_items"], 1);

        let res = request
            .patch(&format!("/internal/leads/{}", lead.id))
            .add_cookie(cookie.clone())
            .json(&json!({ "notes": "Reply mentioning the 5 minute setup" }))
            .await;
        assert_eq!(res.status_code(), 200);
        assert_eq!(
            res.json::<Value>()["notes"],
            "Reply mentioning the 5 minute setup"
        );

        let res = request
            .patch(&format!("/internal/leads/{}", lead.id))
            .add_cookie(cookie.clone())
            .json(&json!({ "status": "replied" }))
            .await;
        assert_eq!(res.json::<Value>()["status"], "replied");

        let res = request
            .patch(&format!("/internal/leads/{}", lead.id))
            .add_cookie(cookie.clone())
            .json(&json!({ "status": "archived" }))
            .await;
        assert!(
            res.status_code().is_client_error(),
            "unknown status rejected"
        );

        let res = request
            .get("/internal/leads?status=new")
            .add_cookie(cookie.clone())
            .await;
        assert_eq!(res.json::<Value>()["total_items"], 1);

        let res = request.get("/internal/meta").add_cookie(cookie).await;
        let subs = res.json::<Value>()["subreddits"].clone();
        assert!(subs.as_array().unwrap().iter().any(|s| s == "freelance"));
    })
    .await;
    clear_secret(PASSWORD_VAR);
}
