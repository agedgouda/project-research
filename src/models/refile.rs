//! Moves a topic's "other" summaries into its categories after new ones are
//! added. Only summaries in "other" that nobody placed by hand can move; the
//! AI sorts them by their saved theme and summary.

use loco_rs::prelude::*;

use super::{
    ai::Ai,
    classifier, prompts,
    rebuild::{describe, BATCH},
    settings::Settings,
    summaries,
    task_statuses::{self, topic_key, REFILE},
    topic_categories::{self, MAX_THEMES},
    topics,
};

/// Re-checks the topic's "other" summaries and logs how it went. A failure
/// leaves the summaries not yet moved in "other".
pub async fn run(ctx: &AppContext, topic_id: i64) {
    if let Err(err) = start(ctx, topic_id).await {
        tracing::error!(topic_id, error = %err, "re-checking other summaries failed");
        let outcome = Err(err.to_string());
        task_statuses::Model::note(&ctx.db, &topic_key(REFILE, topic_id), &outcome).await;
    }
}

async fn start(ctx: &AppContext, topic_id: i64) -> Result<()> {
    let topic = topics::Model::find_by_id(&ctx.db, topic_id).await?;
    // Nothing to sort needs no AI service.
    if summaries::Model::unplaced(&ctx.db, topic.id, 1)
        .await?
        .is_empty()
    {
        return Ok(());
    }
    let ai = Ai::new(&Settings::from_context(ctx)?)?;
    refile(&ctx.db, &ai, &topic).await?;
    Ok(())
}

/// Sorts the topic's newest "other" summaries into its categories, and
/// records how it went. Returns how many moved.
///
/// # Errors
/// On AI or database errors; batches already sorted stay moved.
pub async fn refile(db: &DatabaseConnection, ai: &Ai, topic: &topics::Model) -> Result<u64> {
    let key = topic_key(REFILE, topic.id);
    let started = task_statuses::Model::start(db, &key).await;
    let result = sort(db, ai, topic).await;
    let outcome = match &result {
        Ok(moved) => Ok((format!("Moved {moved} summaries out of Other"), None)),
        Err(err) => Err(err.to_string()),
    };
    task_statuses::Model::finish(db, &key, started, &outcome).await;
    result
}

async fn sort(db: &DatabaseConnection, ai: &Ai, topic: &topics::Model) -> Result<u64> {
    let categories = topic_categories::Model::active_for(db, topic.id).await?;
    if categories.is_empty() {
        return Ok(0);
    }
    let others = summaries::Model::unplaced(db, topic.id, MAX_THEMES).await?;
    let rule = prompts::Model::current(db, topic.id, &topic.name)
        .await?
        .sorting_rule();
    let choices: Vec<(&str, &str)> = categories
        .iter()
        .map(|c| (c.name.as_str(), c.definition.as_str()))
        .collect();
    let mut moved = 0;
    for batch in others.chunks(BATCH) {
        let texts: Vec<String> = batch.iter().map(describe).collect();
        let picks = classifier::sort_summaries(ai, &topic.name, &rule, &choices, &texts)
            .await
            .map_err(|e| Error::Message(e.to_string()))?;
        // Categories may have been dropped while the AI was working.
        let in_use: Vec<String> = topic_categories::Model::active_for(db, topic.id)
            .await?
            .into_iter()
            .map(|c| c.key)
            .collect();
        for (summary, pick) in batch.iter().zip(picks) {
            let keys: Vec<String> = pick
                .into_iter()
                .filter_map(|i| categories.get(i).map(|c| c.key.clone()))
                .filter(|key| in_use.contains(key))
                .collect();
            if summaries::Model::move_from_other(db, summary.id, &keys).await? {
                moved += 1;
            }
        }
    }
    tracing::info!(
        topic_id = topic.id,
        checked = others.len(),
        moved,
        "re-checked other summaries"
    );
    Ok(moved)
}
