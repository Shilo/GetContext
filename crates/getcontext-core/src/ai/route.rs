//! Which tool, account and destination serves an AI request. A route is the
//! user's choice in Settings, stored as its key. It fixes the recipient of
//! the data and the billing account. Nothing here falls back to another route.

use super::Capability;
use serde::{Deserialize, Serialize};

/// A direct API the app calls over HTTPS with a key from the OS credential
/// store. Both speak OpenAI-compatible chat completions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Service {
    DeepSeek,
    OpenAi,
}

impl Service {
    pub const ALL: [Self; 2] = [Self::DeepSeek, Self::OpenAi];

    fn key(self) -> &'static str {
        match self {
            Self::DeepSeek => "deepseek",
            Self::OpenAi => "openai",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|service| service.key() == key)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::DeepSeek => "DeepSeek",
            Self::OpenAi => "OpenAI",
        }
    }

    /// The fixed endpoint. Redirects are refused, so the key goes nowhere else.
    pub fn endpoint(self) -> &'static str {
        match self {
            Self::DeepSeek => "https://api.deepseek.com/chat/completions",
            Self::OpenAi => "https://api.openai.com/v1/chat/completions",
        }
    }

    pub fn credential(self) -> Credential {
        match self {
            Self::DeepSeek => Credential::DeepSeek,
            Self::OpenAi => Credential::OpenAi,
        }
    }
}

/// An API key the app keeps in the Windows Credential Manager, never in its
/// database, logs, prompts or command lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Credential {
    /// An Anthropic Console key, for Claude Code billed per request.
    Anthropic,
    /// An OpenAI platform key, for Codex or the OpenAI API billed per request.
    OpenAi,
    /// A DeepSeek platform key.
    DeepSeek,
}

impl Credential {
    pub const ALL: [Self; 3] = [Self::Anthropic, Self::OpenAi, Self::DeepSeek];

    /// Keep the original Credential Manager targets so saved keys survive the GetContext rename.
    pub fn target(self) -> &'static str {
        match self {
            Self::Anthropic => "intuitive-git-client/anthropic",
            Self::OpenAi => "intuitive-git-client/openai",
            Self::DeepSeek => "intuitive-git-client/deepseek",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    /// Claude Code signed in with a Claude subscription.
    ClaudeSubscription,
    /// Claude Code with the stored Anthropic key in its environment.
    ClaudeApiKey,
    /// Codex signed in with ChatGPT.
    CodexChatGpt,
    /// Codex with the stored OpenAI key in its environment.
    CodexApiKey,
    /// OpenCode with an explicit `provider/model`, through whatever account
    /// OpenCode has connected for that provider.
    OpenCode { model: String },
    /// A direct API call with the stored key.
    Api { service: Service, model: String },
}

pub const DEFAULT_DEEPSEEK_MODEL: &str = "deepseek-flash";

impl Route {
    pub fn key(&self) -> String {
        match self {
            Self::ClaudeSubscription => "claude-subscription".into(),
            Self::ClaudeApiKey => "claude-api-key".into(),
            Self::CodexChatGpt => "codex-chatgpt".into(),
            Self::CodexApiKey => "codex-api-key".into(),
            Self::OpenCode { model } => format!("opencode:{model}"),
            Self::Api { service, model } => format!("api:{}:{model}", service.key()),
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "claude-subscription" => Self::ClaudeSubscription,
            "claude-api-key" => Self::ClaudeApiKey,
            "codex-chatgpt" => Self::CodexChatGpt,
            "codex-api-key" => Self::CodexApiKey,
            _ => {
                if let Some(model) = key.strip_prefix("opencode:") {
                    opencode_model(model).then(|| Self::OpenCode {
                        model: model.into(),
                    })?
                } else {
                    let rest = key.strip_prefix("api:")?;
                    let (service, model) = rest.split_once(':')?;
                    let service = Service::from_key(service)?;
                    api_model(model).then(|| Self::Api {
                        service,
                        model: model.into(),
                    })?
                }
            }
        })
    }

    /// What each route has evidence for on Windows (docs/spikes/ai-commit/
    /// MODULAR-AI.md). Review needs reads confined to the checkout: Claude
    /// Code's `dontAsk` mode and OpenCode's permission rules do that; Codex's
    /// read-only sandbox refuses even checkout reads here, and a direct API
    /// has no tools.
    pub fn supports(&self, capability: Capability) -> bool {
        let review = matches!(
            capability,
            Capability::ReviewFindings | Capability::ReadingOrder
        );
        match self {
            Self::ClaudeSubscription | Self::ClaudeApiKey | Self::OpenCode { .. } => true,
            Self::CodexChatGpt | Self::CodexApiKey | Self::Api { .. } => !review,
        }
    }

    /// The key this route needs from the credential store, if any.
    pub fn credential(&self) -> Option<Credential> {
        match self {
            Self::ClaudeApiKey => Some(Credential::Anthropic),
            Self::CodexApiKey => Some(Credential::OpenAi),
            Self::Api { service, .. } => Some(service.credential()),
            _ => None,
        }
    }

    /// The program or API the app runs, as the UI names it.
    pub fn tool(&self) -> String {
        match self {
            Self::ClaudeSubscription | Self::ClaudeApiKey => "Claude Code".into(),
            Self::CodexChatGpt | Self::CodexApiKey => "Codex".into(),
            Self::OpenCode { .. } => "OpenCode".into(),
            Self::Api { service, .. } => format!("{} API", service.name()),
        }
    }

    /// Who receives the data the app sends.
    pub fn recipient(&self) -> String {
        match self {
            Self::ClaudeSubscription | Self::ClaudeApiKey => "Anthropic".into(),
            Self::CodexChatGpt | Self::CodexApiKey => "OpenAI".into(),
            Self::OpenCode { model } => opencode_recipient(model),
            Self::Api { service, .. } => service.name().into(),
        }
    }

    /// Which account pays, as plainly as the route lets the app know it.
    pub fn billing(&self) -> String {
        match self {
            Self::ClaudeSubscription => {
                "your Claude plan, or your organization’s, plus extra usage at API rates if that is on"
                    .into()
            }
            Self::ClaudeApiKey => "your Anthropic API key, billed per request".into(),
            Self::CodexChatGpt => {
                "your ChatGPT plan, plus any credits you added for extra usage".into()
            }
            Self::CodexApiKey => "your OpenAI API key, billed per request".into(),
            Self::OpenCode { model } => opencode_billing(model),
            Self::Api { service, .. } => {
                format!("your {} API key, billed per request", service.name())
            }
        }
    }

    /// The model, when the route names one. CLIs without one use their default.
    pub fn model(&self) -> Option<&str> {
        match self {
            Self::OpenCode { model } | Self::Api { model, .. } => Some(model),
            _ => None,
        }
    }
}

fn opencode_provider(model: &str) -> &str {
    model
        .split_once('/')
        .map_or(model, |(provider, _)| provider)
}

fn opencode_recipient(model: &str) -> String {
    match opencode_provider(model) {
        "opencode" | "opencode-go" => "OpenCode".into(),
        "anthropic" => "Anthropic".into(),
        "openai" => "OpenAI".into(),
        "deepseek" => "DeepSeek".into(),
        "google" => "Google".into(),
        other => format!("the {other} provider"),
    }
}

fn opencode_billing(model: &str) -> String {
    match opencode_provider(model) {
        "opencode-go" => "your OpenCode Go subscription".into(),
        "opencode" if model.ends_with("-free") => "OpenCode Zen’s free tier".into(),
        "opencode" => "your OpenCode Zen balance, billed per request".into(),
        other => format!(
            "the {other} account connected in OpenCode (a plan or an API key, as OpenCode is signed in)"
        ),
    }
}

/// `provider/model`, as `opencode models` lists them.
fn opencode_model(model: &str) -> bool {
    let Some((provider, name)) = model.split_once('/') else {
        return false;
    };
    (3..=128).contains(&model.len())
        && !provider.is_empty()
        && !name.is_empty()
        && provider
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
        && model.bytes().all(|b| {
            b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/' | b':' | b'@' | b'+')
        })
        && !model.starts_with('-')
}

fn api_model(model: &str) -> bool {
    (1..=96).contains(&model.len())
        && !model.starts_with('-')
        && model
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/' | b':'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_round_trip_and_reject_unknown_or_unsafe_values() {
        for route in [
            Route::ClaudeSubscription,
            Route::ClaudeApiKey,
            Route::CodexChatGpt,
            Route::CodexApiKey,
            Route::OpenCode {
                model: "opencode-go/deepseek-v4.1-flash".into(),
            },
            Route::Api {
                service: Service::DeepSeek,
                model: DEFAULT_DEEPSEEK_MODEL.into(),
            },
        ] {
            assert_eq!(Route::from_key(&route.key()), Some(route));
        }
        for bad in [
            "",
            "claude",
            "opencode:",
            "opencode:noslash",
            "opencode:-x/y",
            "opencode:a/b c",
            "api:deepseek:",
            "api:gateway:model",
            "api:openai:--model",
            "api:openai:a b",
        ] {
            assert_eq!(Route::from_key(bad), None, "{bad}");
        }
    }

    #[test]
    fn review_is_offered_only_where_reads_stay_in_the_checkout() {
        let codex = Route::CodexChatGpt;
        assert!(codex.supports(Capability::CommitDraft));
        assert!(!codex.supports(Capability::ReviewFindings));
        let api = Route::from_key("api:deepseek:deepseek-flash").unwrap();
        assert!(api.supports(Capability::PullRequestDraft));
        assert!(!api.supports(Capability::ReadingOrder));
        let opencode = Route::from_key("opencode:opencode-go/deepseek-v4.1-flash").unwrap();
        assert!(opencode.supports(Capability::ReviewFindings));
    }

    #[test]
    fn names_recipient_and_billing_without_guessing_unknown_accounts() {
        let go = Route::from_key("opencode:opencode-go/deepseek-v4.1-flash").unwrap();
        assert_eq!(go.recipient(), "OpenCode");
        assert_eq!(go.billing(), "your OpenCode Go subscription");
        let free = Route::from_key("opencode:opencode/iceman-free").unwrap();
        assert!(free.billing().contains("free"));
        let other = Route::from_key("opencode:anthropic/claude-haiku-5-5").unwrap();
        assert!(other.billing().contains("as OpenCode is signed in"));
        assert_eq!(
            Route::ClaudeApiKey.credential(),
            Some(Credential::Anthropic)
        );
        assert_eq!(Route::ClaudeSubscription.credential(), None);
        assert!(Route::CodexApiKey.billing().contains("billed per request"));
    }
}
