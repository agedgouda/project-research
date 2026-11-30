//! Every Reddit item the fetch job has looked at, keyed by the HMAC hash of
//! its id (`privacy::hash_item_id`), never the id itself.
//!
//! This is what guarantees an item is processed once: a run "claims" an id by
//! inserting it, and the unique index on `item_hash` makes the claim atomic,
//! so two overlapping runs can never both classify the same item.

use std::collections::HashSet;

use loco_rs::prelude::*;
use sea_orm::TryInsertResult;

pub use super::_entities::seen_items::{self, ActiveModel, Column, Entity, Model};
pub type SeenItems = Entity;

/// Why an item was set aside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Did not pass the keyword pre-filter, or was deleted/bot noise.
    Filtered,
    /// Claimed; classification in progress.
    Classifying,
    /// Classified as not relevant, or scored below the minimum relevance.
    NotRelevant,
    /// The model declined to classify it.
    Refused,
    /// Saved as a summary.
    Summary,
}

impl Outcome {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Filtered => "filtered",
            Self::Classifying => "classifying",
            Self::NotRelevant => "not_relevant",
            Self::Refused => "refused",
            Self::Summary => "summary",
        }
    }
}

#[async_trait::async_trait]
impl ActiveModelBehavior for ActiveModel {
    async fn before_save<C>(self, _db: &C, insert: bool) -> std::result::Result<Self, DbErr>
    where
        C: ConnectionTrait,
    {
        if !insert && self.updated_at.is_unchanged() {
            let mut this = self;
            this.updated_at = sea_orm::ActiveValue::Set(chrono::Utc::now().into());
            Ok(this)
        } else {
            Ok(self)
        }
    }
}

fn new_row(topic_id: i64, item_hash: &str, outcome: Outcome) -> ActiveModel {
    let now: DateTimeWithTimeZone = chrono::Utc::now().into();
    ActiveModel {
        topic_id: ActiveValue::Set(topic_id),
        item_hash: ActiveValue::Set(item_hash.to_string()),
        outcome: ActiveValue::Set(outcome.as_str().to_string()),
        created_at: ActiveValue::Set(now),
        updated_at: ActiveValue::Set(now),
        ..Default::default()
    }
}

impl Model {
    /// Which of `ids` `topic_id` has seen before. Each topic keeps its own
    /// record, so one item can count once for every topic it fits.
    ///
    /// # Errors
    /// On database errors.
    pub async fn existing(
        db: &DatabaseConnection,
        topic_id: i64,
        ids: &[String],
    ) -> ModelResult<HashSet<String>> {
        if ids.is_empty() {
            return Ok(HashSet::new());
        }
        let rows = Entity::find()
            .filter(Column::TopicId.eq(topic_id))
            .filter(
                model::query::condition()
                    .is_in(Column::ItemHash, ids.iter().cloned())
                    .build(),
            )
            .all(db)
            .await?;
        Ok(rows.into_iter().map(|r| r.item_hash).collect())
    }

    /// Records `ids` as seen with `outcome`, skipping any already recorded.
    ///
    /// # Errors
    /// On database errors.
    pub async fn mark_all(
        db: &DatabaseConnection,
        topic_id: i64,
        ids: &[String],
        outcome: Outcome,
    ) -> ModelResult<()> {
        if ids.is_empty() {
            return Ok(());
        }
        Entity::insert_many(ids.iter().map(|id| new_row(topic_id, id, outcome)))
            .on_conflict_do_nothing_on([Column::TopicId, Column::ItemHash])
            .exec(db)
            .await?;
        Ok(())
    }

    /// Claims `item_hash` for processing. `false` means another run (or an
    /// earlier one) already has it, and the caller must skip it.
    ///
    /// # Errors
    /// On database errors.
    pub async fn claim(
        db: &DatabaseConnection,
        topic_id: i64,
        item_hash: &str,
    ) -> ModelResult<bool> {
        let res = Entity::insert(new_row(topic_id, item_hash, Outcome::Classifying))
            .on_conflict_do_nothing_on([Column::TopicId, Column::ItemHash])
            .exec(db)
            .await?;
        Ok(matches!(res, TryInsertResult::Inserted(_)))
    }

    /// Records the final outcome of a claimed item.
    ///
    /// # Errors
    /// On database errors.
    pub async fn finish(
        db: &DatabaseConnection,
        topic_id: i64,
        item_hash: &str,
        outcome: Outcome,
    ) -> ModelResult<()> {
        Entity::update_many()
            .col_expr(
                Column::Outcome,
                sea_orm::sea_query::Expr::value(outcome.as_str()),
            )
            .col_expr(
                Column::UpdatedAt,
                sea_orm::sea_query::Expr::value(DateTimeWithTimeZone::from(chrono::Utc::now())),
            )
            .filter(Column::TopicId.eq(topic_id))
            .filter(Column::ItemHash.eq(item_hash))
            .exec(db)
            .await?;
        Ok(())
    }

    /// Gives up a claim after a transient failure, so a later run retries it.
    ///
    /// # Errors
    /// On database errors.
    pub async fn release(
        db: &DatabaseConnection,
        topic_id: i64,
        item_hash: &str,
    ) -> ModelResult<()> {
        Entity::delete_many()
            .filter(Column::TopicId.eq(topic_id))
            .filter(Column::ItemHash.eq(item_hash))
            .filter(Column::Outcome.eq(Outcome::Classifying.as_str()))
            .exec(db)
            .await?;
        Ok(())
    }

    /// Releases claims left behind by a run that crashed mid-item. Claims
    /// younger than `older_than` may belong to a run still in progress.
    ///
    /// # Errors
    /// On database errors.
    pub async fn release_stale_claims(
        db: &DatabaseConnection,
        older_than: chrono::Duration,
    ) -> ModelResult<u64> {
        let cutoff: DateTimeWithTimeZone = (chrono::Utc::now() - older_than).into();
        let res = Entity::delete_many()
            .filter(Column::Outcome.eq(Outcome::Classifying.as_str()))
            .filter(Column::UpdatedAt.lt(cutoff))
            .exec(db)
            .await?;
        Ok(res.rows_affected)
    }
}
