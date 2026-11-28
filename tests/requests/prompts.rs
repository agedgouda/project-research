//! The prompt editor's API.

use loco_rs::testing::prelude::*;
use project_research::{app::App, models::prompts};
use serde_json::{json, Value};
use serial_test::serial;

use super::support::{clear_secret, runtime_secret, test_topic};

const PASSWORD_VAR: &str = "APP_LOGIN_PASSWORD";
const COOKIE: &str = "project_research_session";

fn find<'a>(list: &'a Value, key: &str) -> &'a Value {
    list.as_array()
        .unwrap()
        .iter()
        .find(|p| p["key"] == key)
        .unwrap_or_else(|| panic!("no prompt {key}"))
}

#[tokio::test]
#[serial]
async fn requires_sign_in() {
    request::<App, _, _>(|request, _ctx| async move {
        assert_eq!(
            request
                .get("/internal/topics/1/prompts")
                .await
                .status_code(),
            401
        );
        let res = request
            .put("/internal/topics/1/prompts/instructions")
            .json(&json!({ "body": "x" }))
            .await;
        assert_eq!(res.status_code(), 401);
        let res = request
            .delete("/internal/topics/1/prompts/instructions")
            .await;
        assert_eq!(res.status_code(), 401);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn edits_and_resets_prompts() {
    let password = runtime_secret(PASSWORD_VAR);
    request::<App, _, _>(|request, ctx| async move {
        let res = request
            .post("/auth/login")
            .json(&json!({ "password": password }))
            .await;
        let cookie = res.cookie(COOKIE);
        let topic = test_topic(&ctx).await;
        let base = format!("/internal/topics/{}/prompts", topic.id);

        let res = request.get(&base).add_cookie(cookie.clone()).await;
        assert_eq!(res.status_code(), 200);
        let list: Value = res.json();
        assert_eq!(list.as_array().unwrap().len(), prompts::DEFS.len());
        let summary = find(&list, "field.summary");
        assert_eq!(summary["is_default"], true);
        assert_eq!(summary["body"], summary["default"]);

        let res = request
            .put(&format!("{base}/field.summary"))
            .add_cookie(cookie.clone())
            .json(&json!({ "body": "  One sentence.  " }))
            .await;
        assert_eq!(res.status_code(), 200);
        let summary = find(&res.json::<Value>(), "field.summary").clone();
        assert_eq!(summary["body"], "One sentence.");
        assert_eq!(summary["is_default"], false);

        let current = prompts::Model::current(&ctx.db, topic.id, &topic.name)
            .await
            .unwrap();
        assert_eq!(
            current.field("summary"),
            "One sentence.",
            "used by the fetch job"
        );

        let res = request
            .put(&format!("{base}/field.summary"))
            .add_cookie(cookie.clone())
            .json(&json!({ "body": "   " }))
            .await;
        assert_eq!(res.status_code(), 400, "empty text rejected");

        let res = request
            .put(&format!("{base}/nope"))
            .add_cookie(cookie.clone())
            .json(&json!({ "body": "x" }))
            .await;
        assert_eq!(res.status_code(), 404);

        let res = request
            .delete(&format!("{base}/field.summary"))
            .add_cookie(cookie.clone())
            .await;
        assert_eq!(res.status_code(), 200);
        let summary = find(&res.json::<Value>(), "field.summary").clone();
        assert_eq!(summary["is_default"], true);

        let current = prompts::Model::current(&ctx.db, topic.id, &topic.name)
            .await
            .unwrap();
        assert_eq!(
            current.field("summary"),
            prompts::def("field.summary").unwrap().default
        );
    })
    .await;
    clear_secret(PASSWORD_VAR);
}
