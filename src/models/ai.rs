//! The AI service that summarises items and proposes categories: OpenAI,
//! Gemini or Claude, picked by `settings.ai_provider`.
//!
//! Each is called over its HTTP API and constrained to a JSON schema. Nothing
//! is stored with OpenAI (`store: false`). Keys travel in headers, never in
//! URLs, so a logged request error cannot contain one.

use std::time::Duration;

use loco_rs::prelude::*;
use serde_json::{json, Value};

use super::{
    classifier::ClassifyError,
    settings::{AiSettings, Settings},
};

const OPENAI_URL: &str = "https://api.openai.com/v1/responses";
const GEMINI_BASE: &str = "https://generativelanguage.googleapis.com/v1beta/models";
const ANTHROPIC_URL: &str = "https://api.anthropic.com/v1/messages";
const ANTHROPIC_VERSION: &str = "2026-10-21";
/// Room for the model's reasoning plus the JSON answer.
const MAX_TOKENS: u32 = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    OpenAi,
    Gemini,
    Anthropic,
}

impl Provider {
    /// Reads `AI_PROVIDER`. Empty means OpenAI.
    ///
    /// # Errors
    /// When the name is not one of the three.
    pub fn parse(name: &str) -> Result<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "" | "openai" => Ok(Self::OpenAi),
            "gemini" => Ok(Self::Gemini),
            "anthropic" => Ok(Self::Anthropic),
            other => Err(Error::Message(format!(
                "unknown AI_PROVIDER `{other}`: use openai, gemini or anthropic"
            ))),
        }
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::OpenAi => "OpenAI",
            Self::Gemini => "Gemini",
            Self::Anthropic => "Claude",
        }
    }

    const fn key_variable(self) -> &'static str {
        match self {
            Self::OpenAi => "OPENAI_API_KEY",
            Self::Gemini => "GEMINI_API_KEY",
            Self::Anthropic => "ANTHROPIC_API_KEY",
        }
    }

    const fn default_model(self) -> &'static str {
        match self {
            Self::OpenAi => "gpt-5.2",
            Self::Gemini => "gemini-3.8-flash",
            Self::Anthropic => "claude-haiku-5-5",
        }
    }
}

/// A client for the chosen service that asks for JSON matching a schema.
#[derive(Clone)]
pub struct Ai {
    http: reqwest::Client,
    provider: Provider,
    api_key: String,
    model: String,
    effort: String,
}

impl Ai {
    /// # Errors
    /// When the provider is unknown, its key is not set, or the HTTP client
    /// cannot be built.
    pub fn new(settings: &Settings) -> Result<Self> {
        let provider = Provider::parse(&settings.ai_provider)?;
        let AiSettings {
            api_key,
            model,
            effort,
        } = match provider {
            Provider::OpenAi => settings.openai.clone(),
            Provider::Gemini => settings.gemini.clone(),
            Provider::Anthropic => settings.anthropic.clone(),
        };
        if api_key.trim().is_empty() {
            return Err(Error::Message(format!(
                "{} is not configured: set {}",
                provider.name(),
                provider.key_variable()
            )));
        }
        let model = match model.trim() {
            "" => provider.default_model().to_string(),
            m => m.to_string(),
        };
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(120))
            .build()
            .map_err(|e| Error::Message(format!("could not build HTTP client: {e}")))?;
        Ok(Self {
            http,
            provider,
            api_key: api_key.trim().to_string(),
            model,
            effort,
        })
    }

    #[must_use]
    pub const fn provider(&self) -> Provider {
        self.provider
    }

    #[must_use]
    pub fn model(&self) -> &str {
        &self.model
    }

    /// Sends one request and returns the JSON text of the answer.
    ///
    /// # Errors
    /// [`ClassifyError::Refused`] when the model declines, otherwise
    /// [`ClassifyError::Failed`] for network and API failures.
    pub async fn structured(
        &self,
        system: &str,
        user: &str,
        schema: &Value,
    ) -> std::result::Result<String, ClassifyError> {
        let name = self.provider.name();
        let payload = request_body(
            self.provider,
            &self.model,
            &self.effort,
            system,
            user,
            schema,
        );
        let req = match self.provider {
            Provider::OpenAi => self.http.post(OPENAI_URL).bearer_auth(&self.api_key),
            Provider::Gemini => self
                .http
                .post(format!("{GEMINI_BASE}/{}:generateContent", self.model))
                .header("x-goog-api-key", &self.api_key),
            Provider::Anthropic => self
                .http
                .post(ANTHROPIC_URL)
                .header("x-api-key", &self.api_key)
                .header("anthropic-version", ANTHROPIC_VERSION),
        };
        let res = req
            .json(&payload)
            .send()
            .await
            .map_err(|e| ClassifyError::Failed(format!("{name} request failed: {e}")))?;
        let status = res.status();
        let body: Value = res
            .json()
            .await
            .map_err(|e| ClassifyError::Failed(format!("{name} returned non-JSON: {e}")))?;
        if !status.is_success() {
            let message = body
                .pointer("/error/message")
                .and_then(Value::as_str)
                .unwrap_or("no message");
            return Err(ClassifyError::Failed(format!(
                "{name} returned {status}: {message}"
            )));
        }
        answer_text(self.provider, &body)
    }
}

fn request_body(
    provider: Provider,
    model: &str,
    effort: &str,
    system: &str,
    user: &str,
    schema: &Value,
) -> Value {
    match provider {
        Provider::OpenAi => json!({
            "model": model,
            "instructions": system,
            "input": user,
            "max_output_tokens": MAX_TOKENS,
            "reasoning": {"effort": effort},
            "store": false,
            "text": {"format": {
                "type": "json_schema",
                "name": "answer",
                "strict": true,
                "schema": schema
            }}
        }),
        Provider::Gemini => json!({
            "systemInstruction": {"parts": [{"text": system}]},
            "contents": [{"role": "user", "parts": [{"text": user}]}],
            "generationConfig": {
                "maxOutputTokens": MAX_TOKENS,
                "responseMimeType": "application/json",
                "responseJsonSchema": schema,
                "thinkingConfig": {"thinkingLevel": effort.to_ascii_uppercase()}
            }
        }),
        Provider::Anthropic => json!({
            "model": model,
            "max_tokens": MAX_TOKENS,
            "system": system,
            "output_config": {
                "effort": effort,
                "format": {"type": "json_schema", "schema": schema}
            },
            "messages": [{"role": "user", "content": user}]
        }),
    }
}

/// The JSON text of a successful reply.
fn answer_text(provider: Provider, body: &Value) -> std::result::Result<String, ClassifyError> {
    match provider {
        Provider::OpenAi => openai_text(body),
        Provider::Gemini => gemini_text(body),
        Provider::Anthropic => anthropic_text(body),
    }
}

fn str_at<'a>(v: &'a Value, pointer: &str) -> Option<&'a str> {
    v.pointer(pointer).and_then(Value::as_str)
}

fn list_at<'a>(v: &'a Value, pointer: &str) -> impl Iterator<Item = &'a Value> {
    v.pointer(pointer)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

fn non_empty(text: String, name: &str) -> std::result::Result<String, ClassifyError> {
    if text.is_empty() {
        return Err(ClassifyError::Failed(format!("{name} returned no text")));
    }
    Ok(text)
}

fn openai_text(body: &Value) -> std::result::Result<String, ClassifyError> {
    let reason = str_at(body, "/incomplete_details/reason");
    match (str_at(body, "/status"), reason) {
        (_, Some("content_filter")) => {
            return Err(ClassifyError::Refused(Some("content_filter".to_string())))
        }
        (Some("completed"), _) => {}
        (status, reason) => {
            return Err(ClassifyError::Failed(format!(
                "OpenAI did not finish: {} ({})",
                status.unwrap_or("no status"),
                reason.unwrap_or("no reason")
            )))
        }
    }
    let mut text = String::new();
    for output in list_at(body, "/output").filter(|o| str_at(o, "/type") == Some("message")) {
        for part in list_at(output, "/content") {
            match str_at(part, "/type") {
                Some("refusal") => return Err(ClassifyError::Refused(None)),
                Some("output_text") => text.push_str(str_at(part, "/text").unwrap_or("")),
                _ => {}
            }
        }
    }
    non_empty(text, "OpenAI")
}

fn gemini_text(body: &Value) -> std::result::Result<String, ClassifyError> {
    if let Some(reason) = str_at(body, "/promptFeedback/blockReason") {
        return Err(ClassifyError::Refused(Some(reason.to_string())));
    }
    match str_at(body, "/candidates/0/finishReason") {
        Some("STOP") => {}
        Some(
            reason @ ("SAFETY" | "RECITATION" | "LANGUAGE" | "BLOCKLIST" | "PROHIBITED_CONTENT"
            | "SPII"),
        ) => return Err(ClassifyError::Refused(Some(reason.to_string()))),
        reason => {
            return Err(ClassifyError::Failed(format!(
                "Gemini did not finish: {}",
                reason.unwrap_or("no reason")
            )))
        }
    }
    // Parts marked `thought` are reasoning, not the answer.
    let text: String = list_at(body, "/candidates/0/content/parts")
        .filter(|p| p.get("thought").and_then(Value::as_bool) != Some(true))
        .filter_map(|p| str_at(p, "/text"))
        .collect();
    non_empty(text, "Gemini")
}

fn anthropic_text(body: &Value) -> std::result::Result<String, ClassifyError> {
    match str_at(body, "/stop_reason") {
        Some("refusal") => {
            return Err(ClassifyError::Refused(
                str_at(body, "/stop_details/category").map(str::to_string),
            ))
        }
        Some("max_tokens") => {
            return Err(ClassifyError::Failed(
                "Claude hit max_tokens before finishing".to_string(),
            ))
        }
        _ => {}
    }
    // Thinking blocks may come first; the answer is the text block.
    let text = list_at(body, "/content")
        .find(|b| str_at(b, "/type") == Some("text"))
        .and_then(|b| str_at(b, "/text"))
        .unwrap_or("")
        .to_string();
    non_empty(text, "Claude")
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Provider; 3] = [Provider::OpenAi, Provider::Gemini, Provider::Anthropic];

    fn refused(provider: Provider, body: &Value) -> bool {
        matches!(answer_text(provider, body), Err(ClassifyError::Refused(_)))
    }

    fn failed(provider: Provider, body: &Value) -> bool {
        matches!(answer_text(provider, body), Err(ClassifyError::Failed(_)))
    }

    #[test]
    fn picks_the_provider() {
        assert_eq!(Provider::parse("").unwrap(), Provider::OpenAi);
        assert_eq!(Provider::parse(" Gemini ").unwrap(), Provider::Gemini);
        assert_eq!(Provider::parse("anthropic").unwrap(), Provider::Anthropic);
        assert!(Provider::parse("other").is_err());
    }

    #[test]
    fn sends_the_schema_prompts_and_effort() {
        let schema = json!({"type": "object"});
        let [openai, gemini, anthropic] =
            ALL.map(|p| request_body(p, "m", "low", "sys", "usr", &schema));

        assert_eq!(openai["text"]["format"]["schema"], schema);
        assert_eq!(openai["text"]["format"]["strict"], true);
        assert_eq!(openai["store"], false, "nothing is stored with OpenAI");
        assert_eq!(openai["instructions"], "sys");
        assert_eq!(openai["input"], "usr");
        assert_eq!(openai["reasoning"]["effort"], "low");

        let config = &gemini["generationConfig"];
        assert_eq!(config["responseJsonSchema"], schema);
        assert_eq!(config["thinkingConfig"]["thinkingLevel"], "LOW");
        assert_eq!(gemini["systemInstruction"]["parts"][0]["text"], "sys");
        assert_eq!(gemini["contents"][0]["parts"][0]["text"], "usr");

        assert_eq!(anthropic["output_config"]["format"]["schema"], schema);
        assert_eq!(anthropic["system"], "sys");
        assert_eq!(anthropic["messages"][0]["content"], "usr");
    }

    #[test]
    fn reads_openai_replies() {
        let p = Provider::OpenAi;
        let ok = json!({"status": "completed", "output": [
            {"type": "reasoning", "summary": []},
            {"type": "message", "content": [{"type": "output_text", "text": "{}"}]}
        ]});
        assert_eq!(answer_text(p, &ok).unwrap(), "{}");
        let no = json!({"status": "completed", "output": [
            {"type": "message", "content": [{"type": "refusal", "refusal": "no"}]}
        ]});
        assert!(refused(p, &no));
        let cut =
            json!({"status": "incomplete", "incomplete_details": {"reason": "max_output_tokens"}});
        assert!(failed(p, &cut));
        let filtered =
            json!({"status": "incomplete", "incomplete_details": {"reason": "content_filter"}});
        assert!(refused(p, &filtered));
        assert!(failed(p, &json!({"status": "completed", "output": []})));
    }

    #[test]
    fn reads_gemini_replies() {
        let p = Provider::Gemini;
        let ok = json!({"candidates": [{"finishReason": "STOP", "content": {"parts": [
            {"text": "thinking", "thought": true}, {"text": "{"}, {"text": "}"}
        ]}}]});
        assert_eq!(answer_text(p, &ok).unwrap(), "{}");
        assert!(refused(
            p,
            &json!({"promptFeedback": {"blockReason": "SAFETY"}})
        ));
        assert!(refused(
            p,
            &json!({"candidates": [{"finishReason": "SAFETY"}]})
        ));
        assert!(failed(
            p,
            &json!({"candidates": [{"finishReason": "MAX_TOKENS"}]})
        ));
        assert!(failed(p, &json!({})));
    }

    #[test]
    fn reads_claude_replies() {
        let p = Provider::Anthropic;
        let ok = json!({"stop_reason": "end_turn", "content": [
            {"type": "thinking", "thinking": ""}, {"type": "text", "text": "{}"}
        ]});
        assert_eq!(answer_text(p, &ok).unwrap(), "{}");
        let no = json!({"stop_reason": "refusal", "stop_details": {"category": "general_harms"}, "content": []});
        assert!(matches!(
            answer_text(p, &no),
            Err(ClassifyError::Refused(Some(c))) if c == "general_harms"
        ));
        assert!(failed(
            p,
            &json!({"stop_reason": "max_tokens", "content": []})
        ));
    }
}
