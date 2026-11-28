//! Sign-in for the web pages. The password is generated at runtime.

use loco_rs::testing::prelude::*;
use project_research::app::App;
use serde_json::json;
use serial_test::serial;

use super::support::{clear_secret, runtime_secret};

const PASSWORD_VAR: &str = "APP_LOGIN_PASSWORD";
const COOKIE: &str = "project_research_session";

#[tokio::test]
#[serial]
async fn signs_in_with_the_right_password_only() {
    let password = runtime_secret(PASSWORD_VAR);
    request::<App, _, _>(|request, _ctx| async move {
        let res = request.get("/auth/me").await;
        assert_eq!(res.status_code(), 401);

        let res = request
            .post("/auth/login")
            .json(&json!({ "password": "wrong" }))
            .await;
        assert_eq!(res.status_code(), 401);

        let res = request
            .post("/auth/login")
            .json(&json!({ "password": password }))
            .await;
        assert_eq!(res.status_code(), 200);
        let cookie = res.cookie(COOKIE);
        assert!(
            cookie.http_only().unwrap_or(false),
            "session cookie is HttpOnly"
        );

        let res = request.get("/auth/me").add_cookie(cookie).await;
        assert_eq!(res.status_code(), 200);
    })
    .await;
    clear_secret(PASSWORD_VAR);
}

#[tokio::test]
#[serial]
async fn nobody_signs_in_when_no_password_is_configured() {
    clear_secret(PASSWORD_VAR);
    request::<App, _, _>(|request, _ctx| async move {
        let res = request
            .post("/auth/login")
            .json(&json!({ "password": "" }))
            .await;
        assert_eq!(res.status_code(), 401);
    })
    .await;
}
