use std::net::IpAddr;
use std::str::FromStr;
use std::time::Duration;

use futures_util::StreamExt;
use futures_util::future::BoxFuture;
use reqwest::header::CONTENT_TYPE;
use serde_json::{Value, json};
use thiserror::Error;
use url::Url;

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
    pub provider_status: String,
    pub finish_reason: Option<String>,
    pub tool_calls_returned: bool,
    pub unsupported_content_returned: bool,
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
    endpoint: Url,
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
        let endpoint = Url::parse("https://generativelanguage.googleapis.com/v1beta/interactions")
            .map_err(|_| ProviderError::InvalidConfiguration)?;
        Ok(Self {
            api_key,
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

impl std::fmt::Debug for GeminiProvider {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("GeminiProvider")
            .field("api_key", &"[REDACTED]")
            .field("max_response_bytes", &self.max_response_bytes)
            .finish_non_exhaustive()
    }
}

impl ModelProvider for GeminiProvider {
    fn provider_id(&self) -> &'static str {
        "google-gemini"
    }

    fn complete<'a>(
        &'a self,
        request: ProviderRequest,
    ) -> BoxFuture<'a, Result<ProviderResponse, ProviderError>> {
        Box::pin(async move {
            if !valid_model_id(&request.model_id) || request.model_id.contains('/') {
                return Err(ProviderError::InvalidConfiguration);
            }
            let body = gemini_interaction_body(&request);
            let response = self
                .client
                .post(self.endpoint.clone())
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
        if timeout.is_zero() {
            return Err(ProviderError::InvalidConfiguration);
        }
        let mut base = Url::parse(base_url).map_err(|_| ProviderError::InvalidConfiguration)?;
        let host = base.host_str().ok_or(ProviderError::InvalidConfiguration)?;
        let is_loopback = host.eq_ignore_ascii_case("localhost")
            || IpAddr::from_str(host).is_ok_and(|address| address.is_loopback());
        if !is_loopback
            || (base.scheme() != "http" && base.scheme() != "https")
            || !base.username().is_empty()
            || base.password().is_some()
            || base.query().is_some()
            || base.fragment().is_some()
        {
            return Err(ProviderError::InvalidConfiguration);
        }
        base.set_path("/");
        let endpoint = base
            .join("v1/chat/completions")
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
    fn provider_id(&self) -> &'static str {
        "llama-cpp-local"
    }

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
            let response = self
                .client
                .post(self.endpoint.clone())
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
    if response
        .content_length()
        .is_some_and(|length| length > max_response_bytes as u64)
    {
        return Err(ProviderError::ResponseTooLarge);
    }
    let mut stream = response.bytes_stream();
    let mut bytes = Vec::with_capacity(8 * 1024);
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| ProviderError::Transport)?;
        if bytes
            .len()
            .checked_add(chunk.len())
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
            "max_output_tokens": request.max_output_tokens,
            "tool_choice": "none"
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
                // Optional bounds are omitted here to keep the generated
                // grammar compact. Rust enforces every input/output bound.
                object.remove("maxItems");
                object.remove("minItems");
                object.remove("maxLength");
                object.remove("minLength");
                for child in object.values_mut() {
                    normalize(child);
                }
            }
            Value::Array(items) => {
                for child in items {
                    normalize(child);
                }
            }
            _ => {}
        }
    }
    normalize(&mut schema);
    schema
}

fn parse_gemini_interaction_response(value: Value) -> Result<ProviderResponse, ProviderError> {
    let status = value
        .get("status")
        .and_then(Value::as_str)
        .ok_or(ProviderError::InvalidResponse)?;
    let empty_steps = Vec::new();
    let steps: &[Value] = match value.get("steps") {
        Some(Value::Array(steps)) => steps.as_slice(),
        None => empty_steps.as_slice(),
        _ => return Err(ProviderError::InvalidResponse),
    };
    let mut content = String::new();
    let mut tool_calls_returned = status == "requires_action";
    let mut unsupported_content_returned = false;
    for step in steps {
        let step_type = step.get("type").and_then(Value::as_str).unwrap_or_default();
        match step_type {
            "model_output" => {
                let parts = match step.get("content") {
                    Some(Value::Array(parts)) => parts,
                    None => {
                        unsupported_content_returned = true;
                        continue;
                    }
                    _ => return Err(ProviderError::InvalidResponse),
                };
                for part in parts {
                    let part_type = part.get("type").and_then(Value::as_str).unwrap_or_default();
                    if part_type == "text" {
                        if let Some(text) = part.get("text").and_then(Value::as_str) {
                            if !content.is_empty() {
                                content.push('\n');
                            }
                            content.push_str(text);
                        } else {
                            unsupported_content_returned = true;
                        }
                    } else {
                        unsupported_content_returned = true;
                    }
                }
            }
            "thought" => {}
            // Any tool call or tool result is blocked, including built-in
            // tools. The adapter never executes returned calls/results.
            // This list mirrors the documented Interaction API Step types;
            // unknown types fall through to the fail-closed rejection below.
            "function_call"
            | "function_result"
            | "code_execution_call"
            | "code_execution_result"
            | "file_search_call"
            | "file_search_result"
            | "google_maps_call"
            | "google_maps_result"
            | "google_search_call"
            | "google_search_result"
            | "mcp_server_tool_call"
            | "mcp_server_tool_result"
            | "processing_call"
            | "processing_result"
            | "tool_search_call"
            | "tool_search_result"
            | "url_context_call"
            | "url_context_result" => tool_calls_returned = true,
            _ => unsupported_content_returned = true,
        }
    }
    // Keep completed, incomplete, failed and cancelled usage when available.
    // The coordinator decides whether a status is acceptable, after recording
    // this provider-reported usage and provenance.
    let usage = value.get("usage").ok_or(ProviderError::InvalidResponse)?;
    let input_tokens = usage
        .get("total_input_tokens")
        .and_then(Value::as_u64)
        .ok_or(ProviderError::InvalidResponse)?;
    let output_tokens = usage
        .get("total_output_tokens")
        .and_then(Value::as_u64)
        .ok_or(ProviderError::InvalidResponse)?;
    Ok(ProviderResponse {
        content,
        usage: ProviderUsage {
            input_tokens,
            output_tokens,
        },
        provider_status: status.to_owned(),
        // The Interaction API resource has no finish_reason field; the
        // interaction status plus reported usage carry the truncation signal.
        finish_reason: None,
        tool_calls_returned,
        unsupported_content_returned,
        provider_reported_model_id: value
            .get("model")
            .and_then(Value::as_str)
            .map(str::to_owned),
    })
}

fn parse_chat_completion_response(value: Value) -> Result<ProviderResponse, ProviderError> {
    let choice = value
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
        .ok_or(ProviderError::InvalidResponse)?;
    let message = choice
        .get("message")
        .ok_or(ProviderError::InvalidResponse)?;
    let reported_finish_reason = choice.get("finish_reason").and_then(Value::as_str);
    let tool_calls_returned = message
        .get("tool_calls")
        .and_then(Value::as_array)
        .is_some_and(|calls| !calls.is_empty())
        || message
            .get("function_call")
            .is_some_and(|call| !call.is_null())
        || matches!(reported_finish_reason, Some("tool_calls" | "function_call"));
    let content = message
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !tool_calls_returned && content.is_empty() {
        return Err(ProviderError::InvalidResponse);
    }
    let usage = value.get("usage").ok_or(ProviderError::InvalidResponse)?;
    let input_tokens = usage
        .get("prompt_tokens")
        .and_then(Value::as_u64)
        .ok_or(ProviderError::InvalidResponse)?;
    let output_tokens = usage
        .get("completion_tokens")
        .and_then(Value::as_u64)
        .ok_or(ProviderError::InvalidResponse)?;
    Ok(ProviderResponse {
        content: content.to_owned(),
        usage: ProviderUsage {
            input_tokens,
            output_tokens,
        },
        provider_status: "completed".to_owned(),
        finish_reason: reported_finish_reason.map(str::to_owned),
        tool_calls_returned,
        unsupported_content_returned: false,
        provider_reported_model_id: value
            .get("model")
            .and_then(Value::as_str)
            .map(str::to_owned),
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
    #![allow(clippy::expect_used)]

    use super::{
        GeminiProvider, LlamaCppProvider, ModelProvider, ProviderError, ProviderRequest,
        gemini_interaction_body, parse_chat_completion_response, parse_gemini_interaction_response,
    };
    use serde_json::json;
    use std::time::Duration;
    use url::Url;
    use wiremock::matchers::{body_json, header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[test]
    fn local_adapter_refuses_remote_and_credential_bearing_urls() {
        assert!(LlamaCppProvider::new("http://127.0.0.1:8080", Duration::from_secs(1)).is_ok());
        assert!(LlamaCppProvider::new("http://localhost:8080", Duration::from_secs(1)).is_ok());
        assert!(LlamaCppProvider::new("https://example.com", Duration::from_secs(1)).is_err());
        assert!(
            LlamaCppProvider::new("http://user:pass@127.0.0.1:8080", Duration::from_secs(1))
                .is_err()
        );
    }

    #[test]
    fn gemini_schema_uses_supported_enum_constraints_and_keeps_local_strict_validation() {
        let schema = super::gemini_compatible_schema(crate::response_json_schema());
        assert!(schema["properties"]["schema_version"]["enum"].is_array());
        assert!(
            schema["properties"]["evidence"]["items"]
                .get("additionalProperties")
                .is_none()
        );
        assert!(schema["properties"]["evidence"].get("maxItems").is_none());
        assert!(schema["properties"]["thesis"].get("maxLength").is_none());
        assert!(
            crate::response_json_schema()["properties"]["evidence"]
                .get("maxItems")
                .is_some()
        );
        assert!(crate::response_json_schema()["additionalProperties"].is_boolean());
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
        assert!(!body["store"].as_bool().unwrap_or(true));
        assert!(body.get("tools").is_none());
        assert!(body.get("tool_choice").is_none());
        assert_eq!(body["system_instruction"], "System contract");
        assert_eq!(body["generation_config"]["temperature"], 0.0);
        assert_eq!(body["response_format"]["mime_type"], "application/json");
    }

    #[test]
    fn gemini_provider_debug_redacts_api_key() {
        let provider =
            super::GeminiProvider::new("fake-key-never-a-real-credential", Duration::from_secs(1))
                .expect("provider");
        let debug = format!("{provider:?}");
        assert!(!debug.contains("fake-key-never-a-real-credential"));
        assert!(debug.contains("[REDACTED]"));
    }

    fn provider_request(model_id: &str) -> ProviderRequest {
        ProviderRequest {
            model_id: model_id.to_owned(),
            system_prompt: "Strict system contract".to_owned(),
            user_prompt: "Snapshot-scoped evidence only".to_owned(),
            max_output_tokens: 256,
            json_schema: crate::response_json_schema(),
        }
    }

    #[tokio::test]
    async fn gemini_http_contract_sends_stateless_schema_and_header_key() {
        let server = MockServer::start().await;
        let mut provider = GeminiProvider::new(
            "fake-gemini-key-never-a-real-credential",
            Duration::from_secs(3),
        )
        .expect("provider");
        provider.endpoint =
            Url::parse(&format!("{}/v1beta/interactions", server.uri())).expect("mock endpoint");
        let request = provider_request("gemini-flash-latest");
        let expected_body = gemini_interaction_body(&request);
        Mock::given(method("POST"))
            .and(path("/v1beta/interactions"))
            .and(header(
                "x-goog-api-key",
                "fake-gemini-key-never-a-real-credential",
            ))
            .and(header("content-type", "application/json"))
            .and(body_json(expected_body.clone()))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "status": "completed",
                "steps": [{
                    "type": "model_output",
                    "content": [{"type":"text","text":"{}"}]
                }],
                "usage": {"total_input_tokens": 100, "total_output_tokens": 20},
                "model": "gemini-flash-latest"
            })))
            .expect(1)
            .mount(&server)
            .await;

        let response = provider.complete(request).await.expect("Gemini completion");
        assert_eq!(response.provider_status, "completed");
        assert_eq!(response.usage.input_tokens, 100);
        assert!(!response.tool_calls_returned);
        assert!(!response.unsupported_content_returned);
        assert!(!expected_body["store"].as_bool().unwrap_or(true));
        assert_eq!(expected_body["generation_config"]["tool_choice"], "none");
        assert!(expected_body.get("tools").is_none());
        assert_eq!(
            expected_body["response_format"]["mime_type"],
            "application/json"
        );
        server.verify().await;
    }

    #[tokio::test]
    async fn llama_cpp_http_contract_is_local_and_uses_strict_json_schema() {
        let server = MockServer::start().await;
        let provider = LlamaCppProvider::new(&server.uri(), Duration::from_secs(3))
            .expect("loopback provider");
        let request = provider_request("local-model");
        let expected_body = json!({
            "model": "local-model",
            "messages": [
                {"role":"system","content":"Strict system contract"},
                {"role":"user","content":"Snapshot-scoped evidence only"}
            ],
            "temperature": 0.0,
            "max_tokens": 256,
            "stream": false,
            "response_format": {
                "type": "json_schema",
                "json_schema": {
                    "name": "research_analysis",
                    "strict": true,
                    "schema": request.json_schema.clone()
                }
            }
        });
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .and(header("content-type", "application/json"))
            .and(body_json(expected_body.clone()))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "model": "local-model",
                "choices": [{
                    "message": {"content":"{}"},
                    "finish_reason": "stop"
                }],
                "usage": {"prompt_tokens": 80, "completion_tokens": 12}
            })))
            .expect(1)
            .mount(&server)
            .await;

        let response = provider
            .complete(request)
            .await
            .expect("llama.cpp completion");
        assert_eq!(response.provider_status, "completed");
        assert_eq!(response.usage.input_tokens, 80);
        assert_eq!(
            response.provider_reported_model_id.as_deref(),
            Some("local-model")
        );
        assert!(
            expected_body["response_format"]["json_schema"]["strict"]
                .as_bool()
                .is_some_and(|value| value)
        );
        server.verify().await;
    }

    #[tokio::test]
    async fn gemini_provider_rejects_http_errors_oversized_bodies_and_redirects() {
        let server = MockServer::start().await;
        let mut provider = GeminiProvider::new(
            "fake-llama-key-never-a-real-credential",
            Duration::from_secs(3),
        )
        .expect("provider");
        provider.endpoint =
            Url::parse(&format!("{}/v1beta/interactions", server.uri())).expect("mock endpoint");
        let request = provider_request("gemini-flash-latest");

        Mock::given(method("POST"))
            .and(path("/v1beta/interactions"))
            .respond_with(ResponseTemplate::new(429).set_body_string("rate limited"))
            .expect(1)
            .mount(&server)
            .await;
        assert_eq!(
            provider.complete(request.clone()).await,
            Err(ProviderError::HttpStatus(429)),
        );
        server.reset().await;

        let bounded = GeminiProvider {
            max_response_bytes: 16,
            ..provider
        };
        Mock::given(method("POST"))
            .and(path("/v1beta/interactions"))
            .respond_with(ResponseTemplate::new(200).set_body_string("x".repeat(128)))
            .expect(1)
            .mount(&server)
            .await;
        assert_eq!(
            bounded.complete(request.clone()).await,
            Err(ProviderError::ResponseTooLarge),
        );
        server.reset().await;

        Mock::given(method("POST"))
            .and(path("/v1beta/interactions"))
            .respond_with(
                ResponseTemplate::new(302)
                    .insert_header("Location", format!("{}/unexpected", server.uri())),
            )
            .expect(1)
            .mount(&server)
            .await;
        assert_eq!(
            bounded.complete(request).await,
            Err(ProviderError::HttpStatus(302)),
        );
        server.verify().await;
    }

    #[tokio::test]
    async fn llama_cpp_rejects_http_errors_and_oversized_bodies() {
        let server = MockServer::start().await;
        let provider = LlamaCppProvider::new(&server.uri(), Duration::from_secs(3))
            .expect("loopback provider");
        let request = provider_request("local-model");

        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .respond_with(ResponseTemplate::new(503).set_body_string("unavailable"))
            .expect(1)
            .mount(&server)
            .await;
        assert_eq!(
            provider.complete(request.clone()).await,
            Err(ProviderError::HttpStatus(503)),
        );
        server.reset().await;

        let bounded = provider.with_response_limit(16).expect("response limit");
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .respond_with(ResponseTemplate::new(200).set_body_string("x".repeat(128)))
            .expect(1)
            .mount(&server)
            .await;
        assert_eq!(
            bounded.complete(request.clone()).await,
            Err(ProviderError::ResponseTooLarge),
        );
        server.reset().await;

        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .respond_with(
                ResponseTemplate::new(307)
                    .insert_header("Location", format!("{}/unexpected", server.uri())),
            )
            .expect(1)
            .mount(&server)
            .await;
        assert_eq!(
            bounded.complete(request).await,
            Err(ProviderError::HttpStatus(307)),
        );
        server.verify().await;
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
        assert_eq!(
            parsed.provider_reported_model_id.as_deref(),
            Some("gemini-flash-latest")
        );
        assert_eq!(parsed.provider_status, "completed");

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
        assert_eq!(parsed_requires_action.provider_status, "requires_action");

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
        assert_eq!(parsed_empty.provider_status, "completed");

        let gemini_incomplete = json!({
            "status": "incomplete",
            "steps": [{"type":"model_output","content":[{"type":"text","text":"{\"partial\":true}"}]}],
            "usage": {"total_input_tokens": 12, "total_output_tokens": 4},
            "model": "gemini-flash-latest"
        });
        let parsed_incomplete = parse_gemini_interaction_response(gemini_incomplete)
            .expect("incomplete output still preserves provider usage");
        assert_eq!(parsed_incomplete.provider_status, "incomplete");
        assert_eq!(parsed_incomplete.usage.output_tokens, 4);

        let gemini_failed_without_steps = json!({
            "status": "failed",
            "usage": {"total_input_tokens": 40, "total_output_tokens": 3},
            "model": "gemini-flash-latest"
        });
        let parsed_failed = parse_gemini_interaction_response(gemini_failed_without_steps)
            .expect("failed interaction keeps returned usage even without steps");
        assert_eq!(parsed_failed.provider_status, "failed");
        assert!(parsed_failed.content.is_empty());
        assert_eq!(parsed_failed.usage.input_tokens, 40);

        let gemini_non_text_output = json!({
            "status": "completed",
            "steps": [{
                "type":"model_output",
                "content":[{"type":"image","mime_type":"image/png","data":"AA=="}]
            }],
            "usage": {"total_input_tokens": 12, "total_output_tokens": 4},
            "model": "gemini-flash-latest"
        });
        let parsed_non_text = parse_gemini_interaction_response(gemini_non_text_output)
            .expect("non-text research output is retained as a protocol anomaly");
        assert!(parsed_non_text.unsupported_content_returned);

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
