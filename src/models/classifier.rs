//! Summarises a Reddit post or comment for market research with the Claude
//! Messages API.
//!
//! There is no official Anthropic SDK for Rust, so this calls the HTTP API
//! directly and constrains the reply with structured outputs
//! (`output_config.format`), which guarantees JSON matching [`schema`].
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
};

const MESSAGES_URL: &str = "https://api.anthropic.com/v1/messages";
const API_VERSION: &str = "2026-10-21";
/// Room for adaptive thinking plus the JSON answer.
const MAX_TOKENS: u32 = 4096;
/// Long posts are rare; cap what is sent so one wall of text cannot run up cost.
const MAX_BODY_CHARS: usize = 12_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    TooComplex,
    NoTool,
    NotRelevant,
}

impl Category {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TooComplex => "too_complex",
            Self::NoTool => "no_tool",
            Self::NotRelevant => "not_relevant",
        }
    }
}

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Classification {
    pub category: Category,
    pub current_tool: Option<String>,
    pub pain_points: Vec<String>,
    pub segment: Segment,
    pub team_size: TeamSize,
    pub relevance: i64,
    pub summary: String,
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

pub struct Classifier {
    http: reqwest::Client,
    settings: AnthropicSettings,
    prompts: PromptSet,
}

/// The JSON schema the reply must match, with each field described by its
/// prompt. Structured outputs do not support numeric bounds, so the 1-10
/// range is stated in the relevance prompt and enforced in
/// [`Classification::normalized`].
#[must_use]
pub fn schema(p: &PromptSet) -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": prompts::FIELDS,
        "properties": {
            "category": {
                "type": "string",
                "enum": ["too_complex", "no_tool", "not_relevant"],
                "description": p.field("category")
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

impl Classification {
    /// Clamps the relevance and scrubs the text, so stored data is tidy and
    /// anonymous even when the model is sloppy at the edges.
    #[must_use]
    pub fn normalized(mut self) -> Self {
        self.relevance = self.relevance.clamp(1, 10);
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

/// Pulls the classification out of a Messages API response body.
///
/// # Errors
/// When the model refused, ran out of tokens, or returned no parsable JSON.
pub fn parse_response(body: &Value) -> std::result::Result<Classification, ClassifyError> {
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
                "classifier hit max_tokens before finishing".to_string(),
            ))
        }
        _ => {}
    }
    // Thinking blocks may come first; the answer is the text block.
    let text = body
        .get("content")
        .and_then(Value::as_array)
        .and_then(|blocks| {
            blocks
                .iter()
                .find(|b| b.get("type").and_then(Value::as_str) == Some("text"))
        })
        .and_then(|b| b.get("text"))
        .and_then(Value::as_str)
        .ok_or_else(|| ClassifyError::Failed("classifier returned no text block".to_string()))?;
    serde_json::from_str::<Classification>(text)
        .map(Classification::normalized)
        .map_err(|e| ClassifyError::Failed(format!("classifier returned invalid JSON: {e}")))
}

impl Classifier {
    /// # Errors
    /// When the API key is not configured or the HTTP client cannot be built.
    pub fn new(settings: &AnthropicSettings, prompts: PromptSet) -> Result<Self> {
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
            prompts,
        })
    }

    fn request_body(&self, item: &SourceItem) -> Value {
        json!({
            "model": self.settings.model,
            "max_tokens": MAX_TOKENS,
            "system": self.prompts.get(prompts::INSTRUCTIONS),
            "output_config": {
                "effort": self.settings.effort,
                "format": {"type": "json_schema", "schema": schema(&self.prompts)}
            },
            "messages": [{"role": "user", "content": user_message(item, &self.prompts)}]
        })
    }

    /// # Errors
    /// [`ClassifyError::Refused`] when the model declines, otherwise
    /// [`ClassifyError::Failed`] for network, API or parsing failures.
    pub async fn classify(
        &self,
        item: &SourceItem,
    ) -> std::result::Result<Classification, ClassifyError> {
        let res = self
            .http
            .post(MESSAGES_URL)
            .header("x-api-key", &self.settings.api_key)
            .header("anthropic-version", API_VERSION)
            .json(&self.request_body(item))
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
        parse_response(&body)
    }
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

    #[test]
    fn parses_and_normalizes() {
        let text = json!({
            "category": "too_complex", "current_tool": " ClickUp ", "pain_points": ["too many views", " "],
            "segment": "agency", "team_size": "2-10", "relevance": 14,
            "summary": "s"
        })
        .to_string();
        let c = parse_response(&answer(&text)).expect("parses");
        assert_eq!(c.category, Category::TooComplex);
        assert_eq!(c.current_tool.as_deref(), Some("ClickUp"));
        assert_eq!(c.pain_points, vec!["too many views".to_string()]);
        assert_eq!(c.segment, Segment::Agency);
        assert_eq!(c.team_size, TeamSize::Small);
        assert_eq!(c.relevance, 10);
    }

    #[test]
    fn reports_refusal() {
        let body = json!({"stop_reason": "refusal", "stop_details": {"category": "general_harms"}, "content": []});
        assert!(matches!(
            parse_response(&body),
            Err(ClassifyError::Refused(Some(c))) if c == "general_harms"
        ));
    }

    #[test]
    fn rejects_truncated_output() {
        let body = json!({"stop_reason": "max_tokens", "content": []});
        assert!(matches!(
            parse_response(&body),
            Err(ClassifyError::Failed(_))
        ));
    }

    #[test]
    fn schema_requires_every_field() {
        let s = schema(&PromptSet::default());
        let required = s["required"].as_array().unwrap().len();
        let props = s["properties"].as_object().unwrap().len();
        assert_eq!(required, props);
        assert_eq!(s["additionalProperties"], json!(false));
    }

    #[test]
    fn uses_saved_prompts() {
        let set = PromptSet::with(std::collections::HashMap::from([
            (prompts::field_key("summary"), "One sentence.".to_string()),
            (
                prompts::ITEM_MESSAGE.to_string(),
                "Read this {kind} from {source}/{community}.".to_string(),
            ),
        ]));
        assert_eq!(
            schema(&set)["properties"]["summary"]["description"],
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
