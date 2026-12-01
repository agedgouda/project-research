use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use loco_rs::prelude::*;
use sea_orm::sea_query::{Expr, ExprTrait, Func};
use serde::{Deserialize, Serialize};

pub use super::_entities::summaries::{self, ActiveModel, Column, Entity, Model};
use super::{
    classifier::Classification,
    privacy::coarse_time,
    sources::SourceItem,
    topic_categories::{self, OTHER},
};
pub type Summaries = Entity;

/// Most summaries deleted in one request.
const MAX_BULK: usize = 500;

/// Filters shared by the web list and the public API. Every field is
/// optional; absent means "don't filter on this".
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SummaryFilter {
    /// Only this topic.
    #[serde(default, deserialize_with = "empty_as_none")]
    pub topic_id: Option<i64>,
    /// Relevance at least this (1-10).
    #[serde(default, deserialize_with = "empty_as_none")]
    pub min_relevance: Option<i64>,
    /// A category key of the topic, main or not, or `other`.
    #[serde(default, deserialize_with = "empty_as_none")]
    pub category: Option<String>,
    /// The site, e.g. `reddit`.
    #[serde(default, deserialize_with = "empty_as_none")]
    pub source: Option<String>,
    /// The community within the source, e.g. the subreddit for Reddit.
    #[serde(default, deserialize_with = "empty_as_none")]
    pub community: Option<String>,
    /// The tool named in the summary, whole name in any case.
    #[serde(default, deserialize_with = "empty_as_none")]
    pub tool: Option<String>,
    /// ISO date (`2026-11-01`) or RFC 3339 timestamp; inclusive.
    #[serde(default, deserialize_with = "empty_as_none")]
    pub since: Option<String>,
    /// ISO date or RFC 3339 timestamp; a bare date includes that whole day.
    #[serde(default, deserialize_with = "empty_as_none")]
    pub until: Option<String>,
    /// Free-text search over the summary and current tool.
    #[serde(default, deserialize_with = "empty_as_none")]
    pub q: Option<String>,
}

/// Lets `?min_relevance=&q=` (empty form fields) mean "not set".
pub fn empty_as_none<'de, D, T>(de: D) -> std::result::Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: std::str::FromStr,
    T::Err: std::fmt::Display,
{
    let raw: Option<String> = Option::deserialize(de)?;
    match raw.as_deref().map(str::trim) {
        None | Some("") => Ok(None),
        Some(s) => s.parse::<T>().map(Some).map_err(serde::de::Error::custom),
    }
}

/// Parses `since`/`until`. A bare date is the start of that day (UTC), or
/// with `end_of_day` the start of the next day (used as an exclusive bound).
///
/// # Errors
/// `Error::BadRequest` when the value is neither a date nor a timestamp.
pub fn parse_bound(raw: &str, end_of_day: bool) -> Result<DateTime<Utc>> {
    if let Ok(ts) = DateTime::parse_from_rfc3339(raw) {
        return Ok(ts.with_timezone(&Utc));
    }
    let date = NaiveDate::parse_from_str(raw, "%Y-%m-%d").map_err(|_| {
        Error::BadRequest(format!(
            "invalid date `{raw}`: use YYYY-MM-DD or an RFC 3339 timestamp"
        ))
    })?;
    let date = if end_of_day {
        date.succ_opt()
            .ok_or_else(|| Error::BadRequest(format!("invalid date `{raw}`")))?
    } else {
        date
    };
    Ok(date.and_time(NaiveTime::MIN).and_utc())
}

/// Summaries filed under `category`, as the main one or another.
fn in_category(category: &str) -> Condition {
    // The keys are stored as a JSON list, so a quoted key is a whole entry.
    let listed = Func::cust("instr")
        .arg(Expr::col((Entity, Column::MoreCategories)))
        .arg(format!("\"{category}\""));
    Condition::any()
        .add(Column::Category.eq(category))
        .add(ExprTrait::gt(listed, 0))
}

impl SummaryFilter {
    /// # Errors
    /// `Error::BadRequest` for unparsable dates.
    pub fn condition(&self) -> Result<Condition> {
        let mut cond = Condition::all();
        if let Some(min) = self.min_relevance {
            cond = cond.add(Column::Relevance.gte(min));
        }
        if let Some(topic_id) = self.topic_id {
            cond = cond.add(Column::TopicId.eq(topic_id));
        }
        if let Some(category) = &self.category {
            cond = cond.add(in_category(category));
        }
        if let Some(source) = &self.source {
            cond = cond.add(Column::Source.eq(source.as_str()));
        }
        if let Some(community) = &self.community {
            cond = cond.add(Column::Community.eq(community.as_str()));
        }
        if let Some(tool) = &self.tool {
            let name = Func::lower(Expr::col((Entity, Column::CurrentTool)));
            cond = cond.add(ExprTrait::eq(name, tool.trim().to_ascii_lowercase()));
        }
        if let Some(since) = &self.since {
            let since: DateTimeWithTimeZone = parse_bound(since, false)?.into();
            cond = cond.add(Column::PostedAt.gte(since));
        }
        if let Some(until) = &self.until {
            let end_of_day = !until.contains('T');
            let until: DateTimeWithTimeZone = parse_bound(until, end_of_day)?.into();
            cond = cond.add(if end_of_day {
                Column::PostedAt.lt(until)
            } else {
                Column::PostedAt.lte(until)
            });
        }
        if let Some(q) = &self.q {
            cond = cond.add(
                Condition::any()
                    .add(Column::Summary.contains(q))
                    .add(Column::CurrentTool.contains(q)),
            );
        }
        Ok(cond)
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

impl Model {
    /// # Errors
    /// `ModelError::EntityNotFound` when there is no such summary.
    pub async fn find_by_id(db: &DatabaseConnection, id: i64) -> ModelResult<Self> {
        Entity::find_by_id(id)
            .one(db)
            .await?
            .ok_or(ModelError::EntityNotFound)
    }

    /// Deletes a summary for good. Its item stays marked as seen, so it is
    /// not summarised again.
    ///
    /// # Errors
    /// `ModelError::EntityNotFound` when there is no such summary.
    pub async fn remove(db: &DatabaseConnection, id: i64) -> ModelResult<()> {
        Self::find_by_id(db, id).await?.delete(db).await?;
        Ok(())
    }

    /// Deletes several summaries for good and returns how many there were.
    /// Their items stay marked as seen. Ids that no longer exist are ignored.
    ///
    /// # Errors
    /// `ModelError::Message` for too many ids at once, or on database errors.
    pub async fn remove_many(db: &DatabaseConnection, ids: &[i64]) -> ModelResult<u64> {
        if ids.len() > MAX_BULK {
            return Err(ModelError::Message(format!(
                "delete at most {MAX_BULK} summaries at once"
            )));
        }
        let res = Entity::delete_many()
            .filter(Column::Id.is_in(ids.iter().copied()))
            .exec(db)
            .await?;
        Ok(res.rows_affected)
    }

    /// Files a summary under the categories a person picked, the main one
    /// first; none means "other". A rebuild leaves it in those that are still
    /// in use.
    ///
    /// # Errors
    /// `ModelError::EntityNotFound` when there is no such summary,
    /// `ModelError::Message` when its topic does not use a category (one the
    /// summary is already in may stay), or on database errors.
    pub async fn place(
        db: &DatabaseConnection,
        id: i64,
        categories: &[String],
    ) -> ModelResult<Self> {
        let summary = Self::find_by_id(db, id).await?;
        let current = summary.categories();
        let mut keys: Vec<String> = Vec::new();
        for key in categories.iter().filter(|k| *k != OTHER) {
            if keys.contains(key) {
                continue;
            }
            if !current.contains(key)
                && !topic_categories::Model::is_active(db, summary.topic_id, key).await?
            {
                return Err(ModelError::Message(
                    "pick categories that are in use".to_string(),
                ));
            }
            keys.push(key.clone());
        }
        let mut row = summary.into_active_model();
        row.set_categories(&keys);
        row.category_locked = ActiveValue::Set(true);
        Ok(row.update(db).await?)
    }

    /// A topic's newest summaries in "other" that nobody placed by hand.
    ///
    /// # Errors
    /// On database errors.
    pub async fn unplaced(
        db: &DatabaseConnection,
        topic_id: i64,
        limit: u64,
    ) -> ModelResult<Vec<Self>> {
        Ok(Entity::find()
            .filter(Column::TopicId.eq(topic_id))
            .filter(Column::Category.eq(OTHER))
            .filter(Column::CategoryLocked.eq(false))
            .order_by_desc(Column::Id)
            .limit(limit)
            .all(db)
            .await?)
    }

    /// Files a summary under `keys`, the main one first, if it is still in
    /// "other" and nobody has placed it by hand. Returns whether it moved.
    ///
    /// # Errors
    /// On database errors.
    pub async fn move_from_other(
        db: &DatabaseConnection,
        id: i64,
        keys: &[String],
    ) -> ModelResult<bool> {
        if keys.is_empty() {
            return Ok(false);
        }
        let mut row = ActiveModel {
            updated_at: ActiveValue::Set(chrono::Utc::now().into()),
            ..Default::default()
        };
        row.set_categories(keys);
        let moved = Entity::update_many()
            .set(row)
            .filter(Column::Id.eq(id))
            .filter(Column::Category.eq(OTHER))
            .filter(Column::CategoryLocked.eq(false))
            .exec(db)
            .await?;
        Ok(moved.rows_affected > 0)
    }

    /// Newest first, page by page (the web list).
    ///
    /// # Errors
    /// On bad filter values or database errors.
    pub async fn page(
        db: &DatabaseConnection,
        filter: &SummaryFilter,
        pagination: &query::PaginationQuery,
    ) -> Result<query::PageResponse<Self>> {
        let select = Entity::find()
            .order_by_desc(Column::PostedAt)
            .order_by_desc(Column::Id);
        query::paginate(db, select, Some(filter.condition()?), pagination).await
    }

    /// Newest first, by limit/offset (the public API). Returns the rows and
    /// the total number of matches.
    ///
    /// # Errors
    /// On bad filter values or database errors.
    pub async fn search(
        db: &DatabaseConnection,
        filter: &SummaryFilter,
        limit: u64,
        offset: u64,
    ) -> Result<(Vec<Self>, u64)> {
        let select = Entity::find().filter(filter.condition()?);
        let total = select.clone().count(db).await?;
        let rows = select
            .order_by_desc(Column::PostedAt)
            .order_by_desc(Column::Id)
            .limit(limit)
            .offset(offset)
            .all(db)
            .await?;
        Ok((rows, total))
    }

    /// How many summaries a topic has, in all and posted in the last 7 days.
    ///
    /// # Errors
    /// On database errors.
    pub async fn counts_for(db: &DatabaseConnection, topic_id: i64) -> ModelResult<(u64, u64)> {
        let all = Entity::find().filter(Column::TopicId.eq(topic_id));
        let week_ago: DateTimeWithTimeZone = (Utc::now() - chrono::Duration::days(7)).into();
        let total = all.clone().count(db).await?;
        let recent = all.filter(Column::PostedAt.gte(week_ago)).count(db).await?;
        Ok((total, recent))
    }

    /// Distinct (source, community) pairs that have summaries, for the filter
    /// dropdowns.
    ///
    /// # Errors
    /// On database errors.
    pub async fn communities(db: &DatabaseConnection) -> ModelResult<Vec<(String, String)>> {
        let rows: Vec<(String, String)> = Entity::find()
            .select_only()
            .column(Column::Source)
            .column(Column::Community)
            .distinct()
            .order_by_asc(Column::Source)
            .order_by_asc(Column::Community)
            .into_tuple()
            .all(db)
            .await?;
        Ok(rows)
    }

    /// Saves the anonymous summary of an item for a topic.
    ///
    /// Nothing that identifies the poster or the item is stored: no
    /// username, link, id, title or text. `posted_at` is the posting time
    /// rounded down to the hour.
    ///
    /// # Errors
    /// `ModelError::Message` for a `not_relevant` classification (those are
    /// never stored), or on database errors.
    pub async fn create_from(
        db: &DatabaseConnection,
        topic_id: i64,
        item: &SourceItem,
        c: &Classification,
    ) -> ModelResult<Self> {
        if !c.is_relevant() {
            return Err(ModelError::Message(
                "not_relevant items are not stored".to_string(),
            ));
        }
        let c = c.clone().scrubbed();
        let pain_points =
            serde_json::to_value(&c.pain_points).map_err(|e| ModelError::Message(e.to_string()))?;
        let summary = ActiveModel {
            source: ActiveValue::Set(item.source.to_string()),
            community: ActiveValue::Set(item.community.clone()),
            kind: ActiveValue::Set(item.kind.as_str().to_string()),
            posted_at: ActiveValue::Set(coarse_time(item.posted_at).into()),
            topic_id: ActiveValue::Set(topic_id),
            category: ActiveValue::Set(c.category.clone()),
            more_categories: ActiveValue::Set(serde_json::json!(c.more_categories)),
            theme: ActiveValue::Set(c.theme.clone()),
            current_tool: ActiveValue::Set(c.current_tool.clone()),
            pain_points: ActiveValue::Set(pain_points),
            segment: ActiveValue::Set(c.segment.as_str().to_string()),
            team_size: ActiveValue::Set(c.team_size.as_str().to_string()),
            relevance: ActiveValue::Set(c.relevance),
            summary: ActiveValue::Set(c.summary.clone()),
            ..Default::default()
        }
        .insert(db)
        .await?;
        Ok(summary)
    }

    /// Every category the summary is filed under, the main one first; only
    /// `other` when there is none.
    #[must_use]
    pub fn categories(&self) -> Vec<String> {
        let more: Vec<String> =
            serde_json::from_value(self.more_categories.clone()).unwrap_or_default();
        std::iter::once(self.category.clone()).chain(more).collect()
    }

    /// The stored pain points, decoded.
    #[must_use]
    pub fn pain_points(&self) -> Vec<String> {
        serde_json::from_value(self.pain_points.clone()).unwrap_or_default()
    }
}

impl ActiveModel {
    /// Files the summary under `keys`, the main one first; `other` when there
    /// are none.
    pub fn set_categories(&mut self, keys: &[String]) {
        let (main, more) = keys
            .split_first()
            .map_or((OTHER, &[][..]), |(main, more)| (main.as_str(), more));
        self.category = ActiveValue::Set(main.to_string());
        self.more_categories = ActiveValue::Set(serde_json::json!(more));
    }
}

/// Summaries per week, split by category.
#[derive(Debug, Clone, Serialize)]
pub struct WeekCount {
    /// The Monday (UTC) the week starts on.
    pub week_start: NaiveDate,
    /// Summaries per category key. One may count under several.
    pub counts: BTreeMap<String, u64>,
    pub total: u64,
    /// Average relevance that week; `None` for a week with no summaries.
    pub avg_relevance: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct NamedCount {
    pub name: String,
    pub count: u64,
}

/// A summary of the summaries in a date range, for the trends page.
#[derive(Debug, Clone, Serialize)]
pub struct Trends {
    pub since: NaiveDate,
    pub until: NaiveDate,
    pub total: u64,
    /// The topic's categories in a stable order (oldest first, then
    /// `other`), with their counts in the range. Dropped categories are
    /// listed only when they have summaries in the range.
    pub categories: Vec<TrendCategory>,
    pub avg_relevance: Option<f64>,
    /// Every week in the range, oldest first, including empty weeks.
    pub weeks: Vec<WeekCount>,
    /// The most-mentioned current tools, most first.
    pub tools: Vec<NamedCount>,
    /// The communities with the most summaries, most first.
    pub communities: Vec<CommunityCount>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TrendCategory {
    pub key: String,
    pub name: String,
    pub active: bool,
    pub count: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct CommunityCount {
    pub source: String,
    pub community: String,
    pub count: u64,
}

/// Posted at, main category, other categories, tool, source, community and
/// relevance.
type TrendRow = (
    DateTimeWithTimeZone,
    String,
    serde_json::Value,
    Option<String>,
    String,
    String,
    i64,
);

/// How many entries the tool and community lists keep.
const TOP_N: usize = 8;

fn monday_of(date: NaiveDate) -> NaiveDate {
    use chrono::Datelike;
    date - chrono::Duration::days(i64::from(date.weekday().num_days_from_monday()))
}

#[allow(clippy::cast_precision_loss)]
fn average(sum: i64, n: u64) -> Option<f64> {
    (n > 0).then(|| ((sum as f64 / n as f64) * 10.0).round() / 10.0)
}

/// Counts by name, case-insensitively, keeping the first spelling seen.
fn top_counts<'a>(names: impl Iterator<Item = &'a str>) -> Vec<NamedCount> {
    let mut counts: Vec<NamedCount> = Vec::new();
    for name in names.map(str::trim).filter(|n| !n.is_empty()) {
        match counts
            .iter_mut()
            .find(|c| c.name.eq_ignore_ascii_case(name))
        {
            Some(c) => c.count += 1,
            None => counts.push(NamedCount {
                name: name.to_string(),
                count: 1,
            }),
        }
    }
    counts.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    counts.truncate(TOP_N);
    counts
}

fn top_communities<'a>(pairs: impl Iterator<Item = (&'a str, &'a str)>) -> Vec<CommunityCount> {
    let mut counts: Vec<CommunityCount> = Vec::new();
    for (source, community) in pairs {
        match counts
            .iter_mut()
            .find(|c| c.source == source && c.community.eq_ignore_ascii_case(community))
        {
            Some(c) => c.count += 1,
            None => counts.push(CommunityCount {
                source: source.to_string(),
                community: community.to_string(),
                count: 1,
            }),
        }
    }
    counts.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| a.community.cmp(&b.community))
    });
    counts.truncate(TOP_N);
    counts
}

impl Model {
    /// Summarises a topic's summaries posted in the `weeks` weeks ending
    /// with the week that contains `until` (1 to 52 weeks).
    ///
    /// # Errors
    /// On database errors.
    pub async fn trends(
        db: &DatabaseConnection,
        topic_id: i64,
        weeks: u32,
        until: NaiveDate,
    ) -> ModelResult<Trends> {
        let weeks = weeks.clamp(1, 52);
        let first = monday_of(until) - chrono::Duration::weeks(i64::from(weeks - 1));
        let start: DateTimeWithTimeZone = first.and_time(NaiveTime::MIN).and_utc().into();
        let end: DateTimeWithTimeZone = (until + chrono::Duration::days(1))
            .and_time(NaiveTime::MIN)
            .and_utc()
            .into();

        let rows: Vec<TrendRow> = Entity::find()
            .select_only()
            .column(Column::PostedAt)
            .column(Column::Category)
            .column(Column::MoreCategories)
            .column(Column::CurrentTool)
            .column(Column::Source)
            .column(Column::Community)
            .column(Column::Relevance)
            .filter(Column::TopicId.eq(topic_id))
            .filter(Column::PostedAt.gte(start))
            .filter(Column::PostedAt.lt(end))
            .into_tuple()
            .all(db)
            .await?;

        let mut buckets: Vec<(WeekCount, i64)> = (0..weeks)
            .map(|i| {
                (
                    WeekCount {
                        week_start: first + chrono::Duration::weeks(i64::from(i)),
                        counts: BTreeMap::new(),
                        total: 0,
                        avg_relevance: None,
                    },
                    0,
                )
            })
            .collect();
        let mut totals: BTreeMap<String, u64> = BTreeMap::new();
        let mut relevance_sum = 0_i64;
        let mut total = 0_u64;
        for (posted_at, category, more, _, _, _, relevance) in &rows {
            let week = monday_of(posted_at.with_timezone(&Utc).date_naive());
            let Some((bucket, sum)) = buckets.iter_mut().find(|(b, _)| b.week_start == week) else {
                continue;
            };
            let more: Vec<String> = serde_json::from_value(more.clone()).unwrap_or_default();
            for key in std::iter::once(category).chain(&more) {
                *bucket.counts.entry(key.clone()).or_default() += 1;
                *totals.entry(key.clone()).or_default() += 1;
            }
            bucket.total += 1;
            total += 1;
            *sum += relevance;
            relevance_sum += relevance;
        }

        let weeks = buckets
            .into_iter()
            .map(|(mut b, sum)| {
                b.avg_relevance = average(sum, b.total);
                b
            })
            .collect();

        let mut categories: Vec<TrendCategory> = topic_categories::Model::all_for(db, topic_id)
            .await?
            .into_iter()
            .map(|c| TrendCategory {
                count: totals.get(&c.key).copied().unwrap_or(0),
                key: c.key,
                name: c.name,
                active: c.active,
            })
            .filter(|c| c.active || c.count > 0)
            .collect();
        categories.push(TrendCategory {
            key: OTHER.to_string(),
            name: "Other".to_string(),
            active: true,
            count: totals.get(OTHER).copied().unwrap_or(0),
        });
        Ok(Trends {
            since: first,
            until,
            total,
            categories,
            avg_relevance: average(relevance_sum, total),
            weeks,
            tools: top_counts(rows.iter().filter_map(|r| r.3.as_deref())),
            communities: top_communities(rows.iter().map(|r| (r.4.as_str(), r.5.as_str()))),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{monday_of, parse_bound, top_counts};
    use chrono::NaiveDate;

    #[test]
    fn finds_the_monday_of_a_week() {
        let day = |d| NaiveDate::from_ymd_opt(2026, 11, d).unwrap();
        assert_eq!(monday_of(day(23)), day(23));
        assert_eq!(monday_of(day(27)), day(23));
        assert_eq!(monday_of(day(29)), day(23));
        assert_eq!(monday_of(day(30)), day(30));
    }

    #[test]
    fn groups_names_ignoring_case() {
        let top = top_counts(
            [
                "Asana", "asana ", "Trello", "", "ClickUp", "Trello", "ASANA",
            ]
            .into_iter(),
        );
        let pairs: Vec<_> = top.iter().map(|c| (c.name.as_str(), c.count)).collect();
        assert_eq!(pairs, vec![("Asana", 3), ("Trello", 2), ("ClickUp", 1)]);
    }

    #[test]
    fn parses_dates_and_timestamps() {
        assert_eq!(
            parse_bound("2026-11-01", false).unwrap().to_rfc3339(),
            "2026-11-01T00:00:00+00:00"
        );
        assert_eq!(
            parse_bound("2026-11-01", true).unwrap().to_rfc3339(),
            "2026-11-02T00:00:00+00:00"
        );
        assert_eq!(
            parse_bound("2026-11-01T10:30:00-05:00", false)
                .unwrap()
                .to_rfc3339(),
            "2026-11-01T15:30:00+00:00"
        );
        assert!(parse_bound("last tuesday", false).is_err());
    }
}
