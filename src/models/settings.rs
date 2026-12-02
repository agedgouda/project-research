//! Typed view of the `settings:` block in `config/<env>.yaml`.
//!
//! Every secret arrives here through `get_env` interpolation in the config
//! file; nothing in the app reads the environment directly.

use loco_rs::prelude::*;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct Settings {
    pub reddit: RedditSettings,
    #[serde(default)]
    pub hackernews: HackerNewsSettings,
    #[serde(default)]
    pub bluesky: BlueskySettings,
    #[serde(default)]
    pub github: GitHubSettings,
    #[serde(default)]
    pub feeds: PlainSettings,
    #[serde(default)]
    pub inspections: PlainSettings,
    /// `openai`, `gemini` or `anthropic`. Empty means `openai`.
    #[serde(default)]
    pub ai_provider: String,
    #[serde(default)]
    pub openai: AiSettings,
    #[serde(default)]
    pub gemini: AiSettings,
    #[serde(default)]
    pub anthropic: AiSettings,
    pub access: AccessSettings,
    #[serde(default)]
    pub privacy: PrivacySettings,
    /// Most items any one source sends to the AI per run. The rest wait for
    /// the next run, so a flood of search results cannot run up cost.
    #[serde(default = "default_max_classified")]
    pub max_classified_per_source: u64,
    /// Summaries scored below this relevance (1-10) are not saved.
    #[serde(default = "default_min_relevance")]
    pub min_relevance: i64,
    /// How often the scheduler fetches; the Status page reports when it stops.
    #[serde(default = "default_fetch_interval")]
    pub fetch_interval_minutes: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RedditSettings {
    #[serde(default)]
    pub client_id: String,
    #[serde(default)]
    pub client_secret: String,
    /// Optional. With username + password the app uses the script-app
    /// password grant; without them it uses application-only OAuth.
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    pub user_agent: String,
    /// Listing pages (100 items each) to walk back per subreddit and kind
    /// before stopping, when no already-seen item is reached sooner.
    #[serde(default = "default_reddit_pages")]
    pub max_pages: u32,
}

impl RedditSettings {
    /// Reddit is read only when its credentials are set.
    #[must_use]
    pub fn is_configured(&self) -> bool {
        !self.client_id.is_empty() && !self.client_secret.is_empty()
    }
}

/// Hacker News, through its official API. Needs no credentials.
#[derive(Debug, Clone, Deserialize)]
pub struct HackerNewsSettings {
    #[serde(default)]
    pub enabled: bool,
    /// Pages (100 items each) to walk back from the newest item before
    /// stopping, when no already-seen item is reached sooner.
    #[serde(default = "default_hn_pages")]
    pub max_pages: u32,
    #[serde(default = "default_user_agent")]
    pub user_agent: String,
}

impl Default for HackerNewsSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            max_pages: default_hn_pages(),
            user_agent: default_user_agent(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct AiSettings {
    #[serde(default)]
    pub api_key: String,
    /// Empty means the provider's default model.
    #[serde(default)]
    pub model: String,
    #[serde(default = "default_effort")]
    pub effort: String,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            api_key: String::new(),
            model: String::new(),
            effort: default_effort(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct AccessSettings {
    /// Password for the web pages. Empty means nobody can sign in.
    #[serde(default)]
    pub login_password: String,
    /// Bearer key for `/api/complaints`. Empty means every request is refused.
    #[serde(default)]
    pub api_key: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PrivacySettings {
    /// Key for hashing Reddit item ids (`ID_HASH_KEY`). Changing it makes
    /// already-seen items look new once.
    #[serde(default)]
    pub id_hash_key: String,
}

/// Bluesky, searched by each topic's plain keywords. Uses the public API, or signs in
/// with an app password when `handle` and `app_password` are set.
#[derive(Debug, Clone, Deserialize)]
pub struct BlueskySettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub handle: String,
    #[serde(default)]
    pub app_password: String,
    /// Only posts in this language (ISO 639-1); empty for any.
    #[serde(default = "default_lang")]
    pub lang: String,
    /// Result pages (100 posts each) per keyword per run.
    #[serde(default = "default_search_pages")]
    pub max_pages: u32,
    #[serde(default = "default_user_agent")]
    pub user_agent: String,
}

impl Default for BlueskySettings {
    fn default() -> Self {
        Self {
            enabled: false,
            handle: String::new(),
            app_password: String::new(),
            lang: default_lang(),
            max_pages: default_search_pages(),
            user_agent: default_user_agent(),
        }
    }
}

/// GitHub issues and discussions, searched by each topic's plain keywords across all
/// public repositories. Read only when `token` is set.
#[derive(Debug, Clone, Deserialize)]
pub struct GitHubSettings {
    #[serde(default)]
    pub token: String,
    /// Only items created this many days back (search has no "since last run").
    #[serde(default = "default_lookback_days")]
    pub lookback_days: u32,
    /// Result pages (100 items each) per keyword per run.
    #[serde(default = "default_search_pages")]
    pub max_pages: u32,
    #[serde(default = "default_user_agent")]
    pub user_agent: String,
}

impl Default for GitHubSettings {
    fn default() -> Self {
        Self {
            token: String::new(),
            lookback_days: default_lookback_days(),
            max_pages: default_search_pages(),
            user_agent: default_user_agent(),
        }
    }
}

impl GitHubSettings {
    #[must_use]
    pub fn is_configured(&self) -> bool {
        !self.token.is_empty()
    }
}

/// A source that needs no credentials: feeds and county food inspections.
#[derive(Debug, Clone, Deserialize)]
pub struct PlainSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_user_agent")]
    pub user_agent: String,
}

impl Default for PlainSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            user_agent: default_user_agent(),
        }
    }
}

const fn default_fetch_interval() -> i64 {
    20
}

const fn default_min_relevance() -> i64 {
    4
}

const fn default_max_classified() -> u64 {
    100
}

const fn default_search_pages() -> u32 {
    2
}

const fn default_lookback_days() -> u32 {
    2
}

fn default_lang() -> String {
    "en".to_string()
}

const fn default_reddit_pages() -> u32 {
    3
}

const fn default_hn_pages() -> u32 {
    5
}

fn default_user_agent() -> String {
    "research-project/0.1 (read-only content research)".to_string()
}

fn default_effort() -> String {
    "low".to_string()
}

impl Settings {
    /// # Errors
    /// When `settings:` does not match the schema.
    pub fn from_context(ctx: &AppContext) -> Result<Self> {
        ctx.config.settings::<Self>()
    }
}

/// Compares two secrets without stopping at the first differing byte.
/// An empty `expected` never matches, so an unset secret locks the door
/// instead of opening it.
#[must_use]
pub fn secret_matches(given: &str, expected: &str) -> bool {
    if expected.is_empty() {
        return false;
    }
    let (a, b) = (given.as_bytes(), expected.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::secret_matches;

    #[test]
    fn empty_expected_never_matches() {
        assert!(!secret_matches("", ""));
        assert!(!secret_matches("anything", ""));
    }

    #[test]
    fn compares_exactly() {
        let key = loco_rs::hash::random_string(40);
        assert!(secret_matches(&key, &key));
        assert!(!secret_matches(&key[..39], &key));
        assert!(!secret_matches(&format!("{key}x"), &key));
        let other = loco_rs::hash::random_string(40);
        assert_eq!(secret_matches(&other, &key), other == key);
    }
}
