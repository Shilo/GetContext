use std::path::Path;

use getcontext_core::repositories::{
    AgentTool, ToolSignatures, Worktree, parse_submodule_config, parse_worktree_porcelain,
};

#[cfg(windows)]
const ROOT: &str = "C:/fixture";
#[cfg(not(windows))]
const ROOT: &str = "/fixture";
const SHA256: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[test]
fn parses_opaque_nul_delimited_fields_without_unescaping_them() {
    let output = format!(
        "worktree {ROOT}/bare.git\0bare\0\0\
         worktree {ROOT}/linked café\0HEAD {SHA256}\0detached\0\
         locked line one\nline two \\ \"quoted\"\0prunable\0future value\0\0\
         worktree {ROOT}/custom\0HEAD {SHA256}\0branch refs/custom/seed\0locked\0\0"
    );
    let trees = parse_worktree_porcelain(output.as_bytes()).unwrap();
    assert!(trees[0].bare && trees[0].is_main);
    assert_eq!(trees[0].head, None);
    let linked = &trees[1];
    assert_eq!(linked.path, Path::new(&format!("{ROOT}/linked café")));
    assert_eq!(linked.head.as_deref(), Some(SHA256));
    assert!(linked.detached && linked.locked && linked.prunable);
    assert_eq!(
        linked.lock_reason.as_deref(),
        Some("line one\nline two \\ \"quoted\"")
    );
    assert_eq!(linked.prune_reason, None);
    assert_eq!(trees[2].branch.as_deref(), Some("refs/custom/seed"));
    assert!(trees[2].locked);
    assert_eq!(trees[2].lock_reason, None);
}

#[test]
fn rejects_every_truncated_prefix_of_a_record_and_contradictory_state() {
    let record = format!("worktree {ROOT}/räpo\0HEAD {SHA256}\0branch refs/heads/main\0\0");
    for length in 1..record.len() {
        assert!(parse_worktree_porcelain(&record.as_bytes()[..length]).is_err());
    }
    for fields in [
        format!("HEAD {SHA256}\0detached\0branch refs/heads/main\0"),
        format!("HEAD {SHA256}\0HEAD {SHA256}\0detached\0"),
        format!("HEAD {SHA256}\0branch refs/heads/\0"),
        "HEAD bad\0detached\0".to_owned(),
        "bare true\0".to_owned(),
    ] {
        assert!(
            parse_worktree_porcelain(format!("worktree {ROOT}\0{fields}\0").as_bytes()).is_err()
        );
    }
    assert!(parse_worktree_porcelain(b"worktree relative\0bare\0\0").is_err());
}

#[cfg(windows)]
#[test]
fn keeps_unc_server_and_share_roots() {
    use std::path::{Component, Prefix};

    for (path, verbatim) in [
        ("//server/share/folder with spaces", false),
        (r"\\?\UNC\server\share\folder with spaces", true),
    ] {
        let result =
            parse_worktree_porcelain(format!("worktree {path}\0bare\0\0").as_bytes()).unwrap();
        assert_eq!(result[0].path, Path::new(path));
        let Some(Component::Prefix(prefix)) = result[0].path.components().next() else {
            panic!("UNC prefix was lost");
        };
        assert_eq!(prefix.kind().is_verbatim(), verbatim);
        match prefix.kind() {
            Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
                assert_eq!(server, "server");
                assert_eq!(share, "share");
            }
            other => panic!("expected UNC, got {other:?}"),
        }
    }
}

#[test]
fn config_paths_keep_git_subsection_names_and_value_whitespace() {
    let config = "submodule.Team.Engine.path\nfolder/space \0include.path\n../other\0\
                  submodule.Team.Engine.url\nhttps://example.invalid\0core.enabled\0";
    let modules = parse_submodule_config(config.as_bytes()).unwrap();
    assert_eq!(modules.len(), 1);
    assert_eq!(modules[0].name, "Team.Engine");
    assert_eq!(modules[0].path, Path::new("folder/space "));
    for malformed in [
        "submodule.one.path\n",
        "submodule.one.path\0",
        "submodule.one.path\n\0",
        "submodule.one.path\ninside/../../outside\0",
        "submodule.one.path\n/absolute\0",
    ] {
        assert!(parse_submodule_config(malformed.as_bytes()).is_err());
    }
}

#[test]
fn tool_labels_use_component_boundaries_and_custom_branch_prefixes() {
    let mut tree = Worktree {
        path: Path::new(ROOT).join("section.codex/worktrees/tree"),
        ..Worktree::default()
    };
    let tools = ToolSignatures {
        branch_prefixes: vec![("assistant/".into(), AgentTool::Copilot)],
        ..ToolSignatures::default()
    };
    assert_eq!(tools.label(&tree), None);
    tree.branch = Some("assistant/feature".into());
    assert_eq!(tools.label(&tree), Some(AgentTool::Copilot));
    tree.path = Path::new(ROOT).join(".t3-worktrees/session");
    assert_eq!(tools.label(&tree), Some(AgentTool::T3Code));
    tree.is_main = true;
    assert_eq!(tools.label(&tree), Some(AgentTool::Copilot));
}
