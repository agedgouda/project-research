//! The Status page: how every task is going. Signed-in session only; part of
//! the web pages' internal API.

use loco_rs::prelude::*;
use serde::Deserialize;

use super::prompts::bad_request;
use crate::models::{app_status, task_statuses};

#[derive(Debug, Deserialize)]
pub struct DismissParams {
    pub key: String,
}

#[debug_handler]
async fn show(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
) -> Result<Response> {
    format::json(app_status::load(&ctx).await?)
}

/// Clears a finished topic task, such as a failed rebuild.
#[debug_handler]
async fn dismiss(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
    Json(params): Json<DismissParams>,
) -> Result<Response> {
    task_statuses::Model::dismiss(&ctx.db, &params.key)
        .await
        .map_err(bad_request)?;
    format::json(app_status::load(&ctx).await?)
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/internal/status")
        .add("/", get(show))
        .add("/dismiss", post(dismiss))
}
