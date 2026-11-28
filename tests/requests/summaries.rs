//! The internal API behind the web pages.

use loco_rs::testing::prelude::*;
use project_research::{app::App, models::classifier::Category};
use serde_json::{json, Value};
use serial_test::serial;

use super::support::{assert_anonymous, clear_secret, create_summary, runtime_secret, SummarySpec};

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
        assert_eq!(request.get("/internal/trends").await.status_code(), 401);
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
                category: Category::TooComplex,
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
                category: Category::NoTool,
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
            ("alpha", "agency", Category::TooComplex, 8, 10),
            ("bravo", "freelance", Category::NoTool, 4, 17),
            ("charlie", "agency", Category::NoTool, 7, 23),
            // outside the four weeks asked for
            ("delta", "agency", Category::TooComplex, 9, 1),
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

        let res = request
            .get("/internal/trends?weeks=4&until=2026-11-27")
            .add_cookie(cookie)
            .await;
        assert_eq!(res.status_code(), 200);
        let body: Value = res.json();
        assert_anonymous(&body);
        assert_eq!(body["since"], "2026-11-02");
        assert_eq!(body["total"], 3);
        assert_eq!(body["too_complex"], 1);
        assert_eq!(body["no_tool"], 2);
        assert_eq!(body["avg_relevance"], 6.3);

        let weeks: Vec<(String, u64, u64)> = body["weeks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| {
                (
                    w["week_start"].as_str().unwrap().to_string(),
                    w["too_complex"].as_u64().unwrap(),
                    w["no_tool"].as_u64().unwrap(),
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
    })
    .await;
    clear_secret(PASSWORD_VAR);
}
