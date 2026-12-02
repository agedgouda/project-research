//! Each topic's categories. They start from the data: the app proposes new
//! ones from the free-form themes of summaries that fit no category, and
//! adds them on its own. People can rename, redefine, add, drop or merge
//! them; the app never changes or removes a category itself, unless someone asks
//! for a rebuild (see [`super::rebuild`]).
//!
//! Changes apply going forward, with three exceptions: a merge also moves the
//! merged category's existing summaries (a database update, no AI call), an
//! added category has the "other" summaries re-checked (see
//! [`super::refile`]), and a rebuild re-sorts them all.

use std::collections::HashMap;

use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

pub use super::_entities::topic_categories::{ActiveModel, Column, Entity, Model};
use super::{
    _entities::topics,
    ai::Ai,
    classifier::{self, CategoryChoice},
    prompts, summaries,
    task_statuses::{self, topic_key, CATEGORIES},
};
pub type TopicCategories = Entity;

/// What a summary gets when no category fits.
pub const OTHER: &str = "other";
/// What the classifier answers for content outside the topic. Never stored.
pub const NOT_RELEVANT: &str = "not_relevant";

pub const ORIGIN_INITIAL: &str = "initial";
pub const ORIGIN_AUTO: &str = "auto";
pub const ORIGIN_PERSON: &str = "person";

/// Themes of "other" summaries needed before categories are proposed.
pub const MIN_THEMES: usize = 20;
/// Share of new summaries (in percent) that must land in "other" before more
/// categories are proposed for a topic that already has some.
pub const OTHER_SHARE_PERCENT: u64 = 15;
/// Most themes sent in one proposal.
pub const MAX_THEMES: u64 = 200;
/// Most categories added at once: a first set, then a few at a time.
pub const FIRST_SET: usize = 8;
pub const LATER_SET: usize = 3;

const MAX_NAME: usize = 60;
const MAX_DEFINITION: usize = 500;

#[derive(Debug, Clone, Deserialize)]
pub struct CategoryParams {
    pub name: String,
    pub definition: String,
}

impl CategoryParams {
    /// Trims and checks the name and description.
    ///
    /// # Errors
    /// A message for the person editing the category.
    pub fn cleaned(&self) -> std::result::Result<(String, String), String> {
        let name = self.name.trim().to_string();
        let definition = self.definition.trim().to_string();
        if name.is_empty() {
            return Err("give the category a name".to_string());
        }
        if name.chars().count() > MAX_NAME {
            return Err(format!("the name is longer than {MAX_NAME} characters"));
        }
        if definition.is_empty() {
            return Err("describe what belongs in the category".to_string());
        }
        if definition.chars().count() > MAX_DEFINITION {
            return Err(format!(
                "the description is longer than {MAX_DEFINITION} characters"
            ));
        }
        Ok((name, definition))
    }
}

/// A category as the web pages show it.
#[derive(Debug, Clone, Serialize)]
pub struct CategoryView {
    pub key: String,
    pub name: String,
    pub definition: String,
    pub origin: String,
    pub active: bool,
    pub created_at: DateTimeWithTimeZone,
}

impl From<&Model> for CategoryView {
    fn from(m: &Model) -> Self {
        Self {
            key: m.key.clone(),
            name: m.name.clone(),
            definition: m.definition.clone(),
            origin: m.origin.clone(),
            active: m.active,
            created_at: m.created_at,
        }
    }
}

/// A stable key from a name: `Too many settings` → `too_many_settings`.
#[must_use]
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    let out = out
        .trim_end_matches('_')
        .chars()
        .take(40)
        .collect::<String>();
    if out.is_empty() {
        "category".to_string()
    } else {
        out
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

impl From<&Model> for CategoryChoice {
    fn from(m: &Model) -> Self {
        Self {
            key: m.key.clone(),
            name: m.name.clone(),
            definition: m.definition.clone(),
        }
    }
}

impl Model {
    /// Every category of a topic, including dropped ones, oldest first. The
    /// order is stable, so chart colours follow the category.
    ///
    /// # Errors
    /// On database errors.
    pub async fn all_for(db: &DatabaseConnection, topic_id: i64) -> ModelResult<Vec<Self>> {
        Ok(Entity::find()
            .filter(Column::TopicId.eq(topic_id))
            .order_by_asc(Column::Id)
            .all(db)
            .await?)
    }

    /// The categories new summaries are sorted into.
    ///
    /// # Errors
    /// On database errors.
    pub async fn active_for(db: &DatabaseConnection, topic_id: i64) -> ModelResult<Vec<Self>> {
        Ok(Entity::find()
            .filter(Column::TopicId.eq(topic_id))
            .filter(Column::Active.eq(true))
            .order_by_asc(Column::Id)
            .all(db)
            .await?)
    }

    /// Whether the topic still sorts new summaries into `key`.
    ///
    /// # Errors
    /// On database errors.
    pub async fn is_active(db: &DatabaseConnection, topic_id: i64, key: &str) -> ModelResult<bool> {
        Ok(Entity::find()
            .filter(Column::TopicId.eq(topic_id))
            .filter(Column::Key.eq(key))
            .filter(Column::Active.eq(true))
            .one(db)
            .await?
            .is_some())
    }

    async fn find(db: &DatabaseConnection, topic_id: i64, key: &str) -> ModelResult<Self> {
        Entity::find()
            .filter(Column::TopicId.eq(topic_id))
            .filter(Column::Key.eq(key))
            .one(db)
            .await?
            .ok_or(ModelError::EntityNotFound)
    }

    async fn free_key<C: ConnectionTrait>(
        db: &C,
        topic_id: i64,
        name: &str,
    ) -> ModelResult<String> {
        let base = slug(name);
        let mut key = base.clone();
        let mut n = 2;
        loop {
            let reserved = key == OTHER || key == NOT_RELEVANT;
            let taken = Entity::find()
                .filter(Column::TopicId.eq(topic_id))
                .filter(Column::Key.eq(key.as_str()))
                .one(db)
                .await?
                .is_some();
            if !reserved && !taken {
                return Ok(key);
            }
            key = format!("{base}_{n}");
            n += 1;
        }
    }

    /// Adds a category.
    ///
    /// # Errors
    /// `ModelError::Message` for invalid input, or on database errors.
    pub async fn add<C: ConnectionTrait>(
        db: &C,
        topic_id: i64,
        params: &CategoryParams,
        origin: &str,
    ) -> ModelResult<Self> {
        let (name, definition) = params.cleaned().map_err(ModelError::Message)?;
        let key = Self::free_key(db, topic_id, &name).await?;
        Ok(ActiveModel {
            topic_id: ActiveValue::Set(topic_id),
            key: ActiveValue::Set(key),
            name: ActiveValue::Set(name),
            definition: ActiveValue::Set(definition),
            origin: ActiveValue::Set(origin.to_string()),
            active: ActiveValue::Set(true),
            ..Default::default()
        }
        .insert(db)
        .await?)
    }

    /// Renames or redefines a category. Its key stays, so its history in the
    /// trends carries on under the new name. From then on it counts as the
    /// person's own, and a rebuild keeps it.
    ///
    /// # Errors
    /// `ModelError::EntityNotFound` or `ModelError::Message`, or on database
    /// errors.
    pub async fn edit(
        db: &DatabaseConnection,
        topic_id: i64,
        key: &str,
        params: &CategoryParams,
    ) -> ModelResult<Self> {
        let (name, definition) = params.cleaned().map_err(ModelError::Message)?;
        let mut row = Self::find(db, topic_id, key).await?.into_active_model();
        row.name = ActiveValue::Set(name);
        row.definition = ActiveValue::Set(definition);
        row.origin = ActiveValue::Set(ORIGIN_PERSON.to_string());
        row.active = ActiveValue::Set(true);
        Ok(row.update(db).await?)
    }

    /// Stops using a category for new summaries. Existing summaries keep it.
    ///
    /// # Errors
    /// `ModelError::EntityNotFound`, or on database errors.
    pub async fn drop_category(
        db: &DatabaseConnection,
        topic_id: i64,
        key: &str,
    ) -> ModelResult<()> {
        let mut row = Self::find(db, topic_id, key).await?.into_active_model();
        row.active = ActiveValue::Set(false);
        row.update(db).await?;
        Ok(())
    }

    /// Folds `from` into `into`: `from` is dropped and its existing summaries
    /// move to `into`.
    ///
    /// # Errors
    /// `ModelError::EntityNotFound` or `ModelError::Message`, or on database
    /// errors.
    pub async fn merge(
        db: &DatabaseConnection,
        topic_id: i64,
        from: &str,
        into: &str,
    ) -> ModelResult<()> {
        if from == into {
            return Err(ModelError::Message(
                "pick a different category to merge into".to_string(),
            ));
        }
        let target = Self::find(db, topic_id, into).await?;
        if !target.active {
            return Err(ModelError::Message(
                "merge into a category that is in use".to_string(),
            ));
        }
        Self::drop_category(db, topic_id, from).await?;
        let filter = summaries::SummaryFilter {
            topic_id: Some(topic_id),
            category: Some(from.to_string()),
            ..Default::default()
        };
        let condition = filter
            .condition()
            .map_err(|e| ModelError::Message(e.to_string()))?;
        let tx = db.begin().await?;
        for s in summaries::Entity::find().filter(condition).all(&tx).await? {
            let mut keys: Vec<String> = Vec::new();
            for key in s.categories() {
                let key = if key == from { into.to_string() } else { key };
                if !keys.contains(&key) {
                    keys.push(key);
                }
            }
            let mut row = s.into_active_model();
            row.set_categories(&keys);
            row.update(&tx).await?;
        }
        tx.commit().await?;
        Ok(())
    }
}

impl Model {
    /// Replaces the topic's automatic categories with `set` and files its
    /// summaries. Categories a person added or edited stay as they are.
    /// `sorted` pairs a summary id with positions in `set`, the main one
    /// first, or none for "other"; `set` may name a person's category, to file summaries there.
    /// Any other category whose name is in `set` is kept with the new
    /// definition, and the rest are dropped. A summary a person placed stays
    /// in those of its categories that are in use. All or nothing.
    ///
    /// # Errors
    /// `ModelError::Message` for invalid input, or on database errors.
    pub async fn replace_all(
        db: &DatabaseConnection,
        topic_id: i64,
        set: &[CategoryParams],
        sorted: &[(i64, Vec<usize>)],
    ) -> ModelResult<()> {
        let tx = db.begin().await?;
        // Writing first takes SQLite's write lock before anything is read.
        Entity::update_many()
            .col_expr(Column::Active, sea_orm::sea_query::Expr::value(false))
            .filter(Column::TopicId.eq(topic_id))
            .filter(Column::Origin.ne(ORIGIN_PERSON))
            .exec(&tx)
            .await?;
        let old = Entity::find()
            .filter(Column::TopicId.eq(topic_id))
            .all(&tx)
            .await?;
        let mut keys: Vec<String> = Vec::with_capacity(set.len());
        for params in set {
            let (name, definition) = params.cleaned().map_err(ModelError::Message)?;
            let key = match old.iter().find(|c| c.name.eq_ignore_ascii_case(&name)) {
                Some(c) if c.active => c.key.clone(),
                Some(c) => {
                    let mut row = c.clone().into_active_model();
                    row.definition = ActiveValue::Set(definition);
                    row.origin = ActiveValue::Set(ORIGIN_AUTO.to_string());
                    row.active = ActiveValue::Set(true);
                    row.update(&tx).await?.key
                }
                None => Self::add(&tx, topic_id, params, ORIGIN_AUTO).await?.key,
            };
            keys.push(key);
        }
        let in_use: Vec<String> = Entity::find()
            .filter(Column::TopicId.eq(topic_id))
            .filter(Column::Active.eq(true))
            .all(&tx)
            .await?
            .into_iter()
            .map(|c| c.key)
            .collect();
        let picks: HashMap<i64, &Vec<usize>> = sorted.iter().map(|(id, p)| (*id, p)).collect();
        let rows = summaries::Entity::find()
            .filter(summaries::Column::TopicId.eq(topic_id))
            .all(&tx)
            .await?;
        for s in rows {
            let before = s.categories();
            // A summary a person placed stays where it can. Any other one that
            // is not in `sorted` (saved while the AI was working) goes to
            // "other" rather than staying in a dropped category.
            let mut kept: Vec<String> = Vec::new();
            if s.category_locked {
                kept = before
                    .iter()
                    .filter(|k| in_use.contains(*k))
                    .cloned()
                    .collect();
            }
            let locked = s.category_locked && (s.category == OTHER || !kept.is_empty());
            let after = if locked {
                kept
            } else {
                picks
                    .get(&s.id)
                    .map(|p| p.iter().filter_map(|i| keys.get(*i).cloned()).collect())
                    .unwrap_or_default()
            };
            if after == before && locked == s.category_locked {
                continue;
            }
            let mut row = s.into_active_model();
            row.set_categories(&after);
            row.category_locked = ActiveValue::Set(locked);
            row.update(&tx).await?;
        }
        tx.commit().await?;
        Ok(())
    }
}

/// Whether enough summaries have landed in "other" to propose categories:
/// at least [`MIN_THEMES`], and, when the topic has categories, at least
/// [`OTHER_SHARE_PERCENT`] of the summaries saved since the last addition.
#[must_use]
pub fn proposal_due(has_categories: bool, others: usize, saved_since: u64) -> bool {
    others >= MIN_THEMES
        && (!has_categories || (others as u64) * 100 >= saved_since * OTHER_SHARE_PERCENT)
}

impl Model {
    /// Proposes categories from the themes of a topic's "other" summaries
    /// and adds them, when [`proposal_due`] says so. Existing categories are
    /// never changed or removed. Returns the categories added.
    ///
    /// # Errors
    /// On database errors. A failed AI call is logged and adds nothing.
    pub async fn discover(
        db: &DatabaseConnection,
        ai: &Ai,
        topic: &topics::Model,
    ) -> ModelResult<Vec<Self>> {
        let all = Self::all_for(db, topic.id).await?;
        let active: Vec<&Self> = all.iter().filter(|c| c.active).collect();
        let since = all.iter().map(|c| c.created_at).max();

        let mut others = summaries::Entity::find()
            .select_only()
            .column(summaries::Column::Theme)
            .filter(summaries::Column::TopicId.eq(topic.id))
            .filter(summaries::Column::Category.eq(OTHER))
            .filter(summaries::Column::Theme.ne(""));
        let mut saved = summaries::Entity::find().filter(summaries::Column::TopicId.eq(topic.id));
        if let Some(since) = since {
            others = others.filter(summaries::Column::CreatedAt.gt(since));
            saved = saved.filter(summaries::Column::CreatedAt.gt(since));
        }
        let themes: Vec<String> = others
            .order_by_desc(summaries::Column::CreatedAt)
            .limit(MAX_THEMES)
            .into_tuple()
            .all(db)
            .await?;
        let saved_since = saved.count(db).await?;
        if !proposal_due(!active.is_empty(), themes.len(), saved_since) {
            return Ok(vec![]);
        }

        let existing: Vec<CategoryChoice> =
            active.iter().map(|c| CategoryChoice::from(*c)).collect();
        let max = if existing.is_empty() {
            FIRST_SET
        } else {
            LATER_SET
        };
        let rule = prompts::Model::current(db, topic.id, &topic.name)
            .await?
            .get(prompts::CATEGORY_RULE);
        let proposed =
            match classifier::propose_categories(ai, &topic.name, &rule, &existing, &themes, max)
                .await
            {
                Ok(p) => p,
                Err(err) => {
                    tracing::warn!(topic_id = topic.id, error = %err, "category proposal failed");
                    let outcome = Err(err.to_string());
                    let key = topic_key(CATEGORIES, topic.id);
                    task_statuses::Model::note(db, &key, &outcome).await;
                    return Ok(vec![]);
                }
            };
        let mut added = Vec::new();
        for p in proposed {
            if all
                .iter()
                .any(|c| c.name.eq_ignore_ascii_case(p.name.trim()))
            {
                continue;
            }
            let params = CategoryParams {
                name: p.name,
                definition: p.definition,
            };
            match Self::add(db, topic.id, &params, ORIGIN_AUTO).await {
                Ok(c) => added.push(c),
                Err(ModelError::Message(msg)) => {
                    tracing::warn!(topic_id = topic.id, %msg, "skipped a proposed category");
                }
                Err(err) => return Err(err),
            }
        }
        let outcome = Ok((format!("Added {} categories", added.len()), None));
        task_statuses::Model::note(db, &topic_key(CATEGORIES, topic.id), &outcome).await;
        if !added.is_empty() {
            let names: Vec<&str> = added.iter().map(|c| c.name.as_str()).collect();
            tracing::info!(topic_id = topic.id, added = ?names, "categories added from themes");
        }
        Ok(added)
    }
}

#[cfg(test)]
mod tests {
    use super::{proposal_due, slug};

    #[test]
    fn proposes_only_when_enough_lands_in_other() {
        assert!(!proposal_due(false, 19, 19), "too few themes");
        assert!(proposal_due(false, 20, 20), "first set");
        assert!(!proposal_due(true, 20, 200), "10% in other is fine");
        assert!(proposal_due(true, 30, 200), "15% in other");
    }

    #[test]
    fn makes_stable_keys() {
        assert_eq!(slug("Too many settings!"), "too_many_settings");
        assert_eq!(
            slug("  Moving off spreadsheets  "),
            "moving_off_spreadsheets"
        );
        assert_eq!(slug("???"), "category");
    }
}
