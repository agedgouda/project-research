//! Editing the prompts sent to Claude. Signed-in session only; part of the
//! web pages' internal API.

use loco_rs::prelude::*;
use serde::Deserialize;

use crate::models::prompts;

#[derive(Debug, Deserialize)]
pub struct SaveParams {
    pub body: String,
}

/// Every editable prompt with its current and default text.
#[debug_handler]
async fn list(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
) -> Result<Response> {
    format::json(prompts::Model::list(&ctx.db).await?)
}

/// Saves new text for one prompt; used from the next fetch on.
#[debug_handler]
async fn save(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
    Path(key): Path<String>,
    Json(params): Json<SaveParams>,
) -> Result<Response> {
    prompts::Model::save(&ctx.db, &key, &params.body)
        .await
        .map_err(bad_request)?;
    format::json(prompts::Model::list(&ctx.db).await?)
}

/// Puts one prompt back to its default text.
#[debug_handler]
async fn reset(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
    Path(key): Path<String>,
) -> Result<Response> {
    prompts::Model::reset(&ctx.db, &key).await?;
    format::json(prompts::Model::list(&ctx.db).await?)
}

/// Validation messages become 400s; an unknown key stays a 404.
fn bad_request(err: ModelError) -> Error {
    match err {
        ModelError::Message(msg) => Error::BadRequest(msg),
        other => other.into(),
    }
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/internal/prompts")
        .add("/", get(list))
        .add("/{key}", put(save))
        .add("/{key}", delete(reset))
}
