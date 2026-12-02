//! What the Status page shows: every task the app should be doing, next to
//! how it last went. What is expected comes from the topics' settings, so a
//! feed that was never read shows up too.

use std::collections::HashMap;

use chrono::{TimeDelta, Utc};
use loco_rs::prelude::*;
use serde::Serialize;

use super::{
    keywords::KeywordFilter,
    settings::Settings,
    sources::{self, feeds, inspections, reddit},
    task_statuses::{self, topic_key, AI, FETCH, OK, RUNNING, TOPIC_TASKS},
    topics,
};

/// Missed fetches before the schedule counts as stopped.
const MISSED_FETCHES: i64 = 3;

const WAITING: &str = "waiting";
const OFF: &str = "off";
const INTERRUPTED: &str = "interrupted";
const OVERDUE: &str = "overdue";
const MISSED: &str = "missed";

/// One task and how it last went. `state` is `waiting` (not run yet),
/// `running`, `ok`, `failed`, `interrupted` (stopped without finishing),
/// `overdue` (the schedule has stopped), or `missed` (left out of the last
/// fetch).
#[derive(Debug, Clone, Serialize)]
pub struct TaskView {
    pub key: String,
    pub name: String,
    /// The topics it works for.
    pub topics: Vec<String>,
    pub state: String,
    pub message: Option<String>,
    pub items: Option<i64>,
    pub started_at: Option<DateTimeWithTimeZone>,
    pub finished_at: Option<DateTimeWithTimeZone>,
}

/// A source and everything it should be reading.
#[derive(Debug, Clone, Serialize)]
pub struct SourceView {
    pub source: &'static str,
    pub name: &'static str,
    /// Why it is off, if it is.
    pub off: Option<&'static str>,
    pub reads: Vec<TaskView>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StatusView {
    /// Failures, stops and warnings; 0 when all is well.
    pub problems: usize,
    pub tasks: Vec<TaskView>,
    pub sources: Vec<SourceView>,
    /// Settings that keep a topic from being read.
    pub warnings: Vec<String>,
}

fn is_problem(state: &str) -> bool {
    [task_statuses::FAILED, INTERRUPTED, OVERDUE, MISSED].contains(&state)
}

fn view(
    key: &str,
    name: String,
    topics: Vec<String>,
    row: Option<&task_statuses::Model>,
) -> TaskView {
    TaskView {
        key: key.to_string(),
        name,
        topics,
        state: match row {
            None => WAITING.to_string(),
            Some(r) if r.is_stale() => INTERRUPTED.to_string(),
            Some(r) => r.state.clone(),
        },
        message: row.and_then(|r| r.message.clone()),
        items: row.and_then(|r| r.items),
        started_at: row.and_then(|r| r.started_at),
        finished_at: row.and_then(|r| r.finished_at),
    }
}

/// The current status of everything.
///
/// # Errors
/// On bad settings or database errors.
pub async fn load(ctx: &AppContext) -> Result<StatusView> {
    let settings = Settings::from_context(ctx)?;
    let rows: HashMap<String, task_statuses::Model> = task_statuses::Model::all(&ctx.db)
        .await?
        .into_iter()
        .map(|r| (r.key.clone(), r))
        .collect();
    let all = topics::Model::all(&ctx.db).await?;

    let mut warnings = Vec::new();
    let mut readable: Vec<topics::Model> = Vec::new();
    for topic in all.iter().filter(|t| t.enabled) {
        if KeywordFilter::new(&topic.keywords()).is_ok_and(|f| !f.is_empty()) {
            readable.push(topic.clone());
        } else {
            warnings.push(format!("{}: its keywords cannot be used", topic.name));
        }
        warnings.extend(empty_lists(&settings, topic));
    }

    let mut fetch = view(FETCH, "Fetch".to_string(), vec![], rows.get(FETCH));
    let limit = TimeDelta::minutes(settings.fetch_interval_minutes.max(1) * MISSED_FETCHES);
    let quiet = fetch
        .started_at
        .is_some_and(|t| Utc::now().signed_duration_since(t) > limit);
    if quiet && fetch.state != RUNNING && !readable.is_empty() {
        fetch.state = OVERDUE.to_string();
    }

    let sources = source_views(&settings, &readable, &rows, &fetch);
    let mut tasks = vec![fetch];
    tasks.push(view(AI, "AI service".to_string(), vec![], rows.get(AI)));
    for topic in &all {
        for task in TOPIC_TASKS {
            let key = topic_key(task, topic.id);
            if let Some(row) = rows.get(&key) {
                let name = match *task {
                    task_statuses::REBUILD => "Rebuild categories",
                    task_statuses::REFILE => "Re-check Other",
                    _ => "New categories",
                };
                tasks.push(view(
                    &key,
                    name.to_string(),
                    vec![topic.name.clone()],
                    Some(row),
                ));
            }
        }
    }

    let failing = tasks.iter().chain(sources.iter().flat_map(|s| &s.reads));
    Ok(StatusView {
        problems: warnings.len() + failing.filter(|t| is_problem(&t.state)).count(),
        tasks,
        sources,
        warnings,
    })
}

/// Sources a topic ticked without saying what to read.
fn empty_lists(settings: &Settings, topic: &topics::Model) -> Vec<String> {
    [
        (reddit::SOURCE, topic.subreddits(), "subreddits"),
        (feeds::SOURCE, topic.feeds(), "feed addresses"),
        (inspections::SOURCE, topic.inspections(), "businesses"),
    ]
    .into_iter()
    .filter(|(source, list, _)| {
        topic.reads(source) && sources::is_enabled(settings, source) && list.is_empty()
    })
    .map(|(source, _, what)| {
        format!(
            "{}: {} is ticked but no {what} are listed",
            topic.name,
            sources::source_label(source)
        )
    })
    .collect()
}

fn source_views(
    settings: &Settings,
    topics: &[topics::Model],
    rows: &HashMap<String, task_statuses::Model>,
    fetch: &TaskView,
) -> Vec<SourceView> {
    let mut out = Vec::new();
    for source in topics::SOURCES {
        let off = (!sources::is_enabled(settings, source)).then(|| sources::off_reason(source));
        let reads: Vec<TaskView> = sources::feeds_for(source, topics)
            .into_iter()
            .map(|(feed, readers)| {
                let key = feed.status_key(&settings.privacy.id_hash_key);
                let names = readers.iter().map(|&i| topics[i].name.clone()).collect();
                let mut read = view(&key, feed.label(), names, rows.get(&key));
                let changed = readers.iter().map(|&i| topics[i].updated_at).max();
                if off.is_some() {
                    read.state = OFF.to_string();
                } else if was_missed(&read, fetch, changed) {
                    read.state = MISSED.to_string();
                }
                read
            })
            .collect();
        if !reads.is_empty() {
            out.push(SourceView {
                source,
                name: sources::source_label(source),
                off,
                reads,
            });
        }
    }
    out
}

/// Whether the last finished fetch left this out, although the topics that
/// want it had not changed since the fetch started.
fn was_missed(read: &TaskView, fetch: &TaskView, changed: Option<DateTimeWithTimeZone>) -> bool {
    let Some(fetched) = fetch.started_at.filter(|_| fetch.state == OK) else {
        return false;
    };
    read.state != RUNNING
        && changed.is_some_and(|t| t < fetched)
        && read.started_at.is_none_or(|t| t < fetched)
}
