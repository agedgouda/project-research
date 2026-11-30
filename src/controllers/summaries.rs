//! The internal JSON API behind the web pages. Every handler requires the
//! signed-in session (`CurrentUser`).

use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

use super::prompts::bad_request;
use crate::{
    dtos::{
        common::Page,
        summaries::{SummaryDetail, SummaryItem},
    },
    models::{
        settings::Settings,
        sources,
        summaries::{self, SummaryFilter},
        topics,
    },
    workers::fetch_summaries::{Worker as FetchSummariesWorker, WorkerArgs as FetchSummariesArgs},
};

#[derive(Debug, Deserialize)]
pub struct ListParams {
    #[serde(flatten)]
    pub filter: SummaryFilter,
    #[serde(flatten)]
    pub pagination: query::PaginationQuery,
}

#[derive(Debug, Serialize)]
pub struct Meta {
    pub sources: Vec<String>,
    pub communities: Vec<Community>,
}

#[derive(Debug, Serialize)]
pub struct Community {
    pub source: String,
    pub community: String,
}

#[derive(Debug, Serialize)]
pub struct FetchStarted {
    pub job_id: String,
}

#[debug_handler]
async fn list(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
    Query(params): Query<ListParams>,
) -> Result<Response> {
    let res = summaries::Model::page(&ctx.db, &params.filter, &params.pagination).await?;
    format::json(Page::<SummaryItem>::from_query(res))
}

#[debug_handler]
async fn show(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
    Path(id): Path<i64>,
) -> Result<Response> {
    let summary = summaries::Model::find_by_id(&ctx.db, id).await?;
    format::json(SummaryDetail::from(summary))
}

#[debug_handler]
async fn remove(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
    Path(id): Path<i64>,
) -> Result<Response> {
    summaries::Model::remove(&ctx.db, id).await?;
    format::empty()
}

#[derive(Debug, Deserialize)]
pub struct BulkDeleteParams {
    pub ids: Vec<i64>,
}

#[derive(Debug, Serialize)]
pub struct BulkDeleted {
    pub deleted: u64,
}

/// The "Delete selected" button on the list.
#[debug_handler]
async fn remove_many(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
    Json(params): Json<BulkDeleteParams>,
) -> Result<Response> {
    let deleted = summaries::Model::remove_many(&ctx.db, &params.ids)
        .await
        .map_err(bad_request)?;
    format::json(BulkDeleted { deleted })
}

#[derive(Debug, Deserialize)]
pub struct PlaceParams {
    /// The main one first; empty means "other".
    pub categories: Vec<String>,
}

/// The categories menu on a summary.
#[debug_handler]
async fn place(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
    Path(id): Path<i64>,
    Json(params): Json<PlaceParams>,
) -> Result<Response> {
    let summary = summaries::Model::place(&ctx.db, id, &params.categories)
        .await
        .map_err(bad_request)?;
    format::json(SummaryDetail::from(summary))
}

#[debug_handler]
async fn meta(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
) -> Result<Response> {
    // The communities the enabled topics read, then any other community
    // that has summaries.
    let settings = Settings::from_context(&ctx)?;
    let mut communities: Vec<Community> = Vec::new();
    for topic in topics::Model::all(&ctx.db).await? {
        for (source, community) in sources::communities_for(&settings, &topic) {
            let known = communities
                .iter()
                .any(|c| c.source == source && c.community.eq_ignore_ascii_case(&community));
            if !known {
                communities.push(Community { source, community });
            }
        }
    }
    for (source, community) in summaries::Model::communities(&ctx.db).await? {
        let known = communities
            .iter()
            .any(|c| c.source == source && c.community.eq_ignore_ascii_case(&community));
        if !known {
            communities.push(Community { source, community });
        }
    }
    let mut source_keys: Vec<String> = communities.iter().map(|c| c.source.clone()).collect();
    source_keys.sort();
    source_keys.dedup();
    format::json(Meta {
        sources: source_keys,
        communities,
    })
}

#[derive(Debug, Deserialize)]
pub struct TrendsParams {
    pub topic_id: i64,
    #[serde(default, deserialize_with = "summaries::empty_as_none")]
    pub weeks: Option<u32>,
    /// Last day included (YYYY-MM-DD); defaults to today (UTC).
    #[serde(default, deserialize_with = "summaries::empty_as_none")]
    pub until: Option<chrono::NaiveDate>,
}

/// Summary counts over time, by category, tool and community.
#[debug_handler]
async fn trends(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
    Query(params): Query<TrendsParams>,
) -> Result<Response> {
    let until = params
        .until
        .unwrap_or_else(|| chrono::Utc::now().date_naive());
    let topic = topics::Model::find_by_id(&ctx.db, params.topic_id).await?;
    let trends =
        summaries::Model::trends(&ctx.db, topic.id, params.weeks.unwrap_or(12), until).await?;
    format::json(trends)
}

/// The "Fetch now" button: queue a fetch run without waiting for it.
#[debug_handler]
async fn fetch_now(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
) -> Result<Response> {
    let job_id = FetchSummariesWorker::perform_later(&ctx, FetchSummariesArgs {}).await?;
    tracing::info!(job_id, "manual content fetch queued");
    format::json(FetchStarted { job_id })
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/internal")
        .add("/summaries", get(list))
        .add("/summaries/bulk-delete", post(remove_many))
        .add("/summaries/{id}", get(show))
        .add("/summaries/{id}", delete(remove))
        .add("/summaries/{id}/categories", put(place))
        .add("/meta", get(meta))
        .add("/trends", get(trends))
        .add("/fetch", post(fetch_now))
}
