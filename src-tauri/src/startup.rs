//! Everything between the double-click and the window. A release build has no
//! console, so a problem here has to be explained in a native dialog.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use getcontext_core::store::{OpenProblem, Store, set_aside};
use tauri::webview::PageLoadEvent;
use tauri::{App, PhysicalPosition, PhysicalSize, WebviewWindow, WebviewWindowBuilder};

use super::catalog::shown_path;
use super::diagnostics;

const RELEASES: &str = "https://github.com/Shilo/GetContext/releases";

/// A question with one way forward. Declining it quits.
#[derive(Debug, Eq, PartialEq)]
struct Question {
    title: &'static str,
    text: String,
    accept: &'static str,
}

/// Opens the app's state, asking what to do when that fails. None means that
/// the user chose to quit.
pub fn open_store(app_data: &Path) -> Option<Store> {
    open_with(app_data, ask, || {
        let _ = super::shell::open_with_windows(RELEASES);
    })
}

fn open_with(
    app_data: &Path,
    mut ask: impl FnMut(&Question) -> bool,
    get_newer: impl FnOnce(),
) -> Option<Store> {
    let path = app_data.join("state.db");
    let shown = shown_path(&path);
    loop {
        let (problem, reason) = match std::fs::create_dir_all(app_data) {
            Err(error) => (OpenProblem::Unavailable, error.to_string()),
            Ok(()) => match Store::open(&path) {
                Ok(store) => return Some(store),
                Err(error) => (error.problem(), error.to_string()),
            },
        };
        // The technical reason is for the log. The dialog says what to do.
        diagnostics::note("state", &format!("{problem:?}: {reason}"));
        let question = question(problem, &shown);
        if !ask(&question) {
            return None;
        }
        match problem {
            OpenProblem::Newer => {
                get_newer();
                return None;
            }
            OpenProblem::Corrupt => {
                if let Err(error) = set_aside(&path, &diagnostics::stamp()) {
                    diagnostics::note("state", &format!("set aside: {error}"));
                    let retry = Question {
                        title: "GetContext can’t replace its saved data",
                        text: format!(
                            "The damaged file could not be renamed. Close programs that may use it, then try again.\n\n{shown}"
                        ),
                        accept: "Try again",
                    };
                    if !ask(&retry) {
                        return None;
                    }
                }
            }
            OpenProblem::Locked | OpenProblem::Unavailable => {}
        }
    }
}

fn question(problem: OpenProblem, path: &str) -> Question {
    match problem {
        OpenProblem::Corrupt => Question {
            title: "GetContext can’t read its saved data",
            text: format!(
                "The file with your folder list, review marks and notes is damaged. You can start fresh: the damaged file is kept beside the new one under another name. Your repositories are not affected.\n\n{path}"
            ),
            accept: "Start fresh",
        },
        OpenProblem::Newer => Question {
            title: "This data needs a newer GetContext",
            text: format!(
                "A newer version of GetContext wrote your saved data, and this version can’t read it. Install the newer version to continue. Nothing was changed.\n\n{path}"
            ),
            accept: "Get the newer version",
        },
        OpenProblem::Locked => Question {
            title: "GetContext’s saved data is in use",
            text: format!(
                "Another program is using this file, such as a second copy of GetContext or a backup. Close it, then try again.\n\n{path}"
            ),
            accept: "Try again",
        },
        OpenProblem::Unavailable => Question {
            title: "GetContext can’t open its saved data",
            text: format!(
                "Check that you may write to this folder and that the drive has free space, then try again.\n\n{path}"
            ),
            accept: "Try again",
        },
    }
}

/// Creates the main window from the configuration.
pub fn open_window(app: &App) -> tauri::Result<()> {
    let config = &app.config().app.windows[0];
    let mut window = WebviewWindowBuilder::from_config(app.handle(), config)?;
    // A reload drops unsent drafts and AI results. Development needs it.
    if keeps_page() {
        let loaded = Arc::new(AtomicBool::new(false));
        let finished = loaded.clone();
        window = window
            .initialization_script(include_str!("browser-keys.js"))
            .on_page_load(move |_, page| {
                if page.event() == PageLoadEvent::Finished && page.url().scheme() != "about" {
                    finished.store(true, Relaxed);
                }
            })
            .on_navigation(move |_| !loaded.load(Relaxed));
    }
    let window = window.build()?;
    if let Err(error) = keep_in_reach(&window) {
        diagnostics::note("window", &error.to_string());
    }
    Ok(())
}

/// The window comes back where it was closed, but that monitor can be gone.
fn keep_in_reach(window: &WebviewWindow) -> tauri::Result<()> {
    if window.is_maximized()? {
        return Ok(());
    }
    let area = |at: PhysicalPosition<i32>, size: PhysicalSize<u32>| Area {
        x: at.x,
        y: at.y,
        width: size.width as i32,
        height: size.height as i32,
    };
    let (outer, inner) = (window.outer_size()?, window.inner_size()?);
    let mut monitors = window.available_monitors()?;
    monitors.splice(0..0, window.primary_monitor()?);
    let screens: Vec<Area> = monitors
        .iter()
        .map(|monitor| area(monitor.work_area().position, monitor.work_area().size))
        .collect();
    if let Some(to) = back_in_reach(area(window.outer_position()?, outer), &screens) {
        window.set_size(PhysicalSize::new(
            to.width - (outer.width - inner.width) as i32,
            to.height - (outer.height - inner.height) as i32,
        ))?;
        window.set_position(PhysicalPosition::new(to.x, to.y))?;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Area {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

/// Where a window goes that is larger than all screens together, or shows too
/// little of its title bar to drag it back: to the middle of the first screen.
/// None leaves it where the user put it.
fn back_in_reach(window: Area, screens: &[Area]) -> Option<Area> {
    /// Windows' invisible frame lies past the edge of a snapped window.
    const FRAME: i32 = 16;
    const GRIP: i32 = 100;
    let main = screens.first()?;
    let grip = screens.iter().any(|screen| {
        let shown = (window.x + window.width).min(screen.x + screen.width) - window.x.max(screen.x);
        shown >= GRIP
            && window.y >= screen.y - FRAME
            && window.y <= screen.y + screen.height - GRIP / 2
    });
    let span = |start: fn(&Area) -> i32, length: fn(&Area) -> i32| {
        let end = screens.iter().map(|screen| start(screen) + length(screen));
        end.max().unwrap_or_default() - screens.iter().map(start).min().unwrap_or_default()
    };
    let fits = window.width <= span(|screen| screen.x, |screen| screen.width) + 2 * FRAME
        && window.height <= span(|screen| screen.y, |screen| screen.height) + 2 * FRAME;
    if grip && fits {
        return None;
    }
    let (width, height) = (window.width.min(main.width), window.height.min(main.height));
    Some(Area {
        x: main.x + (main.width - width) / 2,
        y: main.y + (main.height - height) / 2,
        width,
        height,
    })
}

fn keeps_page() -> bool {
    if cfg!(any(debug_assertions, feature = "fixture-profile")) {
        return std::env::var_os("GETCONTEXT_TEST_KEEP_PAGE").is_some();
    }
    true
}

pub fn explain_no_window(error: &tauri::Error) {
    diagnostics::note("window", &error.to_string());
    tell(
        "GetContext can’t open its window",
        "Install or repair the Microsoft Edge WebView2 Runtime, then start GetContext again.",
    );
}

pub fn explain_crash() {
    let log = diagnostics::folder().map_or_else(String::new, |folder| {
        format!("\n\nThe log is in {}", shown_path(folder))
    });
    let text = format!(
        "Something went wrong and GetContext had to stop. Your repositories and saved notes are not affected. Start it again to continue.{log}"
    );
    // The dialog runs its own message loop. Keep that off the thread that is
    // in the middle of failing.
    let _ = std::thread::spawn(move || tell("GetContext stopped", &text)).join();
}

#[cfg(any(windows, target_os = "macos"))]
fn ask(question: &Question) -> bool {
    let accept = question.accept.to_owned();
    let answer = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Warning)
        .set_title(question.title)
        .set_description(&question.text)
        .set_buttons(rfd::MessageButtons::OkCancelCustom(
            accept.clone(),
            "Quit".into(),
        ))
        .show();
    matches!(answer, rfd::MessageDialogResult::Ok)
        || matches!(answer, rfd::MessageDialogResult::Custom(choice) if choice == accept)
}

#[cfg(any(windows, target_os = "macos"))]
fn tell(title: &str, text: &str) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title(title)
        .set_description(text)
        .show();
}

#[cfg(not(any(windows, target_os = "macos")))]
fn ask(question: &Question) -> bool {
    eprintln!("{}: {}", question.title, question.text);
    false
}

#[cfg(not(any(windows, target_os = "macos")))]
fn tell(title: &str, text: &str) {
    eprintln!("{title}: {text}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Folder(std::path::PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!(
                "getcontext-startup-{name}-{}-{}",
                std::process::id(),
                diagnostics::stamp()
            ));
            fs::create_dir(&folder).unwrap();
            // Spelled with the prefix that no text may show.
            Self(folder.canonicalize().unwrap())
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_window_saved_on_a_monitor_that_is_gone_comes_back_in_reach() {
        let area = |x, y, width, height| Area {
            x,
            y,
            width,
            height,
        };
        let main = area(0, 0, 1920, 1032);
        let left = area(-2560, 0, 2560, 1400);
        let one = |window| back_in_reach(window, &[main]);

        // Snapped to the left half of a right monitor, only its invisible
        // frame still touches the main one.
        assert_eq!(one(area(1912, 0, 976, 1049)), Some(area(472, 0, 976, 1032)));
        assert_eq!(
            one(area(300, 1072, 1111, 777)),
            Some(area(404, 127, 1111, 777))
        );
        assert_eq!(
            one(area(300, -760, 1111, 777)),
            Some(area(404, 127, 1111, 777))
        );
        // Sized for a larger monitor, its buttons would be out of view.
        assert_eq!(one(area(78, 78, 3000, 1800)), Some(main));

        // These places are the user's choice.
        for kept in [
            area(211, 133, 1111, 777),
            area(-8, 0, 976, 1040),
            area(-8, -8, 1936, 1048),
            area(1500, 200, 1111, 777),
            area(-900, 500, 1111, 777),
        ] {
            assert_eq!(one(kept), None, "{kept:?}");
        }
        for kept in [area(-2400, 120, 1111, 777), area(-1500, 40, 2800, 900)] {
            assert_eq!(back_in_reach(kept, &[main, left]), None, "{kept:?}");
            assert!(one(kept).is_some(), "{kept:?}");
        }
        assert_eq!(back_in_reach(main, &[]), None);
    }

    #[test]
    fn damaged_data_is_kept_only_when_the_user_starts_fresh() {
        let folder = Folder::new("corrupt");
        let damaged = "damaged ".repeat(200);
        fs::write(folder.0.join("state.db"), &damaged).unwrap();

        let mut asked = Vec::new();
        let quit = open_with(
            &folder.0,
            |question| {
                assert!(question.text.contains("state.db") && !question.text.contains(r"\\?\"));
                assert!(
                    !question.text.contains("not a database"),
                    "{}",
                    question.text
                );
                asked.push(question.accept);
                false
            },
            || panic!("not a version problem"),
        );
        assert!(quit.is_none());
        assert_eq!(asked, ["Start fresh"]);
        assert_eq!(
            fs::read_to_string(folder.0.join("state.db")).unwrap(),
            damaged
        );

        let store = open_with(&folder.0, |_| true, || panic!("not a version problem")).unwrap();
        assert!(store.roots().unwrap().is_empty());
        let kept = fs::read_dir(&folder.0)
            .unwrap()
            .flatten()
            .find(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("state.db.corrupt-")
            })
            .unwrap();
        assert_eq!(fs::read_to_string(kept.path()).unwrap(), damaged);
    }

    #[test]
    fn each_problem_offers_its_own_way_forward() {
        for (problem, accept, says) in [
            (
                OpenProblem::Corrupt,
                "Start fresh",
                "the damaged file is kept",
            ),
            (
                OpenProblem::Newer,
                "Get the newer version",
                "Nothing was changed",
            ),
            (OpenProblem::Locked, "Try again", "Another program is using"),
            (OpenProblem::Unavailable, "Try again", "free space"),
        ] {
            let question = question(problem, r"C:\data\state.db");
            assert_eq!(question.accept, accept);
            assert!(question.text.contains(says));
            assert!(question.text.ends_with(r"C:\data\state.db"));
        }
    }

    #[test]
    fn an_unusable_folder_can_be_retried() {
        let folder = Folder::new("retry");
        let data = folder.0.join("data");
        fs::write(&data, "a file is in the way").unwrap();
        let mut tries = 0;
        let store = open_with(
            &data,
            |question| {
                assert_eq!(question.accept, "Try again");
                tries += 1;
                if tries == 2 {
                    fs::remove_file(&data).unwrap();
                }
                true
            },
            || panic!("not a version problem"),
        );
        assert!(store.is_some());
        assert_eq!(tries, 2);
    }
}
