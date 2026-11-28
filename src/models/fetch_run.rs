//! One pass of the content finder: for every enabled source, list new posts
//! and comments, pre-filter by keyword, classify the survivors, and save an
//! anonymous summary of each relevant one.
//!
//! Run by the `fetch_summaries` task (on the scheduler, or by hand) and by the
//! `FetchSummaries` worker (the "Fetch now" button).
//!
//! Privacy: post text is held in memory only while it is filtered and
//! classified. Item ids are hashed before they touch the database or logs,
//! and usernames are never stored, logged or looked up.

use std::collections::HashMap;

use loco_rs::prelude::*;

use super::{
    classifier::{Category, Classifier, ClassifyError},
    keywords::KeywordFilter,
    privacy::hash_item_id,
    prompts,
    seen_items::{self, Outcome},
    settings::Settings,
    sources::{self, Feed, SourceClient, SourceItem},
    summaries,
};

/// Stop classifying after this many failures in a row: the API is down or
/// the key is wrong, and the unclassified items will be picked up next run.
const MAX_CONSECUTIVE_FAILURES: u32 = 3;
/// A claim older than this belongs to a run that died mid-item.
const STALE_CLAIM_MINUTES: i64 = 30;

#[derive(Debug, Default, Clone, Copy)]
pub struct FetchReport {
    pub scanned: u64,
    pub new_items: u64,
    pub keyword_matches: u64,
    pub classified: u64,
    pub summaries_saved: u64,
    pub not_relevant: u64,
    pub failures: u64,
    /// Keyword matches left for the next run by the per-source limit.
    pub deferred: u64,
}

struct Run<'a> {
    db: &'a DatabaseConnection,
    settings: Settings,
    filter: KeywordFilter,
    classifier: Classifier,
    report: FetchReport,
    consecutive_failures: u32,
    /// Items each source has sent to the classifier this run.
    sent: HashMap<&'static str, u64>,
}

/// Runs one fetch pass.
///
/// # Errors
/// When no source is enabled, required settings are missing, the keyword
/// list is invalid, or the database fails.
pub async fn run(ctx: &AppContext) -> Result<FetchReport> {
    let settings = Settings::from_context(ctx)?;
    let filter = KeywordFilter::new(&settings.keywords)
        .map_err(|e| Error::Message(format!("invalid keyword pattern: {e}")))?;
    if filter.is_empty() {
        return Err(Error::Message("settings.keywords is empty".to_string()));
    }
    let (mut clients, skipped) = sources::enabled(&settings)?;
    if clients.is_empty() {
        return Err(Error::Message(format!(
            "no source is enabled: {}",
            skipped.join("; ")
        )));
    }
    for reason in &skipped {
        tracing::info!(reason = %reason, "source skipped");
    }
    let classifier = Classifier::new(&settings.anthropic, prompts::Model::current(&ctx.db).await?)?;
    if settings.privacy.id_hash_key.is_empty() {
        tracing::warn!("ID_HASH_KEY is not set; item hashes are unkeyed");
    }

    let released = seen_items::Model::release_stale_claims(
        &ctx.db,
        chrono::Duration::minutes(STALE_CLAIM_MINUTES),
    )
    .await?;
    if released > 0 {
        tracing::warn!(released, "released claims left by an interrupted run");
    }

    let mut run = Run {
        db: &ctx.db,
        settings,
        filter,
        classifier,
        report: FetchReport::default(),
        consecutive_failures: 0,
        sent: HashMap::new(),
    };
    let names: Vec<&str> = clients.iter().map(SourceClient::name).collect();
    tracing::info!(sources = ?names, "content fetch started");
    'outer: for client in &mut clients {
        for feed in client.feeds() {
            if let Err(err) = run.scan(client, &feed).await {
                tracing::error!(feed = %feed.label(), error = %err, "scan failed");
                run.report.failures += 1;
            }
            if run.consecutive_failures >= MAX_CONSECUTIVE_FAILURES {
                tracing::error!("too many classifier failures in a row; stopping this run");
                break 'outer;
            }
        }
    }
    let r = run.report;
    tracing::info!(
        scanned = r.scanned,
        new_items = r.new_items,
        keyword_matches = r.keyword_matches,
        classified = r.classified,
        summaries_saved = r.summaries_saved,
        not_relevant = r.not_relevant,
        failures = r.failures,
        deferred = r.deferred,
        "content fetch finished"
    );
    Ok(r)
}

impl Run<'_> {
    fn hash(&self, item: &SourceItem) -> String {
        hash_item_id(&self.settings.privacy.id_hash_key, &item.id)
    }

    /// Walks a feed newest-first until it reaches items seen on an earlier
    /// run, or the source's page limit.
    async fn scan(&mut self, client: &mut SourceClient, feed: &Feed) -> Result<()> {
        let mut cursor: Option<String> = None;
        for _ in 0..client.max_pages().max(1) {
            let page = client.page(feed, cursor.as_deref()).await?;
            self.report.scanned += page.items.len() as u64;
            let items: Vec<(String, SourceItem)> = page
                .items
                .into_iter()
                .map(|item| (self.hash(&item), item))
                .collect();
            let hashes: Vec<String> = items.iter().map(|(h, _)| h.clone()).collect();
            let seen = seen_items::Model::existing(self.db, &hashes).await?;
            let reached_seen = !seen.is_empty();

            let mut skipped = Vec::new();
            let mut limited = false;
            for (hash, item) in items.into_iter().filter(|(h, _)| !seen.contains(h)) {
                self.report.new_items += 1;
                if item.noise || !self.filter.matches(&item.searchable_text()) {
                    skipped.push(hash);
                    continue;
                }
                let sent = self.sent.entry(item.source).or_default();
                if *sent >= self.settings.max_classified_per_source {
                    // Left unmarked, so a later run picks it up.
                    self.report.deferred += 1;
                    limited = true;
                    continue;
                }
                *sent += 1;
                self.report.keyword_matches += 1;
                self.process(&hash, &item).await?;
                if self.consecutive_failures >= MAX_CONSECUTIVE_FAILURES {
                    break;
                }
            }
            seen_items::Model::mark_all(self.db, &skipped, Outcome::Filtered).await?;

            if reached_seen
                || limited
                || page.next.is_none()
                || self.consecutive_failures >= MAX_CONSECUTIVE_FAILURES
            {
                break;
            }
            cursor = page.next;
        }
        Ok(())
    }

    /// Classifies one keyword match and stores its summary if relevant.
    async fn process(&mut self, hash: &str, item: &SourceItem) -> Result<()> {
        if !seen_items::Model::claim(self.db, hash).await? {
            return Ok(());
        }
        let log_ref = &hash[..12.min(hash.len())];
        match self.classifier.classify(item).await {
            Ok(c) => {
                self.consecutive_failures = 0;
                self.report.classified += 1;
                if c.category == Category::NotRelevant {
                    self.report.not_relevant += 1;
                    seen_items::Model::finish(self.db, hash, Outcome::NotRelevant).await?;
                    return Ok(());
                }
                let summary = summaries::Model::create_from(self.db, item, &c).await?;
                seen_items::Model::finish(self.db, hash, Outcome::Summary).await?;
                self.report.summaries_saved += 1;
                tracing::info!(
                    summary_id = summary.id,
                    source = %summary.source,
                    community = %summary.community,
                    relevance = summary.relevance,
                    category = %summary.category,
                    "saved summary"
                );
            }
            Err(ClassifyError::Refused(category)) => {
                self.consecutive_failures = 0;
                tracing::warn!(item = log_ref, ?category, "classifier declined item");
                seen_items::Model::finish(self.db, hash, Outcome::Refused).await?;
            }
            Err(ClassifyError::Failed(msg)) => {
                self.consecutive_failures += 1;
                self.report.failures += 1;
                tracing::warn!(item = log_ref, error = %msg, "classification failed; will retry next run");
                seen_items::Model::release(self.db, hash).await?;
            }
        }
        Ok(())
    }
}
