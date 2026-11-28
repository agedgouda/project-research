//! Topics and their categories. Signed-in session only; part of the web
//! pages' internal API.

use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

use super::prompts::bad_request;
use crate::models::{
    summaries,
    topic_categories::{self, CategoryParams, CategoryView, ORIGIN_PERSON},
    topics::{self, TopicParams, TopicView, SOURCES},
};

/// A topic with every category it has had, active first.
#[derive(Debug, Serialize)]
pub struct TopicDetail {
    #[serde(flatten)]
    pub topic: TopicView,
    pub categories: Vec<CategoryView>,
    pub summary_count: u64,
    /// Summaries of content posted in the last 7 days.
    pub summaries_this_week: u64,
}

#[derive(Debug, Serialize)]
pub struct TopicList {
    pub topics: Vec<TopicDetail>,
    /// Every source a topic can pick.
    pub sources: &'static [&'static str],
}

#[derive(Debug, Deserialize)]
pub struct MergeParams {
    pub into: String,
}

async fn detail(db: &DatabaseConnection, topic: &topics::Model) -> Result<TopicDetail> {
    let mut categories: Vec<CategoryView> = topic_categories::Model::all_for(db, topic.id)
        .await?
        .iter()
        .map(CategoryView::from)
        .collect();
    categories.sort_by_key(|c| !c.active);
    let (summary_count, summaries_this_week) = summaries::Model::counts_for(db, topic.id).await?;
    Ok(TopicDetail {
        topic: TopicView::from(topic),
        categories,
        summary_count,
        summaries_this_week,
    })
}

async fn render(db: &DatabaseConnection, topic_id: i64) -> Result<Response> {
    let topic = topics::Model::find_by_id(db, topic_id).await?;
    format::json(detail(db, &topic).await?)
}

#[debug_handler]
async fn list(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
) -> Result<Response> {
    let mut out = Vec::new();
    for topic in topics::Model::all(&ctx.db).await? {
        out.push(detail(&ctx.db, &topic).await?);
    }
    format::json(TopicList {
        topics: out,
        sources: SOURCES,
    })
}

#[debug_handler]
async fn show(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
    Path(id): Path<i64>,
) -> Result<Response> {
    render(&ctx.db, id).await
}

#[debug_handler]
async fn create(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
    Json(params): Json<TopicParams>,
) -> Result<Response> {
    let topic = topics::Model::create(&ctx.db, &params)
        .await
        .map_err(bad_request)?;
    render(&ctx.db, topic.id).await
}

#[debug_handler]
async fn update(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
    Path(id): Path<i64>,
    Json(params): Json<TopicParams>,
) -> Result<Response> {
    let topic = topics::Model::find_by_id(&ctx.db, id).await?;
    topic
        .update_from(&ctx.db, &params)
        .await
        .map_err(bad_request)?;
    render(&ctx.db, id).await
}

#[debug_handler]
async fn add_category(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
    Path(id): Path<i64>,
    Json(params): Json<CategoryParams>,
) -> Result<Response> {
    let topic = topics::Model::find_by_id(&ctx.db, id).await?;
    topic_categories::Model::add(&ctx.db, topic.id, &params, ORIGIN_PERSON)
        .await
        .map_err(bad_request)?;
    render(&ctx.db, id).await
}

#[debug_handler]
async fn edit_category(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
    Path((id, key)): Path<(i64, String)>,
    Json(params): Json<CategoryParams>,
) -> Result<Response> {
    let topic = topics::Model::find_by_id(&ctx.db, id).await?;
    topic_categories::Model::edit(&ctx.db, topic.id, &key, &params)
        .await
        .map_err(bad_request)?;
    render(&ctx.db, id).await
}

#[debug_handler]
async fn drop_category(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
    Path((id, key)): Path<(i64, String)>,
) -> Result<Response> {
    let topic = topics::Model::find_by_id(&ctx.db, id).await?;
    topic_categories::Model::drop_category(&ctx.db, topic.id, &key).await?;
    render(&ctx.db, id).await
}

#[debug_handler]
async fn merge_category(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
    Path((id, key)): Path<(i64, String)>,
    Json(params): Json<MergeParams>,
) -> Result<Response> {
    let topic = topics::Model::find_by_id(&ctx.db, id).await?;
    topic_categories::Model::merge(&ctx.db, topic.id, &key, &params.into)
        .await
        .map_err(bad_request)?;
    render(&ctx.db, id).await
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/internal/topics")
        .add("/", get(list))
        .add("/", post(create))
        .add("/{id}", get(show))
        .add("/{id}", put(update))
        .add("/{id}/categories", post(add_category))
        .add("/{id}/categories/{key}", put(edit_category))
        .add("/{id}/categories/{key}", delete(drop_category))
        .add("/{id}/categories/{key}/merge", post(merge_category))
}
