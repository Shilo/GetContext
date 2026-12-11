use igc_core::ai_commit::{
    CommitMessageRequest, DiffConsent, MAX_DIFF_BYTES, ManualFallback, Provider, ReviewKind,
    ReviewOutcome, ReviewRequest, generate_commit_message, review_changes,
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

fn review_request<'a>(input: &'a [u8], paths: &'a [String]) -> ReviewRequest<'a> {
    ReviewRequest {
        provider: Provider::ClaudeCode,
        consent: DiffConsent::GrantedFor(Provider::ClaudeCode),
        kind: ReviewKind::Findings,
        checkout: Path::new("unused"),
        input,
        paths,
        reviewed_claude_sha256: None,
    }
}

#[test]
fn review_needs_consent_claude_and_a_bounded_list_of_files() {
    let cancelled = AtomicBool::new(false);
    let paths = vec!["src/a.ts".to_owned()];
    let mut request = review_request(b"patch", &paths);
    request.consent = DiffConsent::NotGranted;
    assert_eq!(
        review_changes(request, &cancelled),
        Err(ManualFallback::ConsentRequired)
    );
    let mut request = review_request(b"patch", &paths);
    request.provider = Provider::Codex;
    request.consent = DiffConsent::GrantedFor(Provider::Codex);
    assert_eq!(
        review_changes(request, &cancelled),
        Err(ManualFallback::UnsupportedProvider)
    );
    assert_eq!(
        review_changes(review_request(b"patch", &paths), &AtomicBool::new(true)),
        Err(ManualFallback::Cancelled)
    );
    let large = vec![b'a'; MAX_DIFF_BYTES + 1];
    assert_eq!(
        review_changes(review_request(&large, &paths), &cancelled),
        Err(ManualFallback::DiffTooLarge)
    );
    assert_eq!(
        review_changes(review_request(b"patch", &[]), &cancelled),
        Err(ManualFallback::InvalidDiff)
    );
    for input in [b"" as &[u8], b" \n", b"a\0b", b"\xff"] {
        assert_eq!(
            review_changes(review_request(input, &paths), &cancelled),
            Err(ManualFallback::InvalidDiff)
        );
    }
}

/// The app's own review path against the installed Claude Code and its
/// login, in a disposable repository under %TEMP%. It calls the model once.
#[test]
#[ignore = "live: set IGC_LIVE_CLAUDE=1 and run with --ignored"]
fn live_claude_reviews_a_disposable_repository() {
    if std::env::var_os("IGC_LIVE_CLAUDE").is_none() {
        return;
    }
    let repo = tempfile::Builder::new()
        .prefix("igc-review-app-")
        .tempdir()
        .unwrap();
    let git = |args: &[&str]| {
        let status = std::process::Command::new("git")
            .args([
                "-c",
                "core.autocrlf=false",
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.invalid",
            ])
            .args(args)
            .current_dir(repo.path())
            .env("GIT_OPTIONAL_LOCKS", "0")
            .status()
            .unwrap();
        assert!(status.success());
    };
    git(&["init", "-q", "-b", "main"]);
    std::fs::create_dir(repo.path().join("src")).unwrap();
    let before = "export const isEmpty = (lines: unknown[]) => lines.length === 0;\n";
    std::fs::write(repo.path().join("src/cart.ts"), before).unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "Start"]);
    std::fs::write(
        repo.path().join("src/cart.ts"),
        "export const isEmpty = (lines: unknown[]) => lines.length = 0;\n",
    )
    .unwrap();
    let snapshot = || {
        let mut files: Vec<_> = walk(repo.path())
            .into_iter()
            .map(|path| (std::fs::read(&path).unwrap(), path))
            .collect();
        files.sort_by(|a, b| a.1.cmp(&b.1));
        files
    };
    let start = snapshot();
    let input = b"Files to review (1):\n- src/cart.ts\n\ndiff --git a/src/cart.ts b/src/cart.ts\n--- a/src/cart.ts\n+++ b/src/cart.ts\n@@ -1 +1 @@\n-export const isEmpty = (lines: unknown[]) => lines.length === 0;\n+export const isEmpty = (lines: unknown[]) => lines.length = 0;\n";
    let paths = vec!["src/cart.ts".to_owned()];
    let started = std::time::Instant::now();
    let outcome = review_changes(
        ReviewRequest {
            checkout: repo.path(),
            ..review_request(input, &paths)
        },
        &AtomicBool::new(false),
    );
    eprintln!("review in {:?}: {outcome:?}", started.elapsed());
    let Ok(ReviewOutcome::Findings { findings }) = outcome else {
        panic!("no findings: {outcome:?}")
    };
    assert!(findings.iter().any(|finding| finding.path == "src/cart.ts"));
    assert!(start == snapshot(), "the repository changed");
}

fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(walk(&path));
        } else {
            out.push(path);
        }
    }
    out
}
