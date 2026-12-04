use std::net::IpAddr;
use std::str::FromStr;
use std::time::Duration;

use futures_util::future::BoxFuture;
use futures_util::StreamExt;
use reqwest::header::CONTENT_TYPE;
use serde_json::{Value, json};
use thiserror::Error;
use url::Url;

use crate::contracts::response_json_schema;

const DEFAULT_MAX_RESPONSE_BYTES: usize = 1_048_576;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProviderUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProviderRequest {
    pub model_id: String,
    pub system_prompt: String,
    pub user_prompt: String,
    pub max_output_tokens: u32,
    pub json_schema: Value,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProviderResponse {
    pub content: String,
    pub usage: ProviderUsage,
    pub finish_reason: Option<String>,
    pub tool_calls_returned: bool,
    pub provider_reported_model_id: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
pub enum ProviderError {
    #[error("provider configuration is invalid")]
    InvalidConfiguration,
    #[error("provider transport failed")]
    Transport,
    #[error("provider returned HTTP status {0}")]
    HttpStatus(u16),
    #[error("provider response exceeded the configured size limit")]
    ResponseTooLarge,
    #[error("provider response was not valid JSON or lacked required fields")]
    InvalidResponse,
    #[error("provider response attempted tool use, which is disabled")]
    ToolUseBlocked,
}

pub trait ModelProvider: Send + Sync {
    fn provider_id(&self) -> &'static str;

    fn complete<'a>(
        &'a self,
        request: ProviderRequest,
    ) -> BoxFuture<'a, Result<ProviderResponse, ProviderError>>;
}

/// Gemini Developer API adapter using the Interactions API.
/// API keys are accepted at construction and are only sent in x-goog-api-key.
pub struct GeminiProvider {
    api_key: String,
    client: reqwest::Client,
    max_response_bytes: usize,
}

impl GeminiProvider {
    pub fn new(api_key: impl Into<String>, timeout: Duration) -> Result<Self, ProviderError> {
        let api_key = api_key.into();
        if api_key.trim().is_empty() || timeout.is_zero() {
            return Err(ProviderError::InvalidConfiguration);
        }
        let client = reqwest::Client::builder()
            .timeout(timeout)
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| ProviderError::InvalidConfiguration)?;
        Ok(Self {
            api_key,
            client,
            max_response_bytes: DEFAULT_MAX_RESPONSE_BYTES,
        })
    }

    pub fn with_response_limit(mut self, max_response_bytes: usize) -> Result<Self, ProviderError> {
        if max_response_bytes == 0 || max_response_bytes > 16 * 1024 * 1024 {
            return Err(ProviderError::InvalidConfiguration);
        }
        self.max_response_bytes = max_response_bytes;
        Ok(self)
    }
}

impl std::fmt::Debug for GeminiProvider {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("GeminiProvider")
            .field("api_key", &"[REDACTED]")
            .field("max_response_bytes", &self.max_response_bytes)
            .finish_non_exhaustive()
    }
}

impl ModelProvider for GeminiProvider {
    fn provider_id(&self) -> &'static str { "google-gemini" }

    fn complete<'a>(
        &'a self,
        request: ProviderRequest,
    ) -> BoxFuture<'a, Result<ProviderResponse, ProviderError>> {
        Box::pin(async move {
            if !valid_model_id(&request.model_id) || request.model_id.contains('/') {
                return Err(ProviderError::InvalidConfiguration);
            }
            let body = gemini_interaction_body(&request);
            let response = self.client.post("https://generativelanguage.googleapis.com/v1beta/interactions")
                .header("x-goog-api-key", self.api_key.as_str())
                .header(CONTENT_TYPE, "application/json")
                .json(&body)
                .send()
                .await
                .map_err(|_| ProviderError::Transport)?;
            let value = checked_json(response, self.max_response_bytes).await?;
            parse_gemini_interaction_response(value)
        })
    }
}

/// llama.cpp OpenAI-compatible adapter. It deliberately accepts loopback URLs
/// only, preventing an accidental local-model configuration from exfiltrating
/// evidence or turning this adapter into a generic remote HTTP client.
pub struct LlamaCppProvider {
    endpoint: Url,
    client: reqwest::Client,
    max_response_bytes: usize,
}

impl LlamaCppProvider {
    pub fn new(base_url: &str, timeout: Duration) -> Result<Self, ProviderError> {
        if timeout.is_zero() { return Err(ProviderError::InvalidConfiguration); }
        let mut base = Url::parse(base_url).map_err(|_| ProviderError::InvalidConfiguration)?;
        let host = base.host_str().ok_or(ProviderError::InvalidConfiguration)?;
        let is_loopback = host.eq_ignore_ascii_case("localhost")
            || IpAddr::from_str(host).is_ok_and(|address| address.is_loopback());
        if !is_loopback || (base.scheme() != "http" && base.scheme() != "https")
            || !base.username().is_empty() || base.password().is_some()
            || base.query().is_some() || base.fragment().is_some()
        {
            return Err(ProviderError::InvalidConfiguration);
        }
        base.set_path("/");
        let endpoint = base.join("v1/chat/completions")
            .map_err(|_| ProviderError::InvalidConfiguration)?;
        let client = reqwest::Client::builder()
            .timeout(timeout)
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| ProviderError::InvalidConfiguration)?;
        Ok(Self {
            endpoint,
            client,
            max_response_bytes: DEFAULT_MAX_RESPONSE_BYTES,
        })
    }

    pub fn with_response_limit(mut self, max_response_bytes: usize) -> Result<Self, ProviderError> {
        if max_response_bytes == 0 || max_response_bytes > 16 * 1024 * 1024 {
            return Err(ProviderError::InvalidConfiguration);
        }
        self.max_response_bytes = max_response_bytes;
        Ok(self)
    }
}

impl ModelProvider for LlamaCppProvider {
    fn provider_id(&self) -> &'static str { "llama-cpp-local" }

    fn complete<'a>(
        &'a self,
        request: ProviderRequest,
    ) -> BoxFuture<'a, Result<ProviderResponse, ProviderError>> {
        Box::pin(async move {
            if !valid_model_id(&request.model_id) {
                return Err(ProviderError::InvalidConfiguration);
            }
            let body = json!({
                "model": request.model_id,
                "messages": [
                    {"role": "system", "content": request.system_prompt},
                    {"role": "user", "content": request.user_prompt}
                ],
                "temperature": 0.0,
                "max_tokens": request.max_output_tokens,
                "stream": false,
                "response_format": {
                    "type": "json_schema",
                    "json_schema": {
                        "name": "research_analysis",
                        "strict": true,
                        "schema": request.json_schema,
                    }
                }
            });
            let response = self.client.post(self.endpoint.clone())
                .header(CONTENT_TYPE, "application/json")
                .json(&body)
                .send()
                .await
                .map_err(|_| ProviderError::Transport)?;
            let value = checked_json(response, self.max_response_bytes).await?;
            parse_chat_completion_response(value)
        })
    }
}

async fn checked_json(
    response: reqwest::Response,
    max_response_bytes: usize,
) -> Result<Value, ProviderError> {
    let status = response.status();
    if !status.is_success() {
        return Err(ProviderError::HttpStatus(status.as_u16()));
    }
    if response.content_length().is_some_and(|length| length > max_response_bytes as u64) {
        return Err(ProviderError::ResponseTooLarge);
    }
    let mut stream = response.bytes_stream();
    let mut bytes = Vec::with_capacity(8 * 1024);
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| ProviderError::Transport)?;
        if bytes.len().checked_add(chunk.len())
            .is_none_or(|length| length > max_response_bytes)
        {
            return Err(ProviderError::ResponseTooLarge);
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| ProviderError::InvalidResponse)
}


fn gemini_interaction_body(request: &ProviderRequest) -> Value {
    json!({
        "model": request.model_id,
        "input": request.user_prompt,
        "system_instruction": request.system_prompt,
        "store": false,
        "generation_config": {
            "temperature": 0.0,
            "max_output_tokens": request.max_output_tokens
        },
        "response_format": {
            "type": "text",
            "mime_type": "application/json",
            "schema": gemini_compatible_schema(request.json_schema.clone())
        }
    })
}

fn gemini_compatible_schema(mut schema: Value) -> Value {
    fn normalize(value: &mut Value) {
        match value {
            Value::Object(object) => {
                if let Some(constant) = object.remove("const") {
                    object.insert("enum".to_owned(), Value::Array(vec![constant]));
                }
                // Gemini's structured-output schema supports a constrained
                // JSON Schema subset. The Rust parser remains the authority
                // for exact keys, array cardinality and string-length limits.
                object.remove("additionalProperties");
                object.remove("maxItems");
                object.remove("minItems");
                object.remove("maxLength");
                object.remove("minLength");
                for child in object.values_mut() { normalize(child); }
            }
            Value::Array(items) => {
                for child in items { normalize(child); }
            }
            _ => {}
        }
    }
    normalize(&mut schema);
    schema
}

fn parse_gemini_interaction_response(value: Value) -> Result<ProviderResponse, ProviderError> {
    let status = value.get("status").and_then(Value::as_str).unwrap_or_default();
    let steps = value.get("steps").and_then(Value::as_array)
        .ok_or(ProviderError::InvalidResponse)?;
    let mut content = String::new();
    let mut tool_calls_returned = false;
    for step in steps {
        let step_type = step.get("type").and_then(Value::as_str).unwrap_or_default();
        if !matches!(step_type, "model_output" | "thought" | "user_input") {
            tool_calls_returned = true;
        }
        if step_type != "model_output" { continue; }
        let parts = step.get("content").and_then(Value::as_array)
            .ok_or(ProviderError::InvalidResponse)?;
        for part in parts {
            let part_type = part.get("type").and_then(Value::as_str).unwrap_or_default();
            if part_type != "text" {
                tool_calls_returned = true;
            }
            if part_type == "text" {
                if let Some(text) = part.get("text").and_then(Value::as_str) {
                    if !content.is_empty() { content.push('\n'); }
                    content.push_str(text);
                }
            }
        }
    }
    if status != "completed" && !tool_calls_returned {
        return Err(ProviderError::InvalidResponse);
    }
    // An empty model-output set may still be billable. Preserve usage so the
    // coordinator can record the failed analysis cost. A requires_action status
    // with a tool step is returned as metadata and rejected by the coordinator.
    let usage = value.get("usage").ok_or(ProviderError::InvalidResponse)?;
    let input_tokens = usage.get("total_input_tokens").and_then(Value::as_u64)
        .ok_or(ProviderError::InvalidResponse)?;
    let output_tokens = usage.get("total_output_tokens").and_then(Value::as_u64)
        .ok_or(ProviderError::InvalidResponse)?;
    Ok(ProviderResponse {
        content,
        usage: ProviderUsage { input_tokens, output_tokens },
        finish_reason: value.get("finish_reason").and_then(Value::as_str).map(str::to_owned)
            .or_else(|| (status != "completed").then(|| status.to_owned())),
        tool_calls_returned,
        provider_reported_model_id: value.get("model").and_then(Value::as_str).map(str::to_owned),
    })
}

fn parse_chat_completion_response(value: Value) -> Result<ProviderResponse, ProviderError> {
    let choice = value.get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
        .ok_or(ProviderError::InvalidResponse)?;
    let message = choice.get("message").ok_or(ProviderError::InvalidResponse)?;
    let reported_finish_reason = choice.get("finish_reason").and_then(Value::as_str);
    let tool_calls_returned = message.get("tool_calls").and_then(Value::as_array)
        .is_some_and(|calls| !calls.is_empty())
        || message.get("function_call").is_some_and(|call| !call.is_null())
        || matches!(reported_finish_reason, Some("tool_calls" | "function_call"));
    let content = message.get("content").and_then(Value::as_str).unwrap_or_default();
    if !tool_calls_returned && content.is_empty() {
        return Err(ProviderError::InvalidResponse);
    }
    let usage = value.get("usage").ok_or(ProviderError::InvalidResponse)?;
    let input_tokens = usage.get("prompt_tokens").and_then(Value::as_u64)
        .ok_or(ProviderError::InvalidResponse)?;
    let output_tokens = usage.get("completion_tokens").and_then(Value::as_u64)
        .ok_or(ProviderError::InvalidResponse)?;
    Ok(ProviderResponse {
        content: content.to_owned(),
        usage: ProviderUsage { input_tokens, output_tokens },
        finish_reason: reported_finish_reason.map(str::to_owned),
        tool_calls_returned,
        provider_reported_model_id: value.get("model").and_then(Value::as_str).map(str::to_owned),
    })
}

fn valid_model_id(value: &str) -> bool {
    !value.trim().is_empty()
        && value.len() <= 128
        && value.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'/' | b':')
        })
}

#[cfg(test)]
mod tests {
    use super::{LlamaCppProvider, parse_chat_completion_response, parse_gemini_interaction_response};
    use serde_json::json;
    use std::time::Duration;

    #[test]
    fn local_adapter_refuses_remote_and_credential_bearing_urls() {
        assert!(LlamaCppProvider::new("http://127.0.0.1:8080", Duration::from_secs(1)).is_ok());
        assert!(LlamaCppProvider::new("http://localhost:8080", Duration::from_secs(1)).is_ok());
        assert!(LlamaCppProvider::new("https://example.com", Duration::from_secs(1)).is_err());
        assert!(LlamaCppProvider::new("http://user:pass@127.0.0.1:8080", Duration::from_secs(1)).is_err());
    }


    #[test]
    fn gemini_schema_uses_supported_enum_constraints_and_keeps_local_strict_validation() {
        let schema = super::gemini_compatible_schema(crate::response_json_schema());
        assert!(schema["properties"]["schema_version"]["enum"].is_array());
        assert!(schema["properties"]["evidence"]["items"].get("additionalProperties").is_none());
        assert!(schema["properties"]["evidence"].get("maxItems").is_none());
        assert!(schema["properties"]["thesis"].get("maxLength").is_none());
        assert!(crate::response_json_schema()["properties"]["evidence"]["maxItems"].is_some());
        assert!(crate::response_json_schema()["additionalProperties"] == true
            || crate::response_json_schema()["additionalProperties"] == false);
    }



    #[test]
    fn gemini_request_is_stateless_and_declares_no_tools() {
        let request = super::ProviderRequest {
            model_id: "gemini-flash-latest".to_owned(),
            system_prompt: "System contract".to_owned(),
            user_prompt: "Snapshot evidence only".to_owned(),
            max_output_tokens: 512,
            json_schema: crate::response_json_schema(),
        };
        let body = super::gemini_interaction_body(&request);
        assert_eq!(body["store"], false);
        assert!(body.get("tools").is_none());
        assert!(body.get("tool_choice").is_none());
        assert_eq!(body["system_instruction"], "System contract");
        assert_eq!(body["generation_config"]["temperature"], 0.0);
        assert_eq!(body["response_format"]["mime_type"], "application/json");
    }

    #[test]
    fn gemini_provider_debug_redacts_api_key() {
        let provider = super::GeminiProvider::new("secret-test-key", Duration::from_secs(1))
            .expect("provider");
        let debug = format!("{provider:?}");
        assert!(!debug.contains("secret-test-key"));
        assert!(debug.contains("[REDACTED]"));
    }

    #[test]
    fn adapters_normalize_usage_and_flag_tool_calls() {
        let gemini = json!({
            "status": "completed",
            "steps": [{
                "type": "model_output",
                "content": [{"type":"text","text":"{\"ok\":true}"}]
            }],
            "usage": {"total_input_tokens": 100, "total_output_tokens": 20},
            "model": "gemini-flash-latest"
        });
        let parsed = parse_gemini_interaction_response(gemini).expect("Gemini response");
        assert_eq!(parsed.usage.input_tokens, 100);
        assert_eq!(parsed.usage.output_tokens, 20);
        assert_eq!(parsed.provider_reported_model_id.as_deref(), Some("gemini-flash-latest"));

        let gemini_tool_call = json!({
            "status": "completed",
            "steps": [{"type":"function_call","name":"lookup","arguments":"{}"}],
            "usage": {"total_input_tokens": 12, "total_output_tokens": 4},
            "model": "gemini-flash-latest"
        });
        let parsed_tool_call = parse_gemini_interaction_response(gemini_tool_call)
            .expect("tool call is returned as metadata, not executed");
        assert!(parsed_tool_call.tool_calls_returned);

        let gemini_builtin_tool = json!({
            "status": "completed",
            "steps": [{"type":"google_search_call","content":[]}],
            "usage": {"total_input_tokens": 12, "total_output_tokens": 4},
            "model": "gemini-flash-latest"
        });
        let parsed_builtin_tool = parse_gemini_interaction_response(gemini_builtin_tool)
            .expect("unexpected provider step is recorded");
        assert!(parsed_builtin_tool.tool_calls_returned);

        let gemini_requires_action = json!({
            "status": "requires_action",
            "steps": [{"type":"function_call","name":"lookup","arguments":"{}"}],
            "usage": {"total_input_tokens": 8, "total_output_tokens": 2},
            "model": "gemini-flash-latest"
        });
        let parsed_requires_action = parse_gemini_interaction_response(gemini_requires_action)
            .expect("requires_action tool calls are retained, not run");
        assert!(parsed_requires_action.tool_calls_returned);
        assert_eq!(parsed_requires_action.finish_reason.as_deref(), Some("requires_action"));

        let empty_output = json!({
            "status": "completed",
            "steps": [{"type":"thought","content":[]}],
            "usage": {"total_input_tokens": 12, "total_output_tokens": 4},
            "model": "gemini-flash-latest"
        });
        let parsed_empty = parse_gemini_interaction_response(empty_output)
            .expect("empty but billable response preserves usage");
        assert!(parsed_empty.content.is_empty());
        assert_eq!(parsed_empty.usage.output_tokens, 4);

        let llama = json!({
            "choices": [{
                "message": {"content": "{\"ok\":true}"},
                "finish_reason": "stop"
            }],
            "usage": {"prompt_tokens": 120, "completion_tokens": 22}
        });
        let parsed = parse_chat_completion_response(llama).expect("chat response");
        assert_eq!(parsed.usage.input_tokens, 120);
        assert_eq!(parsed.usage.output_tokens, 22);

        let tool_call = json!({
            "choices": [{
                "message": {"content": null, "tool_calls": [{"id":"1"}]},
                "finish_reason": "tool_calls"
            }],
            "usage": {"prompt_tokens": 1, "completion_tokens": 1}
        });
        let parsed_tool_call = parse_chat_completion_response(tool_call).expect("tool metadata");
        assert!(parsed_tool_call.tool_calls_returned);

        let finish_reason_tool_call = json!({
            "choices": [{
                "message": {"content": null, "tool_calls": []},
                "finish_reason": "tool_calls"
            }],
            "usage": {"prompt_tokens": 1, "completion_tokens": 1}
        });
        let parsed_finish_reason = parse_chat_completion_response(finish_reason_tool_call)
            .expect("tool finish reason should be preserved");
        assert!(parsed_finish_reason.tool_calls_returned);
    }
}
