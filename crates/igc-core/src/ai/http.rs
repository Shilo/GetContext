//! Direct API drafts: one OpenAI-compatible chat-completions request to a
//! fixed endpoint, with the user's key from the credential store in the
//! Authorization header and nowhere else. Redirects are refused, so the key
//! and the input go to that endpoint only. No tools are offered, so this
//! route drafts and never reviews.
//!
//! The request runs on its own thread; the caller polls cancellation and
//! the deadline and abandons it the moment either fires. An abandoned
//! request ends at the same deadline and its answer is dropped.

use super::ManualFallback::{self, *};
use super::{DraftKind, Secret, Service, draft};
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
    let reply = run_abandonable(cancelled, deadline, move || {
        post(endpoint, &authorization, &body, deadline)
    })?;
    parse(&reply)
}

/// Run `work` on a thread and return its result, or stop waiting when the
/// request is cancelled or the deadline passes.
pub(super) fn run_abandonable<T: Send + 'static>(
    cancelled: &AtomicBool,
    deadline: Instant,
    work: impl FnOnce() -> Result<T, ManualFallback> + Send + 'static,
) -> Result<T, ManualFallback> {
    if cancelled.load(Ordering::Acquire) {
        return Err(Cancelled);
    }
    let (send, receive) = mpsc::channel();
    std::thread::Builder::new()
        .name("igc-ai-http".into())
        .spawn(move || {
            let _ = send.send(work());
        })
        .map_err(|_| ProviderFailed)?;
    loop {
        if cancelled.load(Ordering::Acquire) {
            return Err(Cancelled);
        }
        if Instant::now() >= deadline {
            return Err(TimedOut);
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

fn post(
    endpoint: &str,
    authorization: &str,
    body: &[u8],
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
        .send(body)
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
            return Err(if code == "model_not_found" || message.contains("model") {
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
        let slow = || {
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
}
