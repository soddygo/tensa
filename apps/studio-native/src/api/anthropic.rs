//! `/v1/messages` (the Anthropic Messages API the server serves): the request
//! the web Studio sends, and what each streamed event means for the reply.

use serde_json::{Value, json};

use super::{
    dto::{ChatMessage, Role},
    sse::{SseEvent, StreamRequest},
    stream::{RequestOptions, StreamEvent, frame, json_schema, kind, number, piece, text},
};

/// Makes the request for `history`: an assistant message that thought aloud
/// or has text goes as content blocks; a user message as its text.
#[must_use]
pub fn build_request(
    url: &str,
    headers: Vec<(String, String)>,
    history: &[ChatMessage],
    options: &RequestOptions,
) -> StreamRequest {
    let messages: Vec<Value> = history
        .iter()
        .map(|message| match message.role {
            Role::Assistant => {
                let mut blocks = Vec::new();
                if let Some(reasoning) =
                    (!message.reasoning.is_empty()).then_some(message.reasoning.as_str())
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
        super::dto::ReasoningEffort::Auto => None,
        super::dto::ReasoningEffort::Off => Some(json!({ "type": "disabled" })),
        super::dto::ReasoningEffort::Low => {
            Some(json!({ "type": "enabled", "budget_tokens": 2048 }))
        }
        super::dto::ReasoningEffort::High => {
            Some(json!({ "type": "enabled", "budget_tokens": 8192 }))
        }
        super::dto::ReasoningEffort::Xhigh => {
            Some(json!({ "type": "enabled", "budget_tokens": 16384 }))
        }
    };
    let mut payload = json!({
        "model": options.model,
        "messages": messages,
        "max_tokens": options.max_tokens,
        "temperature": options.temperature,
        "top_p": options.top_p,
        "stream": true,
        "save_state": options.save_state,
    });
    if !options.prefill
        && let Some(system) = options
            .system
            .as_deref()
            .map(str::trim)
            .filter(|system| !system.is_empty())
    {
        payload["system"] = json!(system);
    }
    if let Some(thinking) = thinking {
        payload["thinking"] = thinking;
    }
    if let Some(schema) = json_schema(options) {
        payload["output_config"] = json!({ "format": { "type": "json_schema", "schema": schema } });
    }
    if let Some(state_id) = options.base_state_id.as_deref() {
        payload["state_id"] = json!(state_id);
    }
    let mut headers = headers;
    headers.push(("anthropic-version".to_owned(), "2023-06-01".to_owned()));
    StreamRequest::post(url, headers, payload.to_string())
}

/// Reads one stream event. Tool calls are left to a later phase.
#[must_use]
pub fn reduce(event: &SseEvent) -> Vec<StreamEvent> {
    let parsed = frame(event);
    let frame = match parsed {
        Ok(frame) => frame,
        Err(event) => return vec![event],
    };
    let frame: Value = frame;
    match kind(&frame, event) {
        "error" => vec![StreamEvent::Failed(
            text(&frame, &["error", "message"])
                .unwrap_or("Anthropic stream error")
                .to_owned(),
        )],
        "message_start" => vec![StreamEvent::Started {
            input_tokens: number(&frame, &["message", "usage", "input_tokens"]),
            cached_tokens: number(&frame, &["message", "usage", "cache_read_input_tokens"]),
        }],
        "content_block_delta" => match text(&frame, &["delta", "type"]).unwrap_or_default() {
            "thinking_delta" => piece(true, text(&frame, &["delta", "thinking"])),
            "text_delta" => piece(false, text(&frame, &["delta", "text"])),
            _ => Vec::new(),
        },
        "message_delta" => vec![StreamEvent::Finished {
            output_tokens: number(&frame, &["usage", "output_tokens"]),
            stop_reason: text(&frame, &["delta", "stop_reason"]).map(str::to_owned),
            state_id: text(&frame, &["state_id"]).map(str::to_owned),
            response_id: None,
        }],
        "message_stop" => vec![StreamEvent::Done],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::{super::dto::ReasoningEffort as Effort, *};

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
                    state_id: Some("s1".to_owned()),
                    response_id: None,
                },
                StreamEvent::Done,
            ]
        );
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

    fn options(effort: Effort) -> RequestOptions {
        RequestOptions {
            model: "qwen4-instant".to_owned(),
            max_tokens: 4096,
            temperature: 0.2,
            top_p: 0.9,
            presence_penalty: 0.0,
            frequency_penalty: 0.0,
            system: Some(" Be brief. ".to_owned()),
            reasoning_effort: effort,
            save_state: false,
            json_schema: None,
            base_state_id: Some("s0".to_owned()),
            prefill: false,
        }
    }

    #[test]
    fn test_should_build_the_request_with_blocks_headers_thinking_and_state() {
        let request = build_request(
            "http://127.0.0.1:8420/v1/messages",
            vec![("Authorization".to_owned(), "Bearer k".to_owned())],
            &[
                ChatMessage::new("u".to_owned(), Role::User, "Hi"),
                ChatMessage {
                    reasoning: "thinking...".to_owned(),
                    ..ChatMessage::new("a".to_owned(), Role::Assistant, "Hello")
                },
            ],
            &options(Effort::Low),
        );
        assert_eq!(request.method, "POST");
        let body: Value = serde_json::from_str(request.body.as_deref().unwrap()).unwrap();
        assert_eq!(body["system"], "Be brief.");
        assert_eq!(body["stream"], true);
        assert_eq!(body["thinking"]["budget_tokens"], 2048);
        assert_eq!(body["state_id"], "s0");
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

    #[test]
    fn test_should_map_every_reasoning_effort_to_its_thinking_budget() {
        let headers = Vec::new();
        let messages = [];
        let budget = |effort| {
            let request = build_request(
                "http://127.0.0.1:8420/v1/messages",
                headers.clone(),
                &messages,
                &options(effort),
            );
            let body: Value = serde_json::from_str(request.body.as_deref().unwrap()).unwrap();
            body["thinking"].clone()
        };
        assert_eq!(budget(Effort::Auto), Value::Null);
        assert_eq!(budget(Effort::Off), json!({ "type": "disabled" }));
        assert_eq!(budget(Effort::High)["budget_tokens"], 8192);
        assert_eq!(budget(Effort::Xhigh)["budget_tokens"], 16384);
    }
}
