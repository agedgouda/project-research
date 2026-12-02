//! Rebuilds a topic's categories from its saved summaries (the "Rebuild
//! categories" button): proposes a fresh set, re-sorts the summaries and
//! replaces the automatic categories. Categories a person added or edited, and
//! summaries a person placed, are kept. Only the saved, anonymous summaries are used;
//! the original content is not kept.
//!
//! Every AI answer is collected before anything is written, and the write is
//! one transaction, so a failure changes nothing.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use loco_rs::prelude::*;
use serde::Serialize;

use super::{
    ai::Ai,
    classifier::{self, CategoryChoice},
    prompts,
    settings::Settings,
    summaries,
    task_statuses::{self, topic_key, REBUILD},
    topic_categories::{
        self, CategoryParams, FIRST_SET, LATER_SET, MAX_THEMES, ORIGIN_PERSON, OTHER,
    },
    topics,
};

/// Summaries needed for a rebuild.
pub const MIN_SUMMARIES: usize = 5;
/// Summaries sorted per AI call.
pub(super) const BATCH: usize = 20;

/// How the latest rebuild of a topic is going.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Status {
    Running,
    /// New categories made, the person's own kept, and summaries re-sorted.
    Done {
        categories: usize,
        kept: usize,
        summaries: usize,
    },
    Failed {
        message: String,
    },
}

/// The status of each topic's latest rebuild since the app started. Lives in
/// the shared store.
#[derive(Debug, Clone, Default)]
pub struct Rebuilds(Arc<Mutex<HashMap<i64, Status>>>);

impl Rebuilds {
    #[must_use]
    pub fn from_context(ctx: &AppContext) -> Self {
        ctx.shared_store.get::<Self>().unwrap_or_default()
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<i64, Status>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[must_use]
    pub fn get(&self, topic_id: i64) -> Option<Status> {
        self.lock().get(&topic_id).cloned()
    }

    pub fn set(&self, topic_id: i64, status: Status) {
        self.lock().insert(topic_id, status);
    }

    /// Marks the topic as running; false when a rebuild already is.
    #[must_use]
    pub fn start(&self, topic_id: i64) -> bool {
        self.lock().insert(topic_id, Status::Running) != Some(Status::Running)
    }
}

/// Rebuilds the topic's categories and records how it went.
pub async fn run(ctx: &AppContext, topic_id: i64) {
    let key = topic_key(REBUILD, topic_id);
    let started = task_statuses::Model::start(&ctx.db, &key).await;
    let status = match rebuild(ctx, topic_id).await {
        Ok(done) => {
            tracing::info!(topic_id, result = ?done, "categories rebuilt");
            done
        }
        Err(err) => {
            tracing::error!(topic_id, error = %err, "category rebuild failed; nothing was changed");
            Status::Failed {
                message: match err {
                    Error::Message(message) => message,
                    _ => "something went wrong; the log has the details".to_string(),
                },
            }
        }
    };
    let outcome = match &status {
        Status::Failed { message } => Err(message.clone()),
        Status::Done {
            categories,
            summaries,
            ..
        } => Ok((
            format!("Made {categories} categories"),
            i64::try_from(*summaries).ok(),
        )),
        Status::Running => Ok((String::new(), None)),
    };
    task_statuses::Model::finish(&ctx.db, &key, started, &outcome).await;
    Rebuilds::from_context(ctx).set(topic_id, status);
}

/// What the AI sees of a summary.
pub(super) fn describe(s: &summaries::Model) -> String {
    format!(
        "Theme: {}. Pain points: {}. Summary: {}",
        s.theme,
        s.pain_points().join("; "),
        s.summary
    )
}

/// The line a summary adds to the category proposal.
fn theme_line(s: &summaries::Model) -> String {
    let pains = s.pain_points().join("; ");
    match (s.theme.is_empty(), pains.is_empty()) {
        (true, true) => s.summary.clone(),
        (true, false) => pains,
        (false, true) => s.theme.clone(),
        (false, false) => format!("{} ({pains})", s.theme),
    }
}

/// Whether a person placed the summary somewhere the rebuild will not drop.
fn stays_put(s: &summaries::Model, own: &[topic_categories::Model]) -> bool {
    s.category_locked
        && s.categories()
            .iter()
            .any(|k| k == OTHER || own.iter().any(|c| c.key == *k))
}

async fn rebuild(ctx: &AppContext, topic_id: i64) -> Result<Status> {
    let topic = topics::Model::find_by_id(&ctx.db, topic_id).await?;
    let ai = Ai::new(&Settings::from_context(ctx)?)?;
    let prompts = prompts::Model::current(&ctx.db, topic.id, &topic.name).await?;
    let rule = prompts.get(prompts::CATEGORY_RULE);
    let sorting_rule = prompts.sorting_rule();
    let saved = summaries::Entity::find()
        .filter(summaries::Column::TopicId.eq(topic.id))
        .order_by_desc(summaries::Column::Id)
        .all(&ctx.db)
        .await?;
    if saved.len() < MIN_SUMMARIES {
        return Err(Error::Message(format!(
            "a rebuild needs at least {MIN_SUMMARIES} summaries"
        )));
    }
    let failed = |e: classifier::ClassifyError| Error::Message(e.to_string());

    let lines: Vec<String> = saved
        .iter()
        .take(usize::try_from(MAX_THEMES).unwrap_or(usize::MAX))
        .map(theme_line)
        .collect();
    let active = topic_categories::Model::active_for(&ctx.db, topic.id).await?;
    let (own, automatic): (Vec<_>, Vec<_>) =
        active.into_iter().partition(|c| c.origin == ORIGIN_PERSON);
    let existing: Vec<CategoryChoice> = own.iter().map(CategoryChoice::from).collect();
    let max = FIRST_SET.saturating_sub(own.len()).max(LATER_SET);
    let proposed = classifier::propose_categories(&ai, &topic.name, &rule, &existing, &lines, max)
        .await
        .map_err(failed)?;
    let mut set: Vec<CategoryParams> = own
        .iter()
        .map(|c| CategoryParams {
            name: c.name.clone(),
            definition: c.definition.clone(),
        })
        .collect();
    for p in proposed {
        let params = CategoryParams {
            name: p.name,
            definition: p.definition,
        };
        let repeated = set
            .iter()
            .any(|s| s.name.eq_ignore_ascii_case(&params.name));
        if !repeated && params.cleaned().is_ok() {
            set.push(params);
        }
    }
    let made = set.len() - own.len();
    if made == 0 && (own.is_empty() || !automatic.is_empty()) {
        return Err(Error::Message(
            "the AI found no new categories that cover several summaries".to_string(),
        ));
    }

    let choices: Vec<(&str, &str)> = set
        .iter()
        .map(|p| (p.name.as_str(), p.definition.as_str()))
        .collect();
    let to_sort: Vec<&summaries::Model> = saved.iter().filter(|s| !stays_put(s, &own)).collect();
    let mut sorted: Vec<(i64, Vec<usize>)> = Vec::with_capacity(to_sort.len());
    for batch in to_sort.chunks(BATCH) {
        let texts: Vec<String> = batch.iter().map(|s| describe(s)).collect();
        let picks = classifier::sort_summaries(&ai, &topic.name, &sorting_rule, &choices, &texts)
            .await
            .map_err(failed)?;
        sorted.extend(batch.iter().map(|s| s.id).zip(picks));
    }

    topic_categories::Model::replace_all(&ctx.db, topic.id, &set, &sorted).await?;
    Ok(Status::Done {
        categories: made,
        kept: own.len(),
        summaries: sorted.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::{Rebuilds, Status};

    #[test]
    fn runs_one_rebuild_per_topic_at_a_time() {
        let r = Rebuilds::default();
        assert!(r.start(1));
        assert!(!r.start(1), "already running");
        assert!(r.start(2), "another topic");
        r.set(
            1,
            Status::Failed {
                message: "no".to_string(),
            },
        );
        assert!(r.start(1), "can be retried");
        assert_eq!(r.get(1), Some(Status::Running));
    }
}
