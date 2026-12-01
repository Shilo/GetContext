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
