//! A topic is one research search: its own keywords, the sources and
//! subreddits it reads, its prompts and its categories.

use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

pub use super::_entities::topics::{ActiveModel, Column, Entity, Model};
use super::{
    keywords::KeywordFilter,
    sources::{bluesky, feeds, github, hackernews, inspections, reddit},
};
pub type Topics = Entity;

/// Every source a topic can read.
pub const SOURCES: &[&str] = &[
    reddit::SOURCE,
    hackernews::SOURCE,
    bluesky::SOURCE,
    github::SOURCE,
    feeds::SOURCE,
    inspections::SOURCE,
];

const MAX_NAME: usize = 100;
const MAX_KEYWORDS: usize = 100;
/// Most feed addresses, and most inspected businesses, per topic.
const MAX_LINES: usize = 20;

/// What the topic form sends.
#[derive(Debug, Clone, Deserialize)]
pub struct TopicParams {
    pub name: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(default)]
    pub subreddits: Vec<String>,
    /// Feed addresses.
    #[serde(default)]
    pub feeds: Vec<String>,
    /// Inspected businesses, each `name | street address`.
    #[serde(default)]
    pub inspections: Vec<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
}

const fn yes() -> bool {
    true
}

fn tidy(list: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in list.iter().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        if !out.iter().any(|o| o.eq_ignore_ascii_case(item)) {
            out.push(item.to_string());
        }
    }
    out
}

impl TopicParams {
    /// Trims and de-duplicates the lists, then checks them.
    ///
    /// # Errors
    /// A message for the person editing the topic.
    pub fn cleaned(&self) -> std::result::Result<Self, String> {
        let name = self.name.trim().to_string();
        if name.is_empty() {
            return Err("give the topic a name".to_string());
        }
        if name.chars().count() > MAX_NAME {
            return Err(format!("the name is longer than {MAX_NAME} characters"));
        }
        let sources = tidy(&self.sources);
        if let Some(bad) = sources.iter().find(|s| !SOURCES.contains(&s.as_str())) {
            return Err(format!("unknown source `{bad}`"));
        }
        let subreddits: Vec<String> = tidy(&self.subreddits)
            .into_iter()
            .map(|s| {
                s.trim_start_matches("r/")
                    .trim_start_matches("/r/")
                    .to_string()
            })
            .collect();
        if let Some(bad) = subreddits.iter().find(|s| {
            s.len() < 2 || s.len() > 21 || !s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        }) {
            return Err(format!("`{bad}` is not a subreddit name"));
        }
        let feeds = tidy(&self.feeds);
        if let Some(bad) = feeds.iter().find(|f| !feeds::is_allowed(f)) {
            return Err(format!("`{bad}` is not a public https:// feed address"));
        }
        let inspections = tidy(&self.inspections);
        if let Some(bad) = inspections
            .iter()
            .find(|p| inspections::Place::parse(p).is_none())
        {
            return Err(format!("write `{bad}` as: business name | street address"));
        }
        if feeds.len() > MAX_LINES || inspections.len() > MAX_LINES {
            return Err(format!("use at most {MAX_LINES} feeds and inspections"));
        }
        let keywords = tidy(&self.keywords);
        if keywords.is_empty() {
            return Err("add at least one keyword".to_string());
        }
        if keywords.len() > MAX_KEYWORDS {
            return Err(format!("use at most {MAX_KEYWORDS} keywords"));
        }
        KeywordFilter::new(&keywords).map_err(|e| format!("a re: keyword is not valid: {e}"))?;
        Ok(Self {
            name,
            enabled: self.enabled,
            sources,
            subreddits,
            feeds,
            inspections,
            keywords,
        })
    }
}

/// A topic as the web pages show it.
#[derive(Debug, Clone, Serialize)]
pub struct TopicView {
    pub id: i64,
    pub name: String,
    pub enabled: bool,
    pub sources: Vec<String>,
    pub subreddits: Vec<String>,
    pub feeds: Vec<String>,
    pub inspections: Vec<String>,
    pub keywords: Vec<String>,
}

impl From<&Model> for TopicView {
    fn from(m: &Model) -> Self {
        Self {
            id: m.id,
            name: m.name.clone(),
            enabled: m.enabled,
            sources: m.sources(),
            subreddits: m.subreddits(),
            feeds: m.feeds(),
            inspections: m.inspections(),
            keywords: m.keywords(),
        }
    }
}

fn strings(v: &serde_json::Value) -> Vec<String> {
    serde_json::from_value(v.clone()).unwrap_or_default()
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
    #[must_use]
    pub fn sources(&self) -> Vec<String> {
        strings(&self.sources)
    }

    #[must_use]
    pub fn subreddits(&self) -> Vec<String> {
        strings(&self.subreddits)
    }

    #[must_use]
    pub fn feeds(&self) -> Vec<String> {
        strings(&self.feeds)
    }

    #[must_use]
    pub fn inspections(&self) -> Vec<String> {
        strings(&self.inspections)
    }

    #[must_use]
    pub fn keywords(&self) -> Vec<String> {
        strings(&self.keywords)
    }

    #[must_use]
    pub fn reads(&self, source: &str) -> bool {
        self.sources().iter().any(|s| s == source)
    }

    /// Every topic, oldest first.
    ///
    /// # Errors
    /// On database errors.
    pub async fn all(db: &DatabaseConnection) -> ModelResult<Vec<Self>> {
        Ok(Entity::find().order_by_asc(Column::Id).all(db).await?)
    }

    /// The topics the fetch job runs, oldest first.
    ///
    /// # Errors
    /// On database errors.
    pub async fn enabled(db: &DatabaseConnection) -> ModelResult<Vec<Self>> {
        Ok(Entity::find()
            .filter(Column::Enabled.eq(true))
            .order_by_asc(Column::Id)
            .all(db)
            .await?)
    }

    /// # Errors
    /// `ModelError::EntityNotFound` when there is no such topic.
    pub async fn find_by_id(db: &DatabaseConnection, id: i64) -> ModelResult<Self> {
        Entity::find_by_id(id)
            .one(db)
            .await?
            .ok_or(ModelError::EntityNotFound)
    }

    /// # Errors
    /// `ModelError::Message` for invalid input, or on database errors.
    pub async fn create(db: &DatabaseConnection, params: &TopicParams) -> ModelResult<Self> {
        let p = params.cleaned().map_err(ModelError::Message)?;
        Ok(ActiveModel {
            name: ActiveValue::Set(p.name),
            enabled: ActiveValue::Set(p.enabled),
            sources: ActiveValue::Set(serde_json::json!(p.sources)),
            subreddits: ActiveValue::Set(serde_json::json!(p.subreddits)),
            feeds: ActiveValue::Set(serde_json::json!(p.feeds)),
            inspections: ActiveValue::Set(serde_json::json!(p.inspections)),
            keywords: ActiveValue::Set(serde_json::json!(p.keywords)),
            ..Default::default()
        }
        .insert(db)
        .await?)
    }

    /// # Errors
    /// `ModelError::Message` for invalid input, or on database errors.
    pub async fn update_from(
        self,
        db: &DatabaseConnection,
        params: &TopicParams,
    ) -> ModelResult<Self> {
        let p = params.cleaned().map_err(ModelError::Message)?;
        let mut row = self.into_active_model();
        row.name = ActiveValue::Set(p.name);
        row.enabled = ActiveValue::Set(p.enabled);
        row.sources = ActiveValue::Set(serde_json::json!(p.sources));
        row.subreddits = ActiveValue::Set(serde_json::json!(p.subreddits));
        row.feeds = ActiveValue::Set(serde_json::json!(p.feeds));
        row.inspections = ActiveValue::Set(serde_json::json!(p.inspections));
        row.keywords = ActiveValue::Set(serde_json::json!(p.keywords));
        Ok(row.update(db).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(keywords: &[&str]) -> TopicParams {
        TopicParams {
            name: "  CRM pain ".to_string(),
            enabled: true,
            sources: vec!["hackernews".to_string(), "hackernews".to_string()],
            subreddits: vec!["r/sales".to_string(), " ".to_string()],
            feeds: vec![],
            inspections: vec![],
            keywords: keywords.iter().map(|k| (*k).to_string()).collect(),
        }
    }

    #[test]
    fn cleans_and_checks_input() {
        let p = params(&["crm is too complicated", "CRM is too complicated"])
            .cleaned()
            .unwrap();
        assert_eq!(p.name, "CRM pain");
        assert_eq!(p.sources, vec!["hackernews"]);
        assert_eq!(p.subreddits, vec!["sales"]);
        assert_eq!(p.keywords.len(), 1);

        assert!(params(&[]).cleaned().is_err(), "needs a keyword");
        assert!(params(&["re:("]).cleaned().is_err(), "bad regex");
        let mut bad = params(&["x"]);
        bad.sources = vec!["myspace".to_string()];
        assert!(bad.cleaned().is_err(), "unknown source");
        let mut bad = params(&["x"]);
        bad.feeds = vec!["http://example.com/feed".to_string()];
        assert!(bad.cleaned().is_err(), "not https");
        let mut bad = params(&["x"]);
        bad.inspections = vec!["Silver Diner".to_string()];
        assert!(bad.cleaned().is_err(), "no address");
    }
}
