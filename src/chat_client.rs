//! OpenAI-compatible chat client for the local Basalt server.
//! Streams SSE deltas from /v1/chat/completions on a background thread and
//! reports them to the UI over a channel; cancellation is an AtomicBool that
//! is checked between lines (dropping the reader closes the socket).

use serde_json::{json, Value};
use std::io::{BufRead, BufReader};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone)]
pub enum ChatEvent {
    Delta { content: String, reasoning: String },
    Done { usage: Option<Usage> },
    Error(String),
    Models(Vec<String>),
    ModelsError(String),
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Usage {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
}

#[derive(Debug, Clone)]
pub struct ApiMessage {
    pub role: String,
    pub text: String,
    /// data URLs (base64 images) attached to a user message
    pub images: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ChatRequest {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub system: String,
    pub messages: Vec<ApiMessage>,
    pub temperature: Option<f32>,
    pub max_tokens: Option<u32>,
}

fn agent(read_timeout: Duration) -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(6)))
        // Backstop for a half-open connection: without a read timeout a stalled
        // server wedges the request (and its loading/streaming flag) forever.
        .timeout_per_read(Some(read_timeout))
        // Non-2xx responses are returned as normal responses so the caller can
        // read the server's error body instead of getting a bare status code.
        .http_status_as_error(false)
        .build();
    ureq::Agent::new_with_config(config)
}

fn auth_value(api_key: &str) -> Option<String> {
    let key = api_key.trim();
    if key.is_empty() {
        None
    } else {
        Some(format!("Bearer {key}"))
    }
}

fn error_excerpt(body: &str, max_chars: usize) -> String {
    body.trim().chars().take(max_chars).collect::<String>()
}

/// Fetch the model list from /v1/models (blocking; call from a worker thread).
pub fn fetch_models(base_url: &str, api_key: &str, tx: Sender<ChatEvent>) {
    let url = format!("{}/v1/models", base_url.trim_end_matches('/'));
    // The model list is instant; fail fast instead of wedging the refresh button.
    let mut req = agent(Duration::from_secs(10)).get(&url);
    if let Some(auth) = auth_value(api_key) {
        req = req.header("Authorization", auth);
    }
    match req.call() {
        Ok(mut r) => {
            let status = r.status().as_u16();
            let text = r.body_mut().read_to_string();
            if !(200..300).contains(&status) {
                let body = text.unwrap_or_default();
                let _ = tx.send(ChatEvent::ModelsError(format!(
                    "HTTP {status}: {}",
                    error_excerpt(&body, 200)
                )));
                return;
            }
            match text {
                Ok(text) => match serde_json::from_str::<Value>(&text) {
                    Ok(v) => {
                        let mut names: Vec<String> = v
                            .get("data")
                            .and_then(|d| d.as_array())
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(|m| {
                                        m.get("id").and_then(|i| i.as_str()).map(String::from)
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        names.sort();
                        let _ = tx.send(ChatEvent::Models(names));
                    }
                    Err(e) => {
                        let _ = tx.send(ChatEvent::ModelsError(format!(
                            "Bad /v1/models response: {e}"
                        )));
                    }
                },
                Err(e) => {
                    let _ = tx.send(ChatEvent::ModelsError(format!(
                        "Cannot read /v1/models: {e}"
                    )));
                }
            }
        }
        Err(e) => {
            let _ = tx.send(ChatEvent::ModelsError(format!("Cannot reach server: {e}")));
        }
    }
}

/// Spawn a streaming chat completion. Returns immediately; events arrive on `tx`.
pub fn spawn_chat(req: ChatRequest, tx: Sender<ChatEvent>, cancel: Arc<AtomicBool>) {
    thread::spawn(move || {
        if let Err(e) = stream_chat(req, tx.clone(), cancel) {
            let _ = tx.send(ChatEvent::Error(e));
        }
    });
}

fn stream_chat(
    req: ChatRequest,
    tx: Sender<ChatEvent>,
    cancel: Arc<AtomicBool>,
) -> Result<(), String> {
    let mut messages: Vec<Value> = Vec::new();
    if !req.system.trim().is_empty() {
        messages.push(json!({"role": "system", "content": req.system.trim()}));
    }
    for m in &req.messages {
        if m.images.is_empty() {
            messages.push(json!({"role": m.role, "content": m.text}));
        } else {
            let mut parts = vec![json!({"type": "text", "text": m.text})];
            for img in &m.images {
                parts.push(json!({"type": "image_url", "image_url": {"url": img}}));
            }
            messages.push(json!({"role": m.role, "content": parts}));
        }
    }

    let mut body = json!({
        "model": req.model,
        "messages": messages,
        "stream": true,
        "stream_options": {"include_usage": true},
    });
    if let Some(t) = req.temperature {
        body["temperature"] = json!(t);
    }
    if let Some(mt) = req.max_tokens {
        body["max_tokens"] = json!(mt);
    }

    let url = format!("{}/v1/chat/completions", req.base_url.trim_end_matches('/'));
    let body_str = body.to_string();
    // Generous: a slow prefill must not be mistaken for a stalled stream.
    let mut request = agent(Duration::from_secs(60))
        .post(&url)
        .header("Content-Type", "application/json")
        .header("Accept", "text/event-stream");
    if let Some(auth) = auth_value(&req.api_key) {
        request = request.header("Authorization", auth);
    }

    let mut resp = match request.send(body_str) {
        Ok(r) => r,
        Err(e) => return Err(format!("Cannot reach server: {e}")),
    };
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        let body = resp.body_mut().read_to_string().unwrap_or_default();
        return Err(format!("HTTP {status}: {}", error_excerpt(&body, 300)));
    }

    let reader = BufReader::new(resp.into_body().into_reader());
    let mut usage: Option<Usage> = None;
    for line in reader.lines() {
        if cancel.load(Ordering::SeqCst) {
            break; // dropping the reader closes the connection
        }
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                if cancel.load(Ordering::SeqCst) {
                    break;
                }
                return Err(format!("Stream read error: {e}"));
            }
        };
        let line = line.trim().to_string();
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        let data = data.trim();
        if data == "[DONE]" {
            break;
        }
        let Ok(v) = serde_json::from_str::<Value>(data) else {
            continue;
        };
        if let Some(u) = v.get("usage").filter(|u| !u.is_null()) {
            usage = Some(Usage {
                prompt_tokens: u.get("prompt_tokens").and_then(|x| x.as_u64()).unwrap_or(0),
                completion_tokens: u
                    .get("completion_tokens")
                    .and_then(|x| x.as_u64())
                    .unwrap_or(0),
            });
        }
        if let Some(err) = v.get("error") {
            let msg = err
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("server error");
            return Err(msg.to_string());
        }
        let delta = v
            .get("choices")
            .and_then(|c| c.get(0))
            .and_then(|c| c.get("delta"));
        if let Some(d) = delta {
            let content = d.get("content").and_then(|c| c.as_str()).unwrap_or("");
            // Basalt/OpenAI-compatible reasoning field names
            let reasoning = d
                .get("reasoning_content")
                .or_else(|| d.get("reasoning"))
                .and_then(|c| c.as_str())
                .unwrap_or("");
            if (!content.is_empty() || !reasoning.is_empty())
                && tx
                    .send(ChatEvent::Delta {
                        content: content.to_string(),
                        reasoning: reasoning.to_string(),
                    })
                    .is_err()
            {
                break; // UI gone
            }
        }
    }
    let _ = tx.send(ChatEvent::Done { usage });
    Ok(())
}

/// Encode an image file as a data URL for vision input.
pub fn image_data_url(path: &std::path::Path) -> Result<String, String> {
    use base64::Engine;
    let bytes = std::fs::read(path).map_err(|e| format!("Cannot read image: {e}"))?;
    if bytes.len() > 20 * 1024 * 1024 {
        return Err("Image larger than 20 MiB".into());
    }
    let mime = match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        other => return Err(format!("Unsupported image type: .{other}")),
    };
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(format!("data:{mime};base64,{b64}"))
}
