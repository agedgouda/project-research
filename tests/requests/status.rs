//! The Status page's API.

use loco_rs::testing::prelude::*;
use project_research::{
    app::App,
    models::task_statuses::{topic_key, Model, REBUILD},
};
use serde_json::{json, Value};
use serial_test::serial;

use super::support::{runtime_secret, test_topic};

const PASSWORD_VAR: &str = "APP_LOGIN_PASSWORD";
const COOKIE: &str = "project_research_session";

#[tokio::test]
#[serial]
async fn requires_sign_in() {
    request::<App, _, _>(|request, _ctx| async move {
        assert_eq!(request.get("/internal/status").await.status_code(), 401);
        let res = request
            .post("/internal/status/dismiss")
            .json(&json!({ "key": "rebuild:1" }))
            .await;
        assert_eq!(res.status_code(), 401);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn shows_and_clears_a_failed_task() {
    let password = runtime_secret(PASSWORD_VAR);
    request::<App, _, _>(|request, ctx| async move {
        let res = request
            .post("/auth/login")
            .json(&json!({ "password": password }))
            .await;
        let cookie = res.cookie(COOKIE);
        let topic = test_topic(&ctx).await;
        let key = topic_key(REBUILD, topic.id);
        let failed = Err("no categories".to_string());
        Model::note(&ctx.db, &key, &failed).await;

        let res = request
            .get("/internal/status")
            .add_cookie(cookie.clone())
            .await;
        assert_eq!(res.status_code(), 200);
        let status: Value = res.json();
        assert_eq!(status["problems"], 1);
        let task = status["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["key"] == key.as_str())
            .unwrap();
        assert_eq!(task["state"], "failed");
        assert_eq!(task["message"], "no categories");

        let res = request
            .post("/internal/status/dismiss")
            .add_cookie(cookie.clone())
            .json(&json!({ "key": key }))
            .await;
        let status: Value = res.json();
        assert_eq!(status["problems"], 0);

        let res = request
            .post("/internal/status/dismiss")
            .add_cookie(cookie)
            .json(&json!({ "key": "fetch" }))
            .await;
        assert_eq!(res.status_code(), 400);
    })
    .await;
}
