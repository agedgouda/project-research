use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

pub use super::_entities::leads::{self, ActiveModel, Column, Entity, Model};
use super::{
    classifier::{Category, Classification},
    privacy::coarse_time,
    reddit::RedditItem,
};
pub type Leads = Entity;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LeadStatus {
    New,
    Replied,
    Ignored,
}

impl LeadStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Replied => "replied",
            Self::Ignored => "ignored",
        }
    }
}

/// Lead categories that are stored. `not_relevant` items are never saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeadCategory {
    TooComplex,
    NoTool,
}

impl LeadCategory {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TooComplex => "too_complex",
            Self::NoTool => "no_tool",
        }
    }
}

/// Filters shared by the web list and the public API. Every field is
/// optional; absent means "don't filter on this".
#[derive(Debug, Clone, Default, Deserialize)]
pub struct LeadFilter {
    pub status: Option<LeadStatus>,
    #[serde(default, deserialize_with = "empty_as_none")]
    pub min_score: Option<i64>,
    pub category: Option<LeadCategory>,
    #[serde(default, deserialize_with = "empty_as_none")]
    pub subreddit: Option<String>,
    /// ISO date (`2026-11-01`) or RFC 3339 timestamp; inclusive.
    #[serde(default, deserialize_with = "empty_as_none")]
    pub since: Option<String>,
    /// ISO date or RFC 3339 timestamp; a bare date includes that whole day.
    #[serde(default, deserialize_with = "empty_as_none")]
    pub until: Option<String>,
    /// Free-text search over the summary, suggested angle, current tool and notes.
    #[serde(default, deserialize_with = "empty_as_none")]
    pub q: Option<String>,
}

/// Lets `?min_score=&q=` (empty form fields) mean "not set".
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

impl LeadFilter {
    /// # Errors
    /// `Error::BadRequest` for unparsable dates.
    pub fn condition(&self) -> Result<Condition> {
        let mut cond = Condition::all();
        if let Some(status) = self.status {
            cond = cond.add(Column::Status.eq(status.as_str()));
        }
        if let Some(min) = self.min_score {
            cond = cond.add(Column::FitScore.gte(min));
        }
        if let Some(category) = self.category {
            cond = cond.add(Column::Category.eq(category.as_str()));
        }
        if let Some(sub) = &self.subreddit {
            cond = cond.add(Column::Subreddit.eq(sub.as_str()));
        }
        if let Some(since) = &self.since {
            let since: DateTimeWithTimeZone = parse_bound(since, false)?.into();
            cond = cond.add(Column::CreatedAt.gte(since));
        }
        if let Some(until) = &self.until {
            let end_of_day = !until.contains('T');
            let until: DateTimeWithTimeZone = parse_bound(until, end_of_day)?.into();
            cond = cond.add(if end_of_day {
                Column::CreatedAt.lt(until)
            } else {
                Column::CreatedAt.lte(until)
            });
        }
        if let Some(q) = &self.q {
            cond = cond.add(
                Condition::any()
                    .add(Column::Summary.contains(q))
                    .add(Column::SuggestedAngle.contains(q))
                    .add(Column::CurrentTool.contains(q))
                    .add(Column::Notes.contains(q)),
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
    /// `ModelError::EntityNotFound` when there is no such lead.
    pub async fn find_by_id(db: &DatabaseConnection, id: i64) -> ModelResult<Self> {
        Entity::find_by_id(id)
            .one(db)
            .await?
            .ok_or(ModelError::EntityNotFound)
    }

    /// Newest first, page by page (the web list).
    ///
    /// # Errors
    /// On bad filter values or database errors.
    pub async fn page(
        db: &DatabaseConnection,
        filter: &LeadFilter,
        pagination: &query::PaginationQuery,
    ) -> Result<query::PageResponse<Self>> {
        let select = Entity::find()
            .order_by_desc(Column::CreatedAt)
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
        filter: &LeadFilter,
        limit: u64,
        offset: u64,
    ) -> Result<(Vec<Self>, u64)> {
        let select = Entity::find().filter(filter.condition()?);
        let total = select.clone().count(db).await?;
        let rows = select
            .order_by_desc(Column::CreatedAt)
            .order_by_desc(Column::Id)
            .limit(limit)
            .offset(offset)
            .all(db)
            .await?;
        Ok((rows, total))
    }

    /// Distinct subreddits that have leads, for the filter dropdown.
    ///
    /// # Errors
    /// On database errors.
    pub async fn subreddits(db: &DatabaseConnection) -> ModelResult<Vec<String>> {
        let rows: Vec<String> = Entity::find()
            .select_only()
            .column(Column::Subreddit)
            .distinct()
            .order_by_asc(Column::Subreddit)
            .into_tuple()
            .all(db)
            .await?;
        Ok(rows)
    }

    /// Saves the anonymous classification of an item as a new lead.
    ///
    /// Nothing that identifies the poster is stored: no username, link, id,
    /// title or text. `item_hash` is the keyed hash of the Reddit id (see
    /// `privacy::hash_item_id`), and `created_at` is the posting time
    /// rounded down to the hour.
    ///
    /// # Errors
    /// `ModelError::Message` for a `not_relevant` classification (those are
    /// never stored), or on database errors.
    pub async fn create_from(
        db: &DatabaseConnection,
        item_hash: &str,
        item: &RedditItem,
        c: &Classification,
    ) -> ModelResult<Self> {
        let category = match c.category {
            Category::TooComplex => LeadCategory::TooComplex,
            Category::NoTool => LeadCategory::NoTool,
            Category::NotRelevant => {
                return Err(ModelError::Message(
                    "not_relevant items are not stored".to_string(),
                ))
            }
        };
        let c = c.clone().normalized();
        let now: DateTimeWithTimeZone = Utc::now().into();
        let pain_points =
            serde_json::to_value(&c.pain_points).map_err(|e| ModelError::Message(e.to_string()))?;
        let lead = ActiveModel {
            item_hash: ActiveValue::Set(item_hash.to_string()),
            kind: ActiveValue::Set(item.kind.as_str().to_string()),
            subreddit: ActiveValue::Set(item.subreddit.clone()),
            created_at: ActiveValue::Set(coarse_time(item.created_at).into()),
            fetched_at: ActiveValue::Set(now),
            updated_at: ActiveValue::Set(now),
            category: ActiveValue::Set(category.as_str().to_string()),
            current_tool: ActiveValue::Set(c.current_tool),
            pain_points: ActiveValue::Set(pain_points),
            work_type: ActiveValue::Set(c.work_type.as_str().to_string()),
            team_size: ActiveValue::Set(c.team_size),
            fit_score: ActiveValue::Set(c.fit_score),
            summary: ActiveValue::Set(c.summary),
            suggested_angle: ActiveValue::Set(c.suggested_angle),
            status: ActiveValue::Set(LeadStatus::New.as_str().to_string()),
            notes: ActiveValue::Set(None),
            ..Default::default()
        }
        .insert(db)
        .await?;
        Ok(lead)
    }

    /// The stored pain points, decoded.
    #[must_use]
    pub fn pain_points(&self) -> Vec<String> {
        serde_json::from_value(self.pain_points.clone()).unwrap_or_default()
    }
}

impl ActiveModel {
    /// # Errors
    /// On database errors.
    pub async fn set_status(
        mut self,
        db: &DatabaseConnection,
        status: LeadStatus,
    ) -> ModelResult<Model> {
        self.status = ActiveValue::Set(status.as_str().to_string());
        Ok(self.update(db).await?)
    }

    /// Empty notes are stored as `NULL`.
    ///
    /// # Errors
    /// On database errors.
    pub async fn set_notes(mut self, db: &DatabaseConnection, notes: &str) -> ModelResult<Model> {
        let notes = Some(notes.to_string()).filter(|n| !n.trim().is_empty());
        self.notes = ActiveValue::Set(notes);
        Ok(self.update(db).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::parse_bound;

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
