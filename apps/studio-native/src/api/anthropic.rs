//! `/v1/messages` (the Anthropic Messages API the server serves): the request
//! the web Studio sends, and what each streamed event means for the reply.

use serde_json::{Value, json};

use super::sse::{SseEvent, StreamRequest};

/// Who said a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The user.
    User,
    /// The model.
    Assistant,
}

/// One message of the conversation, as the API takes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// Who said it.
    pub role: Role,
    /// The text.
    pub content: String,
    /// The model's reasoning before the text, when it thought aloud.
    pub reasoning: Option<String>,
}

/// How much the model thinks before it answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReasoningEffort {
    /// The alias decides.
    #[default]
    Auto,
    /// No thinking.
    Off,
    /// A small budget.
    Low,
    /// A large budget.
    High,
    /// The largest budget.
    Xhigh,
}

/// What a request asks for beyond the messages.
#[derive(Debug, Clone, PartialEq)]
pub struct RequestOptions {
    /// The model alias.
    pub model: String,
    /// The most tokens the reply may hold.
    pub max_tokens: u32,
    /// The sampling temperature.
    pub temperature: f32,
    /// The nucleus sampling cutoff.
    pub top_p: f32,
    /// The system prompt, when the conversation starts.
    pub system: Option<String>,
    /// How much to think.
    pub reasoning_effort: ReasoningEffort,
}

impl Default for RequestOptions {
    fn default() -> Self {
        Self {
            model: "qwen4-instant".to_owned(),
            max_tokens: 32_768,
            temperature: 0.2,
            top_p: 0.9,
            system: None,
            reasoning_effort: ReasoningEffort::Auto,
        }
    }
}

/// Makes the request for `messages`, as the web Studio's `streamInference`
/// does: an assistant message that thought aloud or has text goes as content
/// blocks; a user message as its text.
#[must_use]
pub fn build_request(
    url: &str,
    headers: Vec<(String, String)>,
    messages: &[Message],
    options: &RequestOptions,
) -> StreamRequest {
    let blocks: Vec<Value> = messages
        .iter()
        .map(|message| match message.role {
            Role::Assistant => {
                let mut blocks = Vec::new();
                if let Some(reasoning) =
                    message.reasoning.as_deref().filter(|text| !text.is_empty())
                {
                    blocks.push(json!({ "type": "thinking", "thinking": reasoning }));
                }
                if !message.content.is_empty() {
                    blocks.push(json!({ "type": "text", "text": message.content }));
                }
                json!({ "role": "assistant", "content": blocks })
            }
            Role::User => json!({ "role": "user", "content": message.content }),
        })
        .collect();
    let thinking = match options.reasoning_effort {
        ReasoningEffort::Auto => None,
        ReasoningEffort::Off => Some(json!({ "type": "disabled" })),
        ReasoningEffort::Low => Some(json!({ "type": "enabled", "budget_tokens": 2048 })),
        ReasoningEffort::High => Some(json!({ "type": "enabled", "budget_tokens": 8192 })),
        ReasoningEffort::Xhigh => Some(json!({ "type": "enabled", "budget_tokens": 16384 })),
    };
    let mut payload = json!({
        "model": options.model,
        "messages": blocks,
        "max_tokens": options.max_tokens,
        "temperature": options.temperature,
        "top_p": options.top_p,
        "stream": true,
        "save_state": false,
    });
    if let Some(system) = options
        .system
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        payload["system"] = json!(system);
    }
    if let Some(thinking) = thinking {
        payload["thinking"] = thinking;
    }
    let mut headers = headers;
    headers.push(("anthropic-version".to_owned(), "2023-06-01".to_owned()));
    StreamRequest::post(url, headers, payload.to_string())
}

/// What one streamed event means for the reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamEvent {
    /// `message_start`: the prompt's size.
    Started {
        /// The prompt's tokens.
        input_tokens: u64,
        /// The prompt tokens read from the cache.
        cached_tokens: u64,
    },
    /// A piece of the model's reasoning.
    Thinking(String),
    /// A piece of the reply's text.
    Text(String),
    /// `message_delta`: the reply's size and why it ended.
    Finished {
        /// The reply's tokens.
        output_tokens: u64,
        /// Why the model stopped (`end_turn`, `max_tokens`).
        stop_reason: Option<String>,
        /// The saved state, when the server kept one.
        state_id: Option<String>,
    },
    /// `message_stop`: the reply is complete.
    Done,
    /// The server reported an error.
    Failed(String),
}

/// Reads one stream event: the JSON in `data`, by its `type` or else its
/// `event` name. An event that means nothing here reads as nothing.
#[must_use]
pub fn reduce(event: &SseEvent) -> Vec<StreamEvent> {
    let frame: Value = match serde_json::from_str(&event.data) {
        Ok(frame) => frame,
        Err(error) => {
            return vec![StreamEvent::Failed(format!(
                "Malformed SSE JSON frame: {error}"
            ))];
        }
    };
    let kind = frame["type"]
        .as_str()
        .or(event.event.as_deref())
        .unwrap_or_default();
    let number = |path: &[&str]| {
        path.iter()
            .fold(&frame, |value, key| &value[*key])
            .as_u64()
            .unwrap_or_default()
    };
    match kind {
        "error" => {
            let message = frame["error"]["message"]
                .as_str()
                .unwrap_or("Anthropic stream error");
            vec![StreamEvent::Failed(message.to_owned())]
        }
        "message_start" => vec![StreamEvent::Started {
            input_tokens: number(&["message", "usage", "input_tokens"]),
            cached_tokens: number(&["message", "usage", "cache_read_input_tokens"]),
        }],
        "content_block_delta" => match frame["delta"]["type"].as_str().unwrap_or_default() {
            "thinking_delta" => frame["delta"]["thinking"]
                .as_str()
                .map_or_else(Vec::new, |text| {
                    if text.is_empty() {
                        Vec::new()
                    } else {
                        vec![StreamEvent::Thinking(text.to_owned())]
                    }
                }),
            "text_delta" => frame["delta"]["text"]
                .as_str()
                .map_or_else(Vec::new, |text| {
                    if text.is_empty() {
                        Vec::new()
                    } else {
                        vec![StreamEvent::Text(text.to_owned())]
                    }
                }),
            _ => Vec::new(),
        },
        "message_delta" => vec![StreamEvent::Finished {
            output_tokens: number(&["usage", "output_tokens"]),
            stop_reason: frame["delta"]["stop_reason"].as_str().map(str::to_owned),
            state_id: frame["state_id"].as_str().map(str::to_owned),
        }],
        "message_stop" => vec![StreamEvent::Done],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn sse(event: &str, data: &str) -> SseEvent {
        SseEvent {
            event: Some(event.to_owned()),
            data: data.to_owned(),
            id: None,
        }
    }

    #[test]
    fn test_should_read_a_whole_reply_from_its_events() {
        let events = [
            sse(
                "message_start",
                r#"{"type":"message_start","message":{"usage":{"input_tokens":12,"cache_read_input_tokens":3}}}"#,
            ),
            sse(
                "content_block_delta",
                r#"{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"Let me "}}"#,
            ),
            sse(
                "content_block_delta",
                r#"{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"think."}}"#,
            ),
            sse(
                "content_block_delta",
                r#"{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"Hello"}}"#,
            ),
            sse(
                "content_block_start",
                r#"{"type":"content_block_start","index":2,"content_block":{"type":"tool_use","id":"t","name":"f"}}"#,
            ),
            sse(
                "message_delta",
                r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":7},"state_id":"s1"}"#,
            ),
            sse("message_stop", r#"{"type":"message_stop"}"#),
        ];
        let reduced: Vec<StreamEvent> = events.iter().flat_map(reduce).collect();
        assert_eq!(
            reduced,
            vec![
                StreamEvent::Started {
                    input_tokens: 12,
                    cached_tokens: 3
                },
                StreamEvent::Thinking("Let me ".to_owned()),
                StreamEvent::Thinking("think.".to_owned()),
                StreamEvent::Text("Hello".to_owned()),
                StreamEvent::Finished {
                    output_tokens: 7,
                    stop_reason: Some("end_turn".to_owned()),
                    state_id: Some("s1".to_owned())
                },
                StreamEvent::Done,
            ]
        );
    }

    #[test]
    fn test_should_map_every_reasoning_effort_to_its_thinking_budget() {
        let headers = Vec::new();
        let messages = [];
        let budget = |effort| {
            let request = build_request(
                "http://127.0.0.1:8420/v1/messages",
                headers.clone(),
                &messages,
                &RequestOptions {
                    reasoning_effort: effort,
                    ..RequestOptions::default()
                },
            );
            let body: Value = serde_json::from_str(request.body.as_deref().unwrap()).unwrap();
            body["thinking"].clone()
        };
        assert_eq!(budget(ReasoningEffort::Auto), Value::Null);
        assert_eq!(budget(ReasoningEffort::Off), json!({ "type": "disabled" }));
        assert_eq!(budget(ReasoningEffort::High)["budget_tokens"], 8192);
        assert_eq!(budget(ReasoningEffort::Xhigh)["budget_tokens"], 16384);
    }

    #[test]
    fn test_should_read_an_error_event_and_a_malformed_frame() {
        assert_eq!(
            reduce(&sse(
                "error",
                r#"{"type":"error","error":{"message":"busy"}}"#
            )),
            vec![StreamEvent::Failed("busy".to_owned())]
        );
        assert!(matches!(
            reduce(&sse("", "not json")).as_slice(),
            [StreamEvent::Failed(_)]
        ));
    }

    #[test]
    fn test_should_build_the_request_with_blocks_headers_and_thinking() {
        let request = build_request(
            "http://127.0.0.1:8420/v1/messages",
            vec![("Authorization".to_owned(), "Bearer k".to_owned())],
            &[
                Message {
                    role: Role::User,
                    content: "Hi".to_owned(),
                    reasoning: None,
                },
                Message {
                    role: Role::Assistant,
                    content: "Hello".to_owned(),
                    reasoning: Some("thinking...".to_owned()),
                },
            ],
            &RequestOptions {
                system: Some(" Be brief. ".to_owned()),
                reasoning_effort: ReasoningEffort::Low,
                ..RequestOptions::default()
            },
        );
        assert_eq!(request.method, "POST");
        let body: Value = serde_json::from_str(request.body.as_deref().unwrap()).unwrap();
        assert_eq!(body["system"], "Be brief.");
        assert_eq!(body["stream"], true);
        assert_eq!(body["thinking"]["budget_tokens"], 2048);
        assert_eq!(body["messages"][1]["content"][0]["type"], "thinking");
        assert_eq!(body["messages"][1]["content"][1]["text"], "Hello");
        assert!(
            request
                .headers
                .iter()
                .any(|(name, value)| name == "anthropic-version" && value == "2023-06-01")
        );
        assert!(
            request
                .headers
                .iter()
                .any(|(name, value)| name == "Authorization" && value == "Bearer k")
        );
    }
}
