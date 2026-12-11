use igc_core::ai_commit::{
    CommitMessageRequest, DiffConsent, MAX_DIFF_BYTES, ManualFallback, Provider,
    generate_commit_message,
};
use std::path::Path;
use std::sync::atomic::AtomicBool;

fn request(diff: &[u8]) -> CommitMessageRequest<'_> {
    CommitMessageRequest {
        provider: Provider::ClaudeCode,
        consent: DiffConsent::GrantedFor(Provider::ClaudeCode),
        checkout: Path::new("unused"),
        diff,
        reviewed_claude_sha256: None,
    }
}

#[test]
fn requires_provider_specific_consent_and_keeps_codex_gated() {
    let cancelled = AtomicBool::new(false);
    let mut request = request(b"synthetic");
    request.provider = Provider::Codex;
    assert_eq!(
        generate_commit_message(request, &cancelled),
        Err(ManualFallback::ConsentRequired)
    );
    let mut request = self::request(b"synthetic");
    request.provider = Provider::Codex;
    request.consent = DiffConsent::GrantedFor(Provider::Codex);
    assert_eq!(
        generate_commit_message(request, &cancelled),
        Err(ManualFallback::UnsupportedProvider)
    );
}

#[test]
fn rejects_pre_cancelled_oversized_and_invalid_requests() {
    let diff = vec![b'a'; MAX_DIFF_BYTES + 1];
    assert_eq!(
        generate_commit_message(request(&diff), &AtomicBool::new(true)),
        Err(ManualFallback::Cancelled)
    );
    let cancelled = AtomicBool::new(false);
    assert_eq!(
        generate_commit_message(request(&diff), &cancelled),
        Err(ManualFallback::DiffTooLarge)
    );
    for diff in [b"" as &[u8], b" \r\n", b"contains\0nul", b"\xff"] {
        assert_eq!(
            generate_commit_message(request(diff), &cancelled),
            Err(ManualFallback::InvalidDiff)
        );
    }
}

/// The production path against the installed Claude Code and its own login,
/// on a synthetic patch in a fresh temp folder. It calls the model once.
#[test]
#[ignore = "live: set IGC_LIVE_CLAUDE=1 and run with --ignored"]
fn live_claude_drafts_from_a_synthetic_patch() {
    if std::env::var_os("IGC_LIVE_CLAUDE").is_none() {
        return;
    }
    assert_eq!(
        igc_core::ai_commit::proven_provider(),
        Some(Provider::ClaudeCode)
    );
    let checkout = tempfile::tempdir().unwrap();
    let diff = b"diff --git a/theme.txt b/theme.txt\n--- a/theme.txt\n+++ b/theme.txt\n@@ -1 +1 @@\n-theme=dark\n+theme=lavender\n";
    let started = std::time::Instant::now();
    let draft = generate_commit_message(request_in(checkout.path(), diff), &AtomicBool::new(false));
    eprintln!("draft in {:?}: {draft:?}", started.elapsed());
    assert!(draft.unwrap().to_lowercase().contains("lavender"));
    assert_eq!(std::fs::read_dir(checkout.path()).unwrap().count(), 0);
}

fn request_in<'a>(checkout: &'a Path, diff: &'a [u8]) -> CommitMessageRequest<'a> {
    CommitMessageRequest {
        checkout,
        ..request(diff)
    }
}
