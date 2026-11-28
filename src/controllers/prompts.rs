//! Editing a topic's prompts. Signed-in session only; part of the web pages'
//! internal API.

use loco_rs::prelude::*;
use serde::Deserialize;

use crate::models::{prompts, topics};

#[derive(Debug, Deserialize)]
pub struct SaveParams {
    pub body: String,
}

/// Every editable prompt with its current and default text.
#[debug_handler]
async fn list(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
    Path(topic_id): Path<i64>,
) -> Result<Response> {
    let topic = topics::Model::find_by_id(&ctx.db, topic_id).await?;
    format::json(prompts::Model::list(&ctx.db, topic.id).await?)
}

/// Saves new text for one prompt; used from the next fetch on.
#[debug_handler]
async fn save(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
    Path((topic_id, key)): Path<(i64, String)>,
    Json(params): Json<SaveParams>,
) -> Result<Response> {
    let topic = topics::Model::find_by_id(&ctx.db, topic_id).await?;
    prompts::Model::save(&ctx.db, topic.id, &key, &params.body)
        .await
        .map_err(bad_request)?;
    format::json(prompts::Model::list(&ctx.db, topic.id).await?)
}

/// Puts one prompt back to its default text.
#[debug_handler]
async fn reset(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
    Path((topic_id, key)): Path<(i64, String)>,
) -> Result<Response> {
    let topic = topics::Model::find_by_id(&ctx.db, topic_id).await?;
    prompts::Model::reset(&ctx.db, topic.id, &key).await?;
    format::json(prompts::Model::list(&ctx.db, topic.id).await?)
}

/// Validation messages become 400s; an unknown key stays a 404.
pub fn bad_request(err: ModelError) -> Error {
    match err {
        ModelError::Message(msg) => Error::BadRequest(msg),
        other => other.into(),
    }
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/internal/topics/{topic_id}/prompts")
        .add("/", get(list))
        .add("/{key}", put(save))
        .add("/{key}", delete(reset))
}
