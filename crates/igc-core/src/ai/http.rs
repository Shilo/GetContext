//! Direct API drafts: one OpenAI-compatible chat-completions request to a
//! fixed endpoint, with the user's key from the credential store in the
//! Authorization header and nowhere else. Redirects are refused, so the key
//! and the input go to that endpoint only. No tools are offered, so this
//! route drafts and never reviews.
//!
//! The request runs on its own thread; the caller polls cancellation and
//! the deadline and abandons it the moment either fires. The request body
//! (the input) is released to the connection only while the request is
//! still wanted, so a Stop during DNS, connect or TLS sends no input. An
//! abandoned request ends at the same deadline and its answer is dropped.

use super::ManualFallback::{self, *};
use super::{DraftKind, Secret, Service, draft};
use std::io::{Cursor, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(45);
const MAX_RESPONSE_BYTES: u64 = 256 * 1024;
/// Reasoning models spend part of this before the answer.
const MAX_OUTPUT_TOKENS: u32 = 2048;
const POLL: Duration = Duration::from_millis(10);

/// What a transport returned: a status and a bounded body.
pub(super) struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
}

pub(super) fn generate(
    service: Service,
    model: &str,
    key: &Secret,
    input: &str,
    cancelled: &AtomicBool,
    kind: DraftKind,
) -> Result<String, ManualFallback> {
    let body = request_body(service, model, draft::prompt(kind), input);
    let endpoint = service.endpoint();
    let authorization = format!("Bearer {}", key.expose());
    let deadline = Instant::now() + TIMEOUT;
    let reply = run_abandonable(cancelled, deadline, move |abandoned| {
        post(endpoint, &authorization, body, abandoned, deadline)
    })?;
    parse(&reply)
}

/// Run `work` on a thread and return its result, or stop waiting when the
/// request is cancelled or the deadline passes. `work` gets a flag that is
/// set the moment the caller stops waiting.
pub(super) fn run_abandonable<T: Send + 'static>(
    cancelled: &AtomicBool,
    deadline: Instant,
    work: impl FnOnce(Arc<AtomicBool>) -> Result<T, ManualFallback> + Send + 'static,
) -> Result<T, ManualFallback> {
    if cancelled.load(Ordering::Acquire) {
        return Err(Cancelled);
    }
    let abandoned = Arc::new(AtomicBool::new(false));
    let flag = abandoned.clone();
    let (send, receive) = mpsc::channel();
    std::thread::Builder::new()
        .name("igc-ai-http".into())
        .spawn(move || {
            let _ = send.send(work(flag));
        })
        .map_err(|_| ProviderFailed)?;
    let abandon = |reason| {
        abandoned.store(true, Ordering::Release);
        Err(reason)
    };
    loop {
        if cancelled.load(Ordering::Acquire) {
            return abandon(Cancelled);
        }
        if Instant::now() >= deadline {
            return abandon(TimedOut);
        }
        match receive.recv_timeout(POLL) {
            Ok(result) => {
                return if cancelled.load(Ordering::Acquire) {
                    Err(Cancelled)
                } else {
                    result
                };
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err(ProviderFailed),
        }
    }
}

fn request_body(service: Service, model: &str, prompt: &str, input: &str) -> Vec<u8> {
    let mut body = serde_json::json!({
        "model": model,
        "stream": false,
        "messages": [
            {"role": "system", "content": prompt},
            {"role": "user", "content": input},
        ],
    });
    // OpenAI's current models take `max_completion_tokens`; DeepSeek takes
    // `max_tokens`.
    let limit = match service {
        Service::DeepSeek => "max_tokens",
        Service::OpenAi => "max_completion_tokens",
    };
    body[limit] = MAX_OUTPUT_TOKENS.into();
    serde_json::to_vec(&body).unwrap_or_default()
}

/// The request body, released only while the request is still wanted.
struct Gated {
    body: Cursor<Vec<u8>>,
    abandoned: Arc<AtomicBool>,
}

impl Read for Gated {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.abandoned.load(Ordering::Acquire) {
            return Err(std::io::Error::other("request abandoned"));
        }
        self.body.read(buf)
    }
}

fn post(
    endpoint: &str,
    authorization: &str,
    body: Vec<u8>,
    abandoned: Arc<AtomicBool>,
    deadline: Instant,
) -> Result<Reply, ManualFallback> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(remaining))
        .max_redirects(0)
        .http_status_as_error(false)
        .user_agent("intuitive-git-client")
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                // The Windows certificate store, as the rest of the system
                // trusts it.
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into();
    let mut response = agent
        .post(endpoint)
        .header("Authorization", authorization)
        .header("Content-Type", "application/json")
        .send(ureq::SendBody::from_owned_reader(Gated {
            body: Cursor::new(body),
            abandoned,
        }))
        .map_err(|error| match error {
            ureq::Error::Timeout(_) => TimedOut,
            _ => NetworkFailed,
        })?;
    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .with_config()
        .limit(MAX_RESPONSE_BYTES)
        .read_to_vec()
        .map_err(|error| match error {
            ureq::Error::Timeout(_) => TimedOut,
            ureq::Error::BodyExceedsLimit(_) => OutputTooLarge,
            _ => NetworkFailed,
        })?;
    Ok(Reply { status, body })
}

/// A chat-completions reply: the first choice's text when it finished
/// normally, or the category of the failure. The service's own error text
/// (which can echo part of a key) is never passed on.
pub(super) fn parse(reply: &Reply) -> Result<String, ManualFallback> {
    let json: serde_json::Value =
        serde_json::from_slice(&reply.body).unwrap_or(serde_json::Value::Null);
    match reply.status {
        200 => {}
        401 | 403 => return Err(InvalidCredentials),
        402 | 429 => return Err(RateLimited),
        404 => return Err(ModelUnavailable),
        400 | 422 => {
            let message = json["error"]["message"]
                .as_str()
                .unwrap_or_default()
                .to_ascii_lowercase();
            let code = json["error"]["code"].as_str().unwrap_or_default();
            // "This model's maximum context length…" names the model too: too long, not missing.
            let too_long = code == "context_length_exceeded"
                || [
                    "context length",
                    "context_length",
                    "too long",
                    "maximum context",
                ]
                .iter()
                .any(|word| message.contains(word));
            return Err(if too_long {
                DiffTooLarge
            } else if code == "model_not_found" || message.contains("model") {
                ModelUnavailable
            } else {
                ProviderFailed
            });
        }
        _ => return Err(ProviderFailed),
    }
    let choice = &json["choices"][0];
    if choice["finish_reason"] != "stop" {
        return Err(InvalidResponse);
    }
    choice["message"]["content"]
        .as_str()
        .map(str::to_owned)
        .ok_or(InvalidResponse)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(status: u16, body: serde_json::Value) -> Reply {
        Reply {
            status,
            body: body.to_string().into_bytes(),
        }
    }

    #[test]
    fn reads_the_first_finished_choice() {
        let ok = reply(
            200,
            serde_json::json!({"choices":[{"finish_reason":"stop","message":{"role":"assistant","content":"Fix the total","reasoning_content":"…"}}]}),
        );
        assert_eq!(parse(&ok), Ok("Fix the total".into()));
        let cut = reply(
            200,
            serde_json::json!({"choices":[{"finish_reason":"length","message":{"content":"Fix"}}]}),
        );
        assert_eq!(parse(&cut), Err(InvalidResponse));
        assert_eq!(
            parse(&Reply {
                status: 200,
                body: b"<html>".to_vec()
            }),
            Err(InvalidResponse)
        );
    }

    #[test]
    fn statuses_become_categories() {
        // Shapes recorded from DeepSeek on 2026-12-11.
        let auth = serde_json::json!({"error":{"message":"Authentication Fails, Your api key: ****alid is invalid","type":"authentication_error","code":"authentication_error"}});
        assert_eq!(parse(&reply(401, auth)), Err(InvalidCredentials));
        let model = serde_json::json!({"error":{"message":"The supported API model names are deepseek-flash, deepseek-v4-pro, but you passed no-such-model.","type":"invalid_request_error","code":"invalid_request_error"}});
        assert_eq!(parse(&reply(400, model)), Err(ModelUnavailable));
        let long = serde_json::json!({"error":{"message":"This model's maximum context length is 131072 tokens.","code":"context_length_exceeded"}});
        assert_eq!(parse(&reply(400, long)), Err(DiffTooLarge));
        assert_eq!(parse(&reply(402, serde_json::json!({}))), Err(RateLimited));
        assert_eq!(parse(&reply(429, serde_json::json!({}))), Err(RateLimited));
        assert_eq!(
            parse(&reply(503, serde_json::json!({}))),
            Err(ProviderFailed)
        );
    }

    #[test]
    fn the_request_carries_the_prompt_as_system_and_the_input_as_user() {
        let body: serde_json::Value =
            serde_json::from_slice(&request_body(Service::OpenAi, "m", "prompt", "patch")).unwrap();
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][1]["content"], "patch");
        assert_eq!(body["max_completion_tokens"], MAX_OUTPUT_TOKENS);
        assert!(body.get("max_tokens").is_none());
        assert!(body.get("tools").is_none());
        let deepseek: serde_json::Value =
            serde_json::from_slice(&request_body(Service::DeepSeek, "m", "p", "i")).unwrap();
        assert_eq!(deepseek["max_tokens"], MAX_OUTPUT_TOKENS);
    }

    #[test]
    fn abandons_on_cancel_and_deadline_without_waiting_for_the_request() {
        let cancelled = AtomicBool::new(false);
        let slow = |_| {
            std::thread::sleep(Duration::from_secs(5));
            Ok(())
        };
        let started = Instant::now();
        assert_eq!(
            run_abandonable(&cancelled, Instant::now() + Duration::from_millis(50), slow),
            Err(TimedOut)
        );
        assert!(started.elapsed() < Duration::from_secs(1));
        let flag = std::sync::Arc::new(AtomicBool::new(false));
        let setter = flag.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(30));
            setter.store(true, Ordering::Release);
        });
        let started = Instant::now();
        assert_eq!(
            run_abandonable(&flag, Instant::now() + Duration::from_secs(5), slow),
            Err(Cancelled)
        );
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn an_abandoned_request_releases_no_body() {
        let abandoned = Arc::new(AtomicBool::new(false));
        let mut gate = Gated {
            body: Cursor::new(b"diff".to_vec()),
            abandoned: abandoned.clone(),
        };
        let mut buf = [0; 16];
        assert_eq!(gate.read(&mut buf).unwrap(), 4);
        abandoned.store(true, Ordering::Release);
        assert!(gate.read(&mut buf).is_err());

        // The worker learns it was abandoned as soon as the caller stops.
        let cancelled = Arc::new(AtomicBool::new(false));
        let setter = cancelled.clone();
        let (tell, heard) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            setter.store(true, Ordering::Release);
        });
        let result = run_abandonable(
            &cancelled,
            Instant::now() + Duration::from_secs(5),
            move |flag| {
                std::thread::sleep(Duration::from_millis(150));
                let _ = tell.send(flag.load(Ordering::Acquire));
                Ok(())
            },
        );
        assert_eq!(result, Err(Cancelled));
        assert_eq!(heard.recv_timeout(Duration::from_secs(2)), Ok(true));
    }
}
