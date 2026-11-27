//! Typed view of the `settings:` block in `config/<env>.yaml`.
//!
//! Every secret arrives here through `get_env` interpolation in the config
//! file; nothing in the app reads the environment directly.

use loco_rs::prelude::*;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct Settings {
    pub reddit: RedditSettings,
    pub anthropic: AnthropicSettings,
    pub access: AccessSettings,
    #[serde(default)]
    pub privacy: PrivacySettings,
    #[serde(default)]
    pub subreddits: Vec<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    /// Listing pages (100 items each) to walk back per subreddit and kind
    /// before stopping, when no already-seen item is reached sooner.
    #[serde(default = "default_max_pages")]
    pub max_pages: u32,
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
}

#[derive(Debug, Clone, Deserialize)]
pub struct AnthropicSettings {
    #[serde(default)]
    pub api_key: String,
    #[serde(default = "default_model")]
    pub model: String,
    #[serde(default = "default_effort")]
    pub effort: String,
    /// What ProjectHQ is, in a few sentences. The classifier uses it to write
    /// the suggested reply angle.
    pub product_pitch: String,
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

const fn default_max_pages() -> u32 {
    3
}

fn default_model() -> String {
    "claude-haiku-5-5".to_string()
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
