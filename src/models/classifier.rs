//! Summarises a post or comment for one topic with the Claude Messages API,
//! and proposes new categories from summaries' themes.
//!
//! There is no official Anthropic SDK for Rust, so this calls the HTTP API
//! directly and constrains the reply with structured outputs
//! (`output_config.format`), which guarantees JSON matching the schema.
//!
//! The post text is sent to the API for classification and then discarded;
//! only the scrubbed, anonymous summary of the content is kept.

use std::time::Duration;

use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::{
    privacy::{scrub, scrub_opt},
    prompts::{self, PromptSet},
    settings::AnthropicSettings,
    sources::{ItemKind, SourceItem},
    topic_categories::{NOT_RELEVANT, OTHER},
};

const MESSAGES_URL: &str = "https://api.anthropic.com/v1/messages";
const API_VERSION: &str = "2026-10-21";
/// Room for adaptive thinking plus the JSON answer.
const MAX_TOKENS: u32 = 4096;
/// Long posts are rare; cap what is sent so one wall of text cannot run up cost.
const MAX_BODY_CHARS: usize = 12_000;
/// Themes are short; anything longer is cut.
const MAX_THEME_CHARS: usize = 80;

/// The kind of organisation the content is about, as a market segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Segment {
    Agency,
    Freelance,
    SmallCompany,
    Other,
    Unknown,
}

impl Segment {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Agency => "agency",
            Self::Freelance => "freelance",
            Self::SmallCompany => "small_company",
            Self::Other => "other",
            Self::Unknown => "unknown",
        }
    }
}

/// Team size as a broad band, never an exact number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TeamSize {
    #[serde(rename = "solo")]
    Solo,
    #[serde(rename = "2-10")]
    Small,
    #[serde(rename = "11-50")]
    Medium,
    #[serde(rename = "51+")]
    Large,
    #[serde(rename = "unknown")]
    Unknown,
}

impl TeamSize {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Solo => "solo",
            Self::Small => "2-10",
            Self::Medium => "11-50",
            Self::Large => "51+",
            Self::Unknown => "unknown",
        }
    }
}

/// One of a topic's categories, as the classifier sees it.
#[derive(Debug, Clone)]
pub struct CategoryChoice {
    pub key: String,
    pub name: String,
    pub definition: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Classification {
    /// A category key of the topic, [`OTHER`] or [`NOT_RELEVANT`].
    pub category: String,
    pub theme: String,
    pub current_tool: Option<String>,
    pub pain_points: Vec<String>,
    pub segment: Segment,
    pub team_size: TeamSize,
    pub relevance: i64,
    pub summary: String,
}

impl Classification {
    #[must_use]
    pub fn is_relevant(&self) -> bool {
        self.category != NOT_RELEVANT
    }

    /// Clamps the relevance, keeps the category to the allowed keys and
    /// scrubs the text, so stored data is tidy and anonymous even when the
    /// model is sloppy at the edges.
    #[must_use]
    pub fn normalized(mut self, allowed: &[String]) -> Self {
        if self.category != NOT_RELEVANT && !allowed.contains(&self.category) {
            self.category = OTHER.to_string();
        }
        self.scrubbed()
    }

    /// Clamps the relevance and scrubs every text field. Run again just
    /// before saving, so nothing unscrubbed is ever stored.
    #[must_use]
    pub fn scrubbed(mut self) -> Self {
        self.relevance = self.relevance.clamp(1, 10);
        self.theme = scrub(self.theme.trim())
            .chars()
            .take(MAX_THEME_CHARS)
            .collect::<String>()
            .trim()
            .to_string();
        self.current_tool =
            scrub_opt(self.current_tool.as_deref()).filter(|v| !v.eq_ignore_ascii_case("null"));
        self.pain_points = self
            .pain_points
            .iter()
            .filter_map(|p| scrub_opt(Some(p)))
            .take(5)
            .collect();
        self.summary = scrub(self.summary.trim());
        self
    }
}

#[derive(Debug)]
pub enum ClassifyError {
    /// The model declined to answer. Not worth retrying with the same input.
    Refused(Option<String>),
    /// A transient or configuration failure. Safe to retry on a later run.
    Failed(String),
}

impl std::fmt::Display for ClassifyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(category) => write!(
                f,
                "model declined to classify (category: {})",
                category.as_deref().unwrap_or("unknown")
            ),
            Self::Failed(msg) => f.write_str(msg),
        }
    }
}

/// The category keys the classifier may answer with.
fn category_keys(categories: &[CategoryChoice]) -> Vec<String> {
    categories
        .iter()
        .map(|c| c.key.clone())
        .chain([OTHER.to_string(), NOT_RELEVANT.to_string()])
        .collect()
}

fn category_description(p: &PromptSet, categories: &[CategoryChoice]) -> String {
    use std::fmt::Write as _;
    let mut text = p.field("category");
    for c in categories {
        let _ = write!(text, "\n{}: {} — {}", c.key, c.name, c.definition);
    }
    let _ = write!(
        text,
        "\n{OTHER}: about the topic, but none of the categories above fits.\n{NOT_RELEVANT}: not about the topic."
    );
    text
}

/// The JSON schema the reply must match, with each field described by its
/// prompt. Structured outputs do not support numeric bounds, so the 1-10
/// range is stated in the relevance prompt and enforced in
/// [`Classification::normalized`].
#[must_use]
pub fn schema(p: &PromptSet, categories: &[CategoryChoice]) -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": prompts::FIELDS,
        "properties": {
            "category": {
                "type": "string",
                "enum": category_keys(categories),
                "description": category_description(p, categories)
            },
            "theme": {
                "type": "string",
                "description": p.field("theme")
            },
            "current_tool": {
                "anyOf": [{"type": "string"}, {"type": "null"}],
                "description": p.field("current_tool")
            },
            "pain_points": {
                "type": "array",
                "items": {"type": "string"},
                "description": p.field("pain_points")
            },
            "segment": {
                "type": "string",
                "enum": ["agency", "freelance", "small_company", "other", "unknown"],
                "description": p.field("segment")
            },
            "team_size": {
                "type": "string",
                "enum": ["solo", "2-10", "11-50", "51+", "unknown"],
                "description": p.field("team_size")
            },
            "relevance": {
                "type": "integer",
                "description": p.field("relevance")
            },
            "summary": {
                "type": "string",
                "description": p.field("summary")
            }
        }
    })
}

fn user_message(item: &SourceItem, p: &PromptSet) -> String {
    let mut body = item.body.clone();
    if body.chars().count() > MAX_BODY_CHARS {
        body = body.chars().take(MAX_BODY_CHARS).collect::<String>() + " […truncated]";
    }
    let title_label = match item.kind {
        ItemKind::Post => "Post title",
        ItemKind::Comment => "Thread title (this is a comment in that thread)",
    };
    let intro = p
        .get(prompts::ITEM_MESSAGE)
        .replace("{kind}", item.kind.as_str())
        .replace("{community}", &item.community_label())
        .replace("{source}", item.source_label());
    format!(
        "{intro}\n\n<item>\n{title_label}: {title}\n\n{body}\n</item>",
        title = item.title.as_deref().unwrap_or("(none)"),
    )
}

/// The JSON text of a structured-output reply.
fn answer_text(body: &Value) -> std::result::Result<&str, ClassifyError> {
    match body.get("stop_reason").and_then(Value::as_str) {
        Some("refusal") => {
            let category = body
                .pointer("/stop_details/category")
                .and_then(Value::as_str)
                .map(str::to_string);
            return Err(ClassifyError::Refused(category));
        }
        Some("max_tokens") => {
            return Err(ClassifyError::Failed(
                "Claude hit max_tokens before finishing".to_string(),
            ))
        }
        _ => {}
    }
    // Thinking blocks may come first; the answer is the text block.
    body.get("content")
        .and_then(Value::as_array)
        .and_then(|blocks| {
            blocks
                .iter()
                .find(|b| b.get("type").and_then(Value::as_str) == Some("text"))
        })
        .and_then(|b| b.get("text"))
        .and_then(Value::as_str)
        .ok_or_else(|| ClassifyError::Failed("Claude returned no text block".to_string()))
}

/// Pulls the classification out of a Messages API response body.
///
/// # Errors
/// When the model refused, ran out of tokens, or returned no parsable JSON.
pub fn parse_response(
    body: &Value,
    allowed: &[String],
) -> std::result::Result<Classification, ClassifyError> {
    let text = answer_text(body)?;
    serde_json::from_str::<Classification>(text)
        .map(|c| c.normalized(allowed))
        .map_err(|e| ClassifyError::Failed(format!("classifier returned invalid JSON: {e}")))
}

/// A Messages API client that asks for JSON matching a schema.
#[derive(Clone)]
pub struct Claude {
    http: reqwest::Client,
    settings: AnthropicSettings,
}

impl Claude {
    /// # Errors
    /// When the API key is not configured or the HTTP client cannot be built.
    pub fn new(settings: &AnthropicSettings) -> Result<Self> {
        if settings.api_key.is_empty() {
            return Err(Error::Message(
                "Anthropic is not configured: set ANTHROPIC_API_KEY".to_string(),
            ));
        }
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(120))
            .build()
            .map_err(|e| Error::Message(format!("could not build HTTP client: {e}")))?;
        Ok(Self {
            http,
            settings: settings.clone(),
        })
    }

    /// Sends one request and returns the raw response body.
    ///
    /// # Errors
    /// [`ClassifyError::Failed`] for network and API failures.
    pub async fn structured(
        &self,
        system: &str,
        user: &str,
        schema: Value,
    ) -> std::result::Result<Value, ClassifyError> {
        let res = self
            .http
            .post(MESSAGES_URL)
            .header("x-api-key", &self.settings.api_key)
            .header("anthropic-version", API_VERSION)
            .json(&json!({
                "model": self.settings.model,
                "max_tokens": MAX_TOKENS,
                "system": system,
                "output_config": {
                    "effort": self.settings.effort,
                    "format": {"type": "json_schema", "schema": schema}
                },
                "messages": [{"role": "user", "content": user}]
            }))
            .send()
            .await
            .map_err(|e| ClassifyError::Failed(format!("Claude API request failed: {e}")))?;
        let status = res.status();
        let body: Value = res
            .json()
            .await
            .map_err(|e| ClassifyError::Failed(format!("Claude API returned non-JSON: {e}")))?;
        if !status.is_success() {
            let message = body
                .pointer("/error/message")
                .and_then(Value::as_str)
                .unwrap_or("no message");
            return Err(ClassifyError::Failed(format!(
                "Claude API returned {status}: {message}"
            )));
        }
        Ok(body)
    }
}

/// Summarises items for one topic.
pub struct Classifier {
    claude: Claude,
    prompts: PromptSet,
    categories: Vec<CategoryChoice>,
    allowed: Vec<String>,
}

impl Classifier {
    #[must_use]
    pub fn new(claude: Claude, prompts: PromptSet, categories: Vec<CategoryChoice>) -> Self {
        let allowed = categories.iter().map(|c| c.key.clone()).collect();
        Self {
            claude,
            prompts,
            categories,
            allowed,
        }
    }

    /// # Errors
    /// [`ClassifyError::Refused`] when the model declines, otherwise
    /// [`ClassifyError::Failed`] for network, API or parsing failures.
    pub async fn classify(
        &self,
        item: &SourceItem,
    ) -> std::result::Result<Classification, ClassifyError> {
        let body = self
            .claude
            .structured(
                &self.prompts.get(prompts::INSTRUCTIONS),
                &user_message(item, &self.prompts),
                schema(&self.prompts, &self.categories),
            )
            .await?;
        parse_response(&body, &self.allowed)
    }
}

/// A category Claude proposes from themes.
#[derive(Debug, Clone, Deserialize)]
pub struct ProposedCategory {
    pub name: String,
    pub definition: String,
}

#[derive(Debug, Deserialize)]
struct Proposal {
    categories: Vec<ProposedCategory>,
}

const PROPOSAL_SYSTEM: &str = "\
You organise market research. You are given the themes of summaries of public \
posts about one research topic, and the categories already in use. Propose new \
categories that group the themes which no existing category covers. Each new \
category must be clearly different from the existing ones and from each other, \
and should cover several of the themes, not just one. Propose none if the themes \
are already covered or too scattered to group.

Names: 2 to 4 words, plain language. Definitions: one sentence saying what \
content belongs in the category. Never include names of people, companies, \
handles, links or quotes.";

/// Asks Claude for up to `max` new categories that group `themes`.
///
/// # Errors
/// [`ClassifyError`] for refusals, network, API or parsing failures.
pub async fn propose_categories(
    claude: &Claude,
    topic: &str,
    existing: &[CategoryChoice],
    themes: &[String],
    max: usize,
) -> std::result::Result<Vec<ProposedCategory>, ClassifyError> {
    let existing_text = if existing.is_empty() {
        "(none yet)".to_string()
    } else {
        existing
            .iter()
            .map(|c| format!("- {}: {}", c.name, c.definition))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let themes_text = themes
        .iter()
        .map(|t| format!("- {t}"))
        .collect::<Vec<_>>()
        .join("\n");
    let user = format!(
        "Research topic: {topic}\n\nCategories in use:\n{existing_text}\n\n\
         Themes that fit none of them ({n}):\n{themes_text}\n\n\
         Propose at most {max} new categories.",
        n = themes.len()
    );
    let schema = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["categories"],
        "properties": {
            "categories": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["name", "definition"],
                    "properties": {
                        "name": {"type": "string"},
                        "definition": {"type": "string"}
                    }
                }
            }
        }
    });
    let body = claude.structured(PROPOSAL_SYSTEM, &user, schema).await?;
    let text = answer_text(&body)?;
    let proposal: Proposal = serde_json::from_str(text)
        .map_err(|e| ClassifyError::Failed(format!("proposal was not valid JSON: {e}")))?;
    Ok(proposal
        .categories
        .into_iter()
        .map(|c| ProposedCategory {
            name: scrub(c.name.trim()),
            definition: scrub(c.definition.trim()),
        })
        .filter(|c| !c.name.is_empty() && !c.definition.is_empty())
        .take(max)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(text: &str) -> Value {
        json!({
            "stop_reason": "end_turn",
            "content": [
                {"type": "thinking", "thinking": ""},
                {"type": "text", "text": text}
            ]
        })
    }

    fn cats() -> Vec<CategoryChoice> {
        vec![CategoryChoice {
            key: "too_complex".to_string(),
            name: "Too complex".to_string(),
            definition: "A tool is too complicated.".to_string(),
        }]
    }

    #[test]
    fn parses_and_normalizes() {
        let text = json!({
            "category": "too_complex", "theme": "  too many views for a small team ",
            "current_tool": " ClickUp ", "pain_points": ["too many views", " "],
            "segment": "agency", "team_size": "2-10", "relevance": 14,
            "summary": "s"
        })
        .to_string();
        let c = parse_response(&answer(&text), &["too_complex".to_string()]).expect("parses");
        assert_eq!(c.category, "too_complex");
        assert_eq!(c.theme, "too many views for a small team");
        assert_eq!(c.current_tool.as_deref(), Some("ClickUp"));
        assert_eq!(c.pain_points, vec!["too many views".to_string()]);
        assert_eq!(c.segment, Segment::Agency);
        assert_eq!(c.team_size, TeamSize::Small);
        assert_eq!(c.relevance, 10);
        assert!(c.is_relevant());
    }

    #[test]
    fn unknown_categories_become_other() {
        let text = json!({
            "category": "made_up", "theme": "t", "current_tool": null, "pain_points": [],
            "segment": "unknown", "team_size": "unknown", "relevance": 5, "summary": "s"
        })
        .to_string();
        let c = parse_response(&answer(&text), &["too_complex".to_string()]).unwrap();
        assert_eq!(c.category, OTHER);
    }

    #[test]
    fn reports_refusal() {
        let body = json!({"stop_reason": "refusal", "stop_details": {"category": "general_harms"}, "content": []});
        assert!(matches!(
            parse_response(&body, &[]),
            Err(ClassifyError::Refused(Some(c))) if c == "general_harms"
        ));
    }

    #[test]
    fn rejects_truncated_output() {
        let body = json!({"stop_reason": "max_tokens", "content": []});
        assert!(matches!(
            parse_response(&body, &[]),
            Err(ClassifyError::Failed(_))
        ));
    }

    #[test]
    fn schema_lists_the_topics_categories() {
        let s = schema(&PromptSet::default(), &cats());
        let required = s["required"].as_array().unwrap().len();
        let props = s["properties"].as_object().unwrap().len();
        assert_eq!(required, props);
        assert_eq!(s["additionalProperties"], json!(false));
        assert_eq!(
            s["properties"]["category"]["enum"],
            json!(["too_complex", "other", "not_relevant"])
        );
        let description = s["properties"]["category"]["description"].as_str().unwrap();
        assert!(description.contains("too_complex: Too complex — A tool is too complicated."));
    }

    #[test]
    fn uses_saved_prompts() {
        let set = PromptSet::with(
            "PM tools",
            std::collections::HashMap::from([
                (prompts::field_key("summary"), "One sentence.".to_string()),
                (
                    prompts::ITEM_MESSAGE.to_string(),
                    "Read this {kind} from {source}/{community}.".to_string(),
                ),
            ]),
        );
        assert_eq!(
            schema(&set, &[])["properties"]["summary"]["description"],
            "One sentence."
        );
        let item = SourceItem {
            source: "reddit",
            id: "t3_x".to_string(),
            kind: ItemKind::Post,
            community: "agency".to_string(),
            title: None,
            body: "text".to_string(),
            posted_at: chrono::Utc::now(),
            noise: false,
        };
        assert!(
            user_message(&item, &set).starts_with("Read this post from Reddit/r/agency.\n\n<item>")
        );
    }
}
