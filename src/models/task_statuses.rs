//! How each background task last went, for the Status page: the fetch, every
//! feed it reads, the AI service, and each topic's category work.
//!
//! Kept in the database because the scheduler runs the fetch in a process of
//! its own. A status that cannot be saved is only logged, so reporting never
//! breaks the work it reports on. Messages are scrubbed like summaries are.

use chrono::{TimeDelta, Utc};
use loco_rs::prelude::*;
use sea_orm::sea_query::OnConflict;

pub use super::_entities::task_statuses::{ActiveModel, Column, Entity, Model};
use super::privacy::scrub;
pub type TaskStatuses = Entity;

pub const RUNNING: &str = "running";
pub const OK: &str = "ok";
pub const FAILED: &str = "failed";

pub const FETCH: &str = "fetch";
pub const AI: &str = "ai";

/// A running task that has not been heard from for this long was interrupted.
pub const STALE_MINUTES: i64 = 30;
const MAX_MESSAGE_CHARS: usize = 400;

/// What a topic's category work is called in keys.
pub const REBUILD: &str = "rebuild";
pub const REFILE: &str = "refile";
pub const CATEGORIES: &str = "categories";
pub const TOPIC_TASKS: &[&str] = &[REBUILD, REFILE, CATEGORIES];

/// The key of a topic's task, e.g. `rebuild:3`.
#[must_use]
pub fn topic_key(task: &str, topic_id: i64) -> String {
    format!("{task}:{topic_id}")
}

/// How a task went: a message and how many items it handled, or an error.
pub type Outcome = std::result::Result<(String, Option<i64>), String>;

fn tidy(message: &str) -> Option<String> {
    let text: String = scrub(message.trim())
        .chars()
        .take(MAX_MESSAGE_CHARS)
        .collect();
    (!text.is_empty()).then_some(text)
}

fn logged<T>(key: &str, result: std::result::Result<T, DbErr>) -> Option<T> {
    result
        .inspect_err(|err| tracing::warn!(key, error = %err, "could not save a task status"))
        .ok()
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

async fn upsert(db: &DatabaseConnection, key: &str, row: ActiveModel, columns: &[Column]) {
    let row = ActiveModel {
        key: ActiveValue::Set(key.to_string()),
        updated_at: ActiveValue::Set(Utc::now().into()),
        ..row
    };
    let on_conflict = OnConflict::column(Column::Key)
        .update_columns(
            columns
                .iter()
                .copied()
                .chain([Column::State, Column::UpdatedAt]),
        )
        .to_owned();
    logged(
        key,
        Entity::insert(row)
            .on_conflict(on_conflict)
            .exec_without_returning(db)
            .await,
    );
}

impl Model {
    /// Whether the task says it is running but has gone quiet.
    #[must_use]
    pub fn is_stale(&self) -> bool {
        self.state == RUNNING
            && Utc::now().signed_duration_since(self.updated_at) > TimeDelta::minutes(STALE_MINUTES)
    }

    /// Every status.
    ///
    /// # Errors
    /// On database errors.
    pub async fn all(db: &DatabaseConnection) -> ModelResult<Vec<Self>> {
        Ok(Entity::find().all(db).await?)
    }

    /// Marks the task as running. Pass the returned time to [`Self::finish`].
    pub async fn start(db: &DatabaseConnection, key: &str) -> DateTimeWithTimeZone {
        let now: DateTimeWithTimeZone = Utc::now().into();
        let row = ActiveModel {
            state: ActiveValue::Set(RUNNING.to_string()),
            message: ActiveValue::Set(None),
            started_at: ActiveValue::Set(Some(now)),
            ..Default::default()
        };
        upsert(db, key, row, &[Column::Message, Column::StartedAt]).await;
        now
    }

    /// Says what a running task is doing. Only the run started at `started`
    /// may, so overlapping runs do not mix.
    pub async fn progress(
        db: &DatabaseConnection,
        key: &str,
        started: DateTimeWithTimeZone,
        message: &str,
    ) {
        let row = ActiveModel {
            message: ActiveValue::Set(tidy(message)),
            updated_at: ActiveValue::Set(Utc::now().into()),
            ..Default::default()
        };
        logged(
            key,
            Entity::update_many()
                .set(row)
                .filter(Column::Key.eq(key))
                .filter(Column::StartedAt.eq(started))
                .exec(db)
                .await,
        );
    }

    /// Records how the run started at `started` went, unless a later run of
    /// the same task has started since.
    pub async fn finish(
        db: &DatabaseConnection,
        key: &str,
        started: DateTimeWithTimeZone,
        outcome: &Outcome,
    ) {
        let row = ActiveModel {
            updated_at: ActiveValue::Set(Utc::now().into()),
            ..finished(outcome)
        };
        logged(
            key,
            Entity::update_many()
                .set(row)
                .filter(Column::Key.eq(key))
                .filter(Column::StartedAt.eq(started))
                .exec(db)
                .await,
        );
    }

    /// Records how something without a start went.
    pub async fn note(db: &DatabaseConnection, key: &str, outcome: &Outcome) {
        let columns = [Column::Message, Column::Items, Column::FinishedAt];
        upsert(db, key, finished(outcome), &columns).await;
    }

    /// Clears a topic task's result from the Status page.
    ///
    /// # Errors
    /// `ModelError::Message` for anything else, or on database errors.
    pub async fn dismiss(db: &DatabaseConnection, key: &str) -> ModelResult<()> {
        let task = key.split(':').next().unwrap_or_default();
        if !TOPIC_TASKS.contains(&task) {
            return Err(ModelError::Message(
                "this status cannot be cleared".to_string(),
            ));
        }
        Entity::delete_many()
            .filter(Column::Key.eq(key))
            .filter(Column::State.ne(RUNNING))
            .exec(db)
            .await?;
        Ok(())
    }
}

fn finished(outcome: &Outcome) -> ActiveModel {
    let (state, message, items) = match outcome {
        Ok((message, items)) => (OK, message, *items),
        Err(message) => (FAILED, message, None),
    };
    ActiveModel {
        state: ActiveValue::Set(state.to_string()),
        message: ActiveValue::Set(tidy(message)),
        items: ActiveValue::Set(items),
        finished_at: ActiveValue::Set(Some(Utc::now().into())),
        ..Default::default()
    }
}
