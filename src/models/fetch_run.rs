//! One pass of the content finder, for every enabled topic: read each
//! enabled source once, check every new item against each topic that reads
//! that source, summarise the topic's keyword matches, and save an anonymous
//! summary of each relevant one. Then propose categories for topics whose
//! "other" summaries have piled up, and move those that fit into the new ones.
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
    ai::Ai,
    classifier::{CategoryChoice, Classifier, ClassifyError},
    keywords::KeywordFilter,
    privacy::hash_item_id,
    prompts, refile,
    seen_items::{self, Outcome},
    settings::Settings,
    sources::{self, Feed, SourceClient, SourceItem},
    summaries,
    task_statuses::{self, AI, FETCH},
    topic_categories, topics,
};

/// Stop classifying after this many failures in a row: the API is down or
/// the key is wrong, and the unclassified items will be picked up next run.
const MAX_CONSECUTIVE_FAILURES: u32 = 3;
/// A claim older than this belongs to a run that died mid-item.
const STALE_CLAIM_MINUTES: i64 = 30;

#[derive(Debug, Default, Clone, Copy)]
pub struct FetchReport {
    pub topics: u64,
    pub scanned: u64,
    pub new_items: u64,
    pub keyword_matches: u64,
    pub classified: u64,
    pub summaries_saved: u64,
    pub not_relevant: u64,
    pub failures: u64,
    /// Keyword matches left for the next run by the per-source limit.
    pub deferred: u64,
    pub categories_added: u64,
    /// The run stopped because the AI service kept failing.
    pub stopped_early: bool,
}

/// One topic's state for this run.
struct TopicRun {
    topic: topics::Model,
    filter: KeywordFilter,
    classifier: Classifier,
    /// Items each source has sent to the classifier for this topic.
    sent: HashMap<&'static str, u64>,
}

struct Run<'a> {
    db: &'a DatabaseConnection,
    settings: Settings,
    topics: Vec<TopicRun>,
    report: FetchReport,
    consecutive_failures: u32,
    /// Whether the last AI call worked; `None` before the first.
    ai_works: Option<bool>,
}

/// Runs one fetch pass and records how it went for the Status page.
///
/// # Errors
/// When no source or topic is enabled, the AI service is not configured, or the
/// database fails.
pub async fn run(ctx: &AppContext) -> Result<FetchReport> {
    let started = task_statuses::Model::start(&ctx.db, FETCH).await;
    let result = pass(ctx, started).await;
    let outcome = match &result {
        Ok(r) if r.stopped_early => {
            Err("Stopped early: the AI service failed several times in a row".to_string())
        }
        Ok(r) => Ok((
            format!(
                "Read {} items, {} new; {} matched a keyword; saved {} summaries",
                r.scanned, r.new_items, r.keyword_matches, r.summaries_saved
            ),
            i64::try_from(r.scanned).ok(),
        )),
        Err(err) => Err(err.to_string()),
    };
    task_statuses::Model::finish(&ctx.db, FETCH, started, &outcome).await;
    result
}

async fn pass(ctx: &AppContext, started: DateTimeWithTimeZone) -> Result<FetchReport> {
    let settings = Settings::from_context(ctx)?;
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
    let ai = Ai::new(&settings)?;
    if settings.privacy.id_hash_key.is_empty() {
        tracing::warn!("ID_HASH_KEY is not set; item hashes are unkeyed");
    }

    let mut topic_runs = Vec::new();
    for topic in topics::Model::enabled(&ctx.db).await? {
        let filter = match KeywordFilter::new(&topic.keywords()) {
            Ok(f) if !f.is_empty() => f,
            Ok(_) => {
                tracing::warn!(topic_id = topic.id, "topic has no keywords; skipped");
                continue;
            }
            Err(e) => {
                tracing::warn!(topic_id = topic.id, error = %e, "topic has an invalid keyword; skipped");
                continue;
            }
        };
        let prompts = prompts::Model::current(&ctx.db, topic.id, &topic.name).await?;
        let categories: Vec<CategoryChoice> =
            topic_categories::Model::active_for(&ctx.db, topic.id)
                .await?
                .iter()
                .map(CategoryChoice::from)
                .collect();
        topic_runs.push(TopicRun {
            classifier: Classifier::new(ai.clone(), prompts, categories),
            filter,
            topic,
            sent: HashMap::new(),
        });
    }
    if topic_runs.is_empty() {
        return Err(Error::Message(
            "no topic is enabled: turn one on in its Settings tab".to_string(),
        ));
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
        report: FetchReport {
            topics: topic_runs.len() as u64,
            ..FetchReport::default()
        },
        topics: topic_runs,
        consecutive_failures: 0,
        ai_works: None,
    };
    let names: Vec<&str> = clients.iter().map(SourceClient::name).collect();
    tracing::info!(
        sources = ?names,
        topics = run.topics.len(),
        ai = ai.provider().name(),
        model = ai.model(),
        "content fetch started"
    );

    let topic_models: Vec<topics::Model> = run.topics.iter().map(|t| t.topic.clone()).collect();
    'outer: for client in &mut clients {
        for (feed, readers) in sources::feeds_for(client.name(), &topic_models) {
            let doing = format!("Reading {}", feed.label());
            task_statuses::Model::progress(&ctx.db, FETCH, started, &doing).await;
            let key = feed.status_key(&run.settings.privacy.id_hash_key);
            let read_started = task_statuses::Model::start(&ctx.db, &key).await;
            let outcome = match run.scan(client, &feed, &readers).await {
                Ok(items) => Ok((String::new(), i64::try_from(items).ok())),
                Err(err) => {
                    tracing::error!(feed = %feed.label(), error = %err, "scan failed");
                    run.report.failures += 1;
                    Err(err.to_string())
                }
            };
            task_statuses::Model::finish(&ctx.db, &key, read_started, &outcome).await;
            if run.consecutive_failures >= MAX_CONSECUTIVE_FAILURES {
                tracing::error!("too many classifier failures in a row; stopping this run");
                run.report.stopped_early = true;
                break 'outer;
            }
        }
    }

    for t in &run.topics {
        let doing = format!("Checking categories for {}", t.topic.name);
        task_statuses::Model::progress(&ctx.db, FETCH, started, &doing).await;
        let added = topic_categories::Model::discover(&ctx.db, &ai, &t.topic).await?;
        run.report.categories_added += added.len() as u64;
        if !added.is_empty() {
            if let Err(err) = refile::refile(&ctx.db, &ai, &t.topic).await {
                tracing::error!(topic_id = t.topic.id, error = %err, "re-checking other summaries failed");
            }
        }
    }

    let r = run.report;
    tracing::info!(
        topics = r.topics,
        scanned = r.scanned,
        new_items = r.new_items,
        keyword_matches = r.keyword_matches,
        classified = r.classified,
        summaries_saved = r.summaries_saved,
        not_relevant = r.not_relevant,
        failures = r.failures,
        deferred = r.deferred,
        categories_added = r.categories_added,
        "content fetch finished"
    );
    Ok(r)
}

impl Run<'_> {
    fn hash(&self, item: &SourceItem) -> String {
        hash_item_id(&self.settings.privacy.id_hash_key, &item.id)
    }

    /// Walks a feed newest-first for the topics in `readers`, until every one
    /// of them reaches items it saw on an earlier run, or the source's page
    /// limit. Returns how many items were read.
    async fn scan(
        &mut self,
        client: &mut SourceClient,
        feed: &Feed,
        readers: &[usize],
    ) -> Result<u64> {
        let mut cursor: Option<String> = None;
        let mut read = 0;
        for _ in 0..client.max_pages().max(1) {
            let page = client.page(feed, cursor.as_deref()).await?;
            read += page.items.len() as u64;
            self.report.scanned += page.items.len() as u64;
            let items: Vec<(String, SourceItem)> = page
                .items
                .into_iter()
                .map(|item| (self.hash(&item), item))
                .collect();
            let hashes: Vec<String> = items.iter().map(|(h, _)| h.clone()).collect();

            let mut all_reached_seen = true;
            let mut limited = false;
            for &t in readers {
                let topic_id = self.topics[t].topic.id;
                let seen = seen_items::Model::existing(self.db, topic_id, &hashes).await?;
                all_reached_seen &= !seen.is_empty();
                let mut skipped = Vec::new();
                for (hash, item) in items.iter().filter(|(h, _)| !seen.contains(h)) {
                    self.report.new_items += 1;
                    if item.noise || !self.topics[t].filter.matches(&item.searchable_text()) {
                        skipped.push(hash.clone());
                        continue;
                    }
                    let sent = self.topics[t].sent.entry(item.source).or_default();
                    if *sent >= self.settings.max_classified_per_source {
                        // Left unmarked, so a later run picks it up.
                        self.report.deferred += 1;
                        limited = true;
                        continue;
                    }
                    *sent += 1;
                    self.report.keyword_matches += 1;
                    self.process(t, hash, item).await?;
                    if self.consecutive_failures >= MAX_CONSECUTIVE_FAILURES {
                        break;
                    }
                }
                seen_items::Model::mark_all(self.db, topic_id, &skipped, Outcome::Filtered).await?;
                if self.consecutive_failures >= MAX_CONSECUTIVE_FAILURES {
                    return Ok(read);
                }
            }

            if all_reached_seen || limited || page.next.is_none() {
                break;
            }
            cursor = page.next;
        }
        Ok(read)
    }

    /// Records whether the AI service works, when that changes.
    async fn note_ai(&mut self, outcome: task_statuses::Outcome) {
        let works = outcome.is_ok();
        if !works || self.ai_works != Some(works) {
            task_statuses::Model::note(self.db, AI, &outcome).await;
        }
        self.ai_works = Some(works);
    }

    /// Classifies one keyword match for topic `t` and stores its summary if
    /// relevant.
    async fn process(&mut self, t: usize, hash: &str, item: &SourceItem) -> Result<()> {
        let topic_id = self.topics[t].topic.id;
        if !seen_items::Model::claim(self.db, topic_id, hash).await? {
            return Ok(());
        }
        let log_ref = &hash[..12.min(hash.len())];
        match self.topics[t].classifier.classify(item).await {
            Ok(c) => {
                self.consecutive_failures = 0;
                self.note_ai(Ok((String::new(), None))).await;
                self.report.classified += 1;
                if !c.is_worth_saving(self.settings.min_relevance) {
                    self.report.not_relevant += 1;
                    seen_items::Model::finish(self.db, topic_id, hash, Outcome::NotRelevant)
                        .await?;
                    return Ok(());
                }
                // Categories may have been dropped since this run started.
                let in_use: Vec<String> = topic_categories::Model::active_for(self.db, topic_id)
                    .await?
                    .into_iter()
                    .map(|c| c.key)
                    .collect();
                let c = c.normalized(&in_use);
                let summary = summaries::Model::create_from(self.db, topic_id, item, &c).await?;
                seen_items::Model::finish(self.db, topic_id, hash, Outcome::Summary).await?;
                self.report.summaries_saved += 1;
                tracing::info!(
                    topic_id,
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
                self.note_ai(Ok((String::new(), None))).await;
                tracing::warn!(
                    topic_id,
                    item = log_ref,
                    ?category,
                    "classifier declined item"
                );
                seen_items::Model::finish(self.db, topic_id, hash, Outcome::Refused).await?;
            }
            Err(ClassifyError::Failed(msg)) => {
                self.consecutive_failures += 1;
                self.report.failures += 1;
                self.note_ai(Err(msg.clone())).await;
                tracing::warn!(topic_id, item = log_ref, error = %msg, "classification failed; will retry next run");
                seen_items::Model::release(self.db, topic_id, hash).await?;
            }
        }
        Ok(())
    }
}
