//! The public, read-only API for external apps. Requires
//! `Authorization: Bearer <APP_API_KEY>`; see README.md.

use loco_rs::prelude::*;
use serde::Deserialize;

use super::extractors::ApiKey;
use crate::{
    dtos::summaries::{ComplaintList, SummaryDetail},
    models::summaries::{self, empty_as_none, SummaryFilter},
};

const DEFAULT_LIMIT: u64 = 50;
const MAX_LIMIT: u64 = 200;

#[derive(Debug, Deserialize)]
pub struct ListParams {
    #[serde(flatten)]
    pub filter: SummaryFilter,
    #[serde(default, deserialize_with = "empty_as_none")]
    pub limit: Option<u64>,
    #[serde(default, deserialize_with = "empty_as_none")]
    pub offset: Option<u64>,
}

#[debug_handler]
async fn list(
    _key: ApiKey,
    State(ctx): State<AppContext>,
    Query(params): Query<ListParams>,
) -> Result<Response> {
    let limit = params.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let offset = params.offset.unwrap_or(0);
    let (rows, total) = summaries::Model::search(&ctx.db, &params.filter, limit, offset).await?;
    format::json(ComplaintList {
        items: rows.into_iter().map(SummaryDetail::from).collect(),
        total,
        limit,
        offset,
    })
}

#[debug_handler]
async fn show(
    _key: ApiKey,
    State(ctx): State<AppContext>,
    Path(id): Path<i64>,
) -> Result<Response> {
    let summary = summaries::Model::find_by_id(&ctx.db, id).await?;
    format::json(SummaryDetail::from(summary))
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/complaints")
        .add("/", get(list))
        .add("/{id}", get(show))
}
