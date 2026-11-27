//! Sign-in for the web pages: one shared password (`APP_LOGIN_PASSWORD`),
//! remembered in Loco's signed session cookie.

use std::time::Duration;

use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

use crate::models::settings::{secret_matches, Settings};

/// The id stored in the session once signed in. There is a single operator.
pub const OPERATOR: &str = "operator";

#[derive(Debug, Deserialize)]
pub struct LoginParams {
    pub password: String,
}

#[derive(Debug, Serialize)]
pub struct SessionStatus {
    pub signed_in: bool,
}

#[debug_handler]
async fn login(
    State(ctx): State<AppContext>,
    session: Session,
    Json(params): Json<LoginParams>,
) -> Result<impl IntoResponse> {
    let expected = Settings::from_context(&ctx)?.access.login_password;
    if !secret_matches(&params.password, &expected) {
        // Slow down guessing.
        tokio::time::sleep(Duration::from_millis(750)).await;
        tracing::warn!("failed sign-in attempt");
        return Err(Error::Unauthorized("wrong password".to_string()));
    }
    let session = session.renew().set_user_id(OPERATOR);
    Ok((session, format::json(SessionStatus { signed_in: true })?))
}

#[debug_handler]
async fn logout(State(_ctx): State<AppContext>, session: Session) -> Result<impl IntoResponse> {
    Ok((
        session.clear(),
        format::json(SessionStatus { signed_in: false })?,
    ))
}

#[debug_handler]
async fn me(
    CurrentUser(_operator): CurrentUser<String>,
    State(_ctx): State<AppContext>,
) -> Result<Response> {
    format::json(SessionStatus { signed_in: true })
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/auth")
        .add("/login", post(login))
        .add("/logout", post(logout))
        .add("/me", get(me))
}
