use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};

use getcontext_core::git::branches::Seen;
use getcontext_core::git::worktree_files::{
    DiscardFile, DiscardUndo, IgnoreScope, Stash, checkout_file,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use super::catalog::{for_checkout, for_checkout_write};
use super::review::{blocking, string_error};

/// Discards that can be undone in this run, oldest first.
static UNDOS: LazyLock<Mutex<VecDeque<Undo>>> = LazyLock::new(Mutex::default);
static NEXT_UNDO: AtomicU64 = AtomicU64::new(1);
const UNDO_LIMIT: usize = 50;

#[derive(Clone)]
struct Undo {
    token: String,
    checkout_id: String,
    discard: DiscardUndo,
}

fn undos() -> MutexGuard<'static, VecDeque<Undo>> {
    UNDOS.lock().unwrap_or_else(|error| error.into_inner())
}

#[derive(Serialize)]
pub struct DiscardResult {
    discarded: usize,
    recycled: usize,
    undo: Option<String>,
}

#[tauri::command]
pub async fn discard_files(
    app: AppHandle,
    checkout_id: String,
    seen: Seen,
    files: Vec<DiscardFile>,
) -> Result<DiscardResult, String> {
    blocking(move || {
        // The Recycle Bin restores to the place an item came from. The user's
        // own folder is one they find, on a drive that has a bin.
        let home = app
            .path()
            .home_dir()
            .map_err(|_| "The app could not find your user folder, so nothing was discarded.")?;
        for_checkout_write(&app, &checkout_id, |git, checkout| {
            let state = git
                .seen_state(&checkout.root, &seen)
                .map_err(string_error)?;
            let done = git
                .discard_files(&state, &files, &home)
                .map_err(string_error)?;
            let token = NEXT_UNDO.fetch_add(1, Ordering::Relaxed).to_string();
            let mut undos = undos();
            if undos.len() >= UNDO_LIMIT {
                undos.pop_front();
            }
            undos.push_back(Undo {
                token: token.clone(),
                checkout_id: checkout_id.clone(),
                discard: done.undo,
            });
            Ok(DiscardResult {
                discarded: done.discarded,
                recycled: done.recycled,
                undo: Some(token),
            })
        })
    })
    .await
}

#[derive(Serialize)]
pub struct UndoResult {
    restored: usize,
}

#[tauri::command]
pub async fn undo_discard(
    app: AppHandle,
    checkout_id: String,
    token: String,
) -> Result<UndoResult, String> {
    blocking(move || {
        for_checkout_write(&app, &checkout_id, |git, _| {
            let undo = undos()
                .iter()
                .find(|undo| undo.token == token && undo.checkout_id == checkout_id)
                .cloned()
                .ok_or(
                    "This discard can no longer be undone here. The files are in the Recycle Bin.",
                )?;
            let restored = git.undo_discard(&undo.discard).map_err(string_error)?;
            undos().retain(|undo| undo.token != token);
            Ok(UndoResult { restored })
        })
    })
    .await
}

#[tauri::command]
pub async fn ignore_path(
    app: AppHandle,
    checkout_id: String,
    path: String,
    scope: IgnoreScope,
) -> Result<(), String> {
    blocking(move || {
        for_checkout_write(&app, &checkout_id, |git, checkout| {
            git.ignore_path(&checkout.root, &path, scope)
                .map_err(string_error)
        })
    })
    .await
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Editor {
    VsCode,
    Cursor,
}

#[tauri::command]
pub async fn open_in_editor(
    app: AppHandle,
    checkout_id: String,
    path: String,
    line: Option<u32>,
    tool: Option<Editor>,
) -> Result<(), String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |_, checkout| {
            let file = checkout_file(&checkout.root, &path).map_err(string_error)?;
            launch::open(&file, line, tool)
        })
    })
    .await
}

#[tauri::command]
pub async fn reveal_file(app: AppHandle, checkout_id: String, path: String) -> Result<(), String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |_, checkout| {
            let file = checkout_file(&checkout.root, &path).map_err(string_error)?;
            launch::reveal(&file)
        })
    })
    .await
}

/// Files that are run rather than read, whatever opens them.
#[cfg_attr(not(windows), allow(dead_code))]
const PROGRAMS: [&str; 17] = [
    "appref-ms",
    "com",
    "cpl",
    "dll",
    "exe",
    "hta",
    "jar",
    "lnk",
    "msc",
    "msi",
    "msix",
    "msp",
    "pif",
    "scf",
    "scr",
    "sys",
    "url",
];

/// What the system's default program may open when no editor is installed.
/// Windows runs many text files, such as .js, .py and .reg, so this lists
/// what is known to be only shown. Everything else is revealed in Explorer.
#[cfg_attr(not(windows), allow(dead_code))]
const SHOWN: [&str; 47] = [
    "avif", "bmp", "c", "cc", "conf", "cpp", "cs", "css", "csv", "diff", "gif", "go", "h", "hpp",
    "ico", "ini", "java", "jpeg", "jpg", "json", "jsonc", "jsx", "kt", "less", "log", "markdown",
    "md", "mdx", "patch", "pdf", "png", "rs", "rst", "scss", "sql", "svelte", "swift", "toml",
    "ts", "tsv", "tsx", "txt", "vue", "webp", "xml", "yaml", "yml",
];

#[derive(Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
enum Way {
    Editor,
    DefaultProgram,
    Reveal,
}

#[cfg_attr(not(windows), allow(dead_code))]
fn way(file: &Path, editor: bool) -> Way {
    let extension = file
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let listed = |list: &[&str]| list.contains(&extension.as_str());
    if listed(&PROGRAMS) {
        Way::Reveal
    } else if editor {
        Way::Editor
    } else if listed(&SHOWN) {
        Way::DefaultProgram
    } else {
        Way::Reveal
    }
}

/// `--goto` takes `file:line`. An editor reads the file and never runs it.
#[cfg_attr(not(windows), allow(dead_code))]
fn editor_arguments(file: &str, line: Option<u32>) -> [String; 2] {
    let place = match line {
        Some(line) if line > 0 => format!("{file}:{line}"),
        _ => file.to_owned(),
    };
    ["--goto".into(), place]
}

#[cfg(windows)]
mod launch {
    use super::super::actions::{HandoffTool, explorer_argument, handoff_program};
    use super::super::catalog::shown_path;
    use super::{Editor, Way, editor_arguments, way};
    use std::os::windows::process::CommandExt;
    use std::path::Path;
    use std::process::Command;

    pub fn open(file: &Path, line: Option<u32>, tool: Option<Editor>) -> Result<(), String> {
        let program = |editor| {
            handoff_program(match editor {
                Editor::VsCode => HandoffTool::VsCode,
                Editor::Cursor => HandoffTool::Cursor,
            })
        };
        let editor = match tool {
            Some(tool) => Some(
                program(tool)
                    .ok_or("This editor could not be found in its standard Windows locations.")?,
            ),
            None => program(Editor::VsCode).or_else(|| program(Editor::Cursor)),
        };
        match (way(file, editor.is_some()), editor) {
            (Way::Editor, Some(editor)) => start(
                Command::new(editor).args(editor_arguments(&shown_path(file), line)),
                "open the editor",
            ),
            (Way::DefaultProgram, _) => start(
                explorer()?.raw_arg(explorer_argument(&shown_path(file))),
                "open the file",
            ),
            _ => reveal(file),
        }
    }

    pub fn reveal(file: &Path) -> Result<(), String> {
        // Explorer takes the quotes only around the path. A Windows file name
        // cannot contain one.
        let argument = format!("/select,\"{}\"", shown_path(file));
        start(explorer()?.raw_arg(argument), "open Explorer")
    }

    fn explorer() -> Result<Command, String> {
        handoff_program(HandoffTool::Explorer)
            .map(Command::new)
            .ok_or_else(|| "Windows Explorer could not be found.".into())
    }

    fn start(command: &mut Command, what: &str) -> Result<(), String> {
        command
            .spawn()
            .map(|_| ())
            .map_err(|_| format!("The app could not {what}. Check that it is installed."))
    }
}

#[cfg(not(windows))]
mod launch {
    use super::Editor;
    use std::path::Path;

    pub fn open(_: &Path, _: Option<u32>, _: Option<Editor>) -> Result<(), String> {
        Err("Opening files is available on Windows.".into())
    }

    pub fn reveal(_: &Path) -> Result<(), String> {
        Err("Opening files is available on Windows.".into())
    }
}

#[tauri::command]
pub async fn stash_list(app: AppHandle, checkout_id: String) -> Result<Vec<Stash>, String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |git, checkout| {
            git.stash_list(&checkout.root).map_err(string_error)
        })
    })
    .await
}

#[derive(Serialize)]
pub struct StashMade {
    oid: String,
}

#[tauri::command]
pub async fn stash_changes(
    app: AppHandle,
    checkout_id: String,
    seen: Seen,
    message: Option<String>,
) -> Result<StashMade, String> {
    blocking(move || {
        for_checkout_write(&app, &checkout_id, |git, checkout| {
            let state = git
                .seen_state(&checkout.root, &seen)
                .map_err(string_error)?;
            git.stash_changes(&state, message.as_deref())
                .map(|oid| StashMade { oid })
                .map_err(string_error)
        })
    })
    .await
}

#[derive(Serialize)]
pub struct StashApplied {
    kept: bool,
}

#[tauri::command]
pub async fn apply_stash(
    app: AppHandle,
    checkout_id: String,
    seen: Seen,
    oid: String,
) -> Result<StashApplied, String> {
    blocking(move || {
        for_checkout_write(&app, &checkout_id, |git, checkout| {
            let state = git
                .seen_state(&checkout.root, &seen)
                .map_err(string_error)?;
            git.apply_stash(&state, &oid)
                .map(|kept| StashApplied { kept })
                .map_err(string_error)
        })
    })
    .await
}

#[derive(Serialize)]
pub struct StashDropped {
    restore: String,
}

#[tauri::command]
pub async fn drop_stash(
    app: AppHandle,
    checkout_id: String,
    oid: String,
) -> Result<StashDropped, String> {
    blocking(move || {
        for_checkout_write(&app, &checkout_id, |git, checkout| {
            git.drop_stash(&checkout.root, &oid).map_err(string_error)
        })?;
        Ok(StashDropped { restore: oid })
    })
    .await
}

#[tauri::command]
pub async fn restore_stash(
    app: AppHandle,
    checkout_id: String,
    oid: String,
    message: String,
) -> Result<(), String> {
    blocking(move || {
        for_checkout_write(&app, &checkout_id, |git, checkout| {
            git.restore_stash(&checkout.root, &oid, &message)
                .map_err(string_error)
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_that_runs_is_opened_with_the_default_program() {
        for name in ["a.exe", "a.LNK", "a.msi", "a.url", "a.hta"] {
            assert_eq!(way(Path::new(name), true), Way::Reveal, "{name}");
        }
        for name in [
            "a.bat",
            "a.cmd",
            "a.ps1",
            "a.js",
            "a.vbs",
            "a.py",
            "a.sh",
            "a.reg",
            "a.html",
            "Makefile",
            ".env",
            "a.unknown",
        ] {
            assert_eq!(way(Path::new(name), true), Way::Editor, "{name}");
            assert_eq!(way(Path::new(name), false), Way::Reveal, "{name}");
        }
        assert_eq!(way(Path::new("a.TS"), true), Way::Editor);
        assert_eq!(way(Path::new("a.txt"), false), Way::DefaultProgram);
    }

    #[test]
    fn an_editor_gets_one_argument_for_the_place() {
        let file = r"C:\web app\--x & y.ts";
        assert_eq!(
            editor_arguments(file, Some(12)),
            ["--goto".to_owned(), format!("{file}:12")]
        );
        assert_eq!(editor_arguments(file, None)[1], file);
        assert_eq!(editor_arguments(file, Some(0))[1], file);
    }
}
