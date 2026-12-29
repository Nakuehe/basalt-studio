//! OpenAI-compatible chat client for the local Basalt server.
//! Streams SSE deltas from /v1/chat/completions on a background thread and
//! reports them to the UI over a channel. Each stream owns a dedicated ureq
//! agent; [`ChatCancel`] flags the worker and shuts that agent down so a read
//! blocked in the transport (waiting for a slow prefill, or between tokens)
//! returns immediately and the socket is closed.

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

/// Handle used to stop one in-flight chat stream.
///
/// Sets the worker's cancel flag and shuts down the request's dedicated ureq
/// agent. `Agent::shutdown()` interrupts the socket read the worker is blocked
/// on, so Stop during a long prefill (no headers or deltas yet) closes the
/// connection at once instead of waiting for the next line or the per-read
/// timeout. Clones share the same connection pool.
#[derive(Clone)]
pub struct ChatCancel {
    flag: Arc<AtomicBool>,
    agent: ureq::Agent,
}

impl ChatCancel {
    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
        // shutdown() consumes the agent value; it closes the shared pool,
        // which is the same pool the worker's clone is reading from.
        self.agent.clone().shutdown();
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
pub(crate) fn test_cancel() -> ChatCancel {
    ChatCancel {
        flag: Arc::new(AtomicBool::new(false)),
        agent: agent(Duration::from_secs(1)),
    }
}

/// Spawn a streaming chat completion. Returns immediately; events arrive on
/// `tx`. The returned handle cancels the request; dropping it leaves the
/// stream running until `tx` is dropped or it finishes.
pub fn spawn_chat(req: ChatRequest, tx: Sender<ChatEvent>) -> ChatCancel {
    let agent = agent(Duration::from_secs(60));
    let cancel = ChatCancel {
        flag: Arc::new(AtomicBool::new(false)),
        agent: agent.clone(),
    };
    let worker_cancel = cancel.clone();
    thread::spawn(move || {
        if let Err(e) = stream_chat(&agent, req, tx.clone(), &worker_cancel) {
            // A cancelled request is torn down on purpose: the UI already
            // dropped the receiver, and a "connection aborted" error would
            // only be noise (or land in a newer reply on a reused channel).
            if !worker_cancel.is_cancelled() {
                let _ = tx.send(ChatEvent::Error(e));
            }
        }
    });
    cancel
}

fn stream_chat(
    agent: &ureq::Agent,
    req: ChatRequest,
    tx: Sender<ChatEvent>,
    cancel: &ChatCancel,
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
    // The per-read timeout is a backstop for a half-open connection: ureq
    // applies it to header reads too, so it must stay generous enough for a
    // slow prefill. Cancellation does not depend on it — `ChatCancel` shuts
    // the agent down and wakes a blocked read immediately.
    let mut request = agent
        .post(&url)
        .header("Content-Type", "application/json")
        .header("Accept", "text/event-stream");
    if let Some(auth) = auth_value(&req.api_key) {
        request = request.header("Authorization", auth);
    }

    let mut resp = match request.send(body_str) {
        Ok(r) => r,
        // "Cannot reach server" is also what a shutdown-during-connect looks
        // like; the caller filters it out when the cancel flag is set.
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
        if cancel.is_cancelled() {
            break; // dropping the reader closes the connection
        }
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                // Agent::shutdown() surfaces as an I/O error here; stop() has
                // already marked the request cancelled, so exit quietly.
                if cancel.is_cancelled() {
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
    // A cancelled stream must not report Done: the UI discarded its receiver,
    // and Done would be wrong if a channel were ever reused.
    if !cancel.is_cancelled() {
        let _ = tx.send(ChatEvent::Done { usage });
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc::{channel, RecvTimeoutError};
    use std::time::Instant;

    fn test_request(base_url: &str) -> ChatRequest {
        ChatRequest {
            base_url: base_url.to_string(),
            api_key: "test-key".into(),
            model: "test-model".into(),
            system: String::new(),
            messages: vec![ApiMessage {
                role: "user".into(),
                text: "hi".into(),
                images: Vec::new(),
            }],
            temperature: None,
            max_tokens: None,
        }
    }

    fn assert_silent_exit(rx: &std::sync::mpsc::Receiver<ChatEvent>, started: Instant) {
        match rx.recv_timeout(Duration::from_secs(2)) {
            Err(RecvTimeoutError::Disconnected) => {}
            other => panic!("cancelled worker must exit silently, got {other:?}"),
        }
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "cancel took {:?}",
            started.elapsed()
        );
    }

    /// Read one complete HTTP/1.1 request (headers + Content-Length body) so
    /// the socket is drained before the test server stalls on a response.
    fn read_http_request(sock: &mut std::net::TcpStream) {
        let mut data = Vec::new();
        let mut buf = [0u8; 1024];
        loop {
            let n = sock.read(&mut buf).unwrap_or(0);
            if n == 0 {
                break;
            }
            data.extend_from_slice(&buf[..n]);
            if let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&data[..pos]).to_ascii_lowercase();
                let content_len = head
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length:"))
                    .and_then(|v| v.trim().parse::<usize>().ok())
                    .unwrap_or(0);
                if data.len() >= pos + 4 + content_len {
                    break;
                }
            }
        }
    }

    /// Block until the peer closes the connection (used to stall a response).
    fn wait_for_close(sock: &mut std::net::TcpStream) {
        let mut buf = [0u8; 256];
        while matches!(sock.read(&mut buf), Ok(n) if n > 0) {}
    }

    #[test]
    fn cancel_unblocks_a_stream_stuck_before_headers() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (ready_tx, ready_rx) = channel::<()>();
        let server = thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            read_http_request(&mut sock);
            let _ = ready_tx.send(());
            // Stall like a model in a long prefill: no response headers yet.
            wait_for_close(&mut sock);
        });
        let (tx, rx) = channel();
        let cancel = spawn_chat(test_request(&format!("http://{addr}")), tx);
        ready_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("server never received the request");

        let started = Instant::now();
        cancel.cancel();
        assert_silent_exit(&rx, started);
        // shutdown() closed the in-use socket, so the server's read returns.
        server.join().unwrap();
    }

    #[test]
    fn cancel_mid_stream_emits_no_done_or_error() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            read_http_request(&mut sock);
            let body = concat!(
                "HTTP/1.1 200 OK\r\n",
                "Content-Type: text/event-stream\r\n",
                "Connection: close\r\n\r\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"hel\"}}]}\n\n"
            );
            sock.write_all(body.as_bytes()).unwrap();
            sock.flush().unwrap();
            // Stall mid-reply until the client tears the connection down.
            wait_for_close(&mut sock);
        });
        let (tx, rx) = channel();
        let cancel = spawn_chat(test_request(&format!("http://{addr}")), tx);
        match rx
            .recv_timeout(Duration::from_secs(5))
            .expect("no delta received")
        {
            ChatEvent::Delta { content, .. } => assert_eq!(content, "hel"),
            other => panic!("unexpected event: {other:?}"),
        }

        let started = Instant::now();
        cancel.cancel();
        assert_silent_exit(&rx, started);
        server.join().unwrap();
    }
}
