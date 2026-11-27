//! The internal JSON API behind the web pages. Every handler requires the
//! signed-in session (`CurrentUser`).

use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{
    dtos::{
        common::Page,
        leads::{LeadDetail, LeadSummary},
    },
    models::{
        leads::{self, LeadFilter, LeadStatus},
        settings::Settings,
    },
    workers::fetch_leads::{Worker as FetchLeadsWorker, WorkerArgs as FetchLeadsArgs},
};

#[derive(Debug, Deserialize)]
pub struct ListParams {
    #[serde(flatten)]
    pub filter: LeadFilter,
    #[serde(flatten)]
    pub pagination: query::PaginationQuery,
}

#[derive(Debug, Deserialize)]
pub struct UpdateParams {
    pub status: Option<LeadStatus>,
    pub notes: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Meta {
    pub subreddits: Vec<String>,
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
    let res = leads::Model::page(&ctx.db, &params.filter, &params.pagination).await?;
    format::json(Page::<LeadSummary>::from_query(res))
}

#[debug_handler]
async fn show(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
    Path(id): Path<i64>,
) -> Result<Response> {
    let lead = leads::Model::find_by_id(&ctx.db, id).await?;
    format::json(LeadDetail::from(lead))
}

#[debug_handler]
async fn update(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
    Path(id): Path<i64>,
    Json(params): Json<UpdateParams>,
) -> Result<Response> {
    let mut lead = leads::Model::find_by_id(&ctx.db, id).await?;
    if let Some(notes) = &params.notes {
        lead = lead.into_active_model().set_notes(&ctx.db, notes).await?;
    }
    if let Some(status) = params.status {
        lead = lead.into_active_model().set_status(&ctx.db, status).await?;
    }
    format::json(LeadDetail::from(lead))
}

#[debug_handler]
async fn meta(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
) -> Result<Response> {
    let mut subreddits = Settings::from_context(&ctx)?.subreddits;
    for sub in leads::Model::subreddits(&ctx.db).await? {
        if !subreddits.iter().any(|s| s.eq_ignore_ascii_case(&sub)) {
            subreddits.push(sub);
        }
    }
    format::json(Meta { subreddits })
}

/// The "Fetch now" button: queue a fetch run without waiting for it.
#[debug_handler]
async fn fetch_now(
    CurrentUser(_operator): CurrentUser<String>,
    State(ctx): State<AppContext>,
) -> Result<Response> {
    let job_id = FetchLeadsWorker::perform_later(&ctx, FetchLeadsArgs {}).await?;
    tracing::info!(job_id, "manual lead fetch queued");
    format::json(FetchStarted { job_id })
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/internal")
        .add("/leads", get(list))
        .add("/leads/{id}", get(show))
        .add("/leads/{id}", patch(update))
        .add("/meta", get(meta))
        .add("/fetch", post(fetch_now))
}
