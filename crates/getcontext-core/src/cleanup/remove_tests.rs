use super::*;
use std::fs::{self, OpenOptions};
use std::os::windows::fs::{OpenOptionsExt, symlink_file};
use std::process::Command;
use std::thread;
use tempfile::{Builder, TempDir};
use windows_sys::Wdk::Storage::FileSystem::{
    FILE_RENAME_POSIX_SEMANTICS, FILE_RENAME_REPLACE_IF_EXISTS,
};
use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FileRenameInfoEx,
};

const SENTINEL: &[u8] = b"unique data outside the artifact root";

struct Fixture {
    temp: TempDir,
    manifest: TrustedArtifactManifest,
}

impl Fixture {
    fn new(paths: &[(&str, &[u8])]) -> Self {
        let temp = Builder::new()
            .prefix("getcontext-cleanup-remove-")
            .tempdir()
            .unwrap();
        let root = temp.path().join("artifacts");
        fs::create_dir(&root).unwrap();
        fs::create_dir(temp.path().join("precious")).unwrap();
        fs::write(temp.path().join(r"precious\sentinel"), SENTINEL).unwrap();
        let mut manifest = TrustedArtifactManifest {
            root_identity: id(&root),
            root,
            directories: BTreeMap::new(),
            files: BTreeMap::new(),
        };
        for (name, bytes) in paths {
            let rel = Path::new(name);
            let file = manifest.root.join(rel);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, bytes).unwrap();
            for parent in rel
                .ancestors()
                .skip(1)
                .take_while(|p| !p.as_os_str().is_empty())
            {
                manifest
                    .directories
                    .insert(parent.to_owned(), id(&manifest.root.join(parent)));
            }
            manifest.files.insert(
                rel.to_owned(),
                ArtifactFile {
                    identity: id(&file),
                    logical_bytes: bytes.len() as u64,
                    sha256: Sha256::digest(bytes).into(),
                },
            );
        }
        // Fail before any test mutation if this is not a direct local NTFS path.
        open_root(&manifest).unwrap();
        Self { temp, manifest }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.manifest.root.join(name)
    }

    fn sentinels_survive(&self) {
        assert_eq!(
            fs::read(self.temp.path().join(r"precious\sentinel")).unwrap(),
            SENTINEL
        );
    }

    fn remove(&self) -> RemovalOutcome {
        let outcome = remove_trusted_artifacts(&self.manifest);
        self.sentinels_survive();
        outcome
    }
}

fn id(path: &Path) -> FileIdentity {
    let file = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .unwrap();
    identity(&file).unwrap()
}

fn rejected(outcome: RemovalOutcome, path: &str) -> StopReason {
    assert!(outcome.removed.is_empty(), "{outcome:?}");
    let stop = outcome.stopped.expect("should stop");
    assert_eq!(stop.path, Path::new(path), "{stop:?}");
    assert!(!stop.disposition_accepted, "{stop:?}");
    stop.reason
}

#[test]
fn deletes_matching_files_and_keeps_directories() {
    let mut fixture = Fixture::new(&[(r"a\one", b"one"), (r"a\b\empty", b""), ("雪", b"three")]);
    fs::create_dir(fixture.path("empty-dir")).unwrap();
    fixture
        .manifest
        .directories
        .insert("empty-dir".into(), id(&fixture.path("empty-dir")));

    let outcome = fixture.remove();
    assert!(outcome.stopped.is_none(), "{outcome:?}");
    assert_eq!(
        outcome.removed,
        [PathBuf::from(r"a\b\empty"), r"a\one".into(), "雪".into()]
    );
    assert!(fixture.path(r"a\b").is_dir());
    assert!(fixture.path("empty-dir").is_dir());
    assert!(!fixture.path(r"a\one").exists());
    assert!(!fixture.path(r"a\b\empty").exists());
    assert!(!fixture.path("雪").exists());
}

#[test]
fn catches_planted_file_and_directory_at_final_inventory() {
    for directory in [false, true] {
        let fixture = Fixture::new(&[(r"a\one", b"one")]);
        let planted = fixture.path(r"a\planted");
        let outcome = remove(&fixture.manifest, || {
            if directory {
                fs::create_dir(&planted).unwrap();
            } else {
                fs::write(&planted, SENTINEL).unwrap();
            }
        });
        assert!(matches!(
            rejected(outcome, r"a\planted"),
            StopReason::UnexpectedEntry
        ));
        assert!(planted.exists());
        assert_eq!(fs::read(fixture.path(r"a\one")).unwrap(), b"one");
        fixture.sentinels_survive();
    }
}

#[test]
fn rejects_changed_content_with_same_identity_length_and_mtime() {
    let fixture = Fixture::new(&[("a", b"one")]);
    let before = fs::metadata(fixture.path("a")).unwrap().modified().unwrap();
    fs::write(fixture.path("a"), b"two").unwrap();
    OpenOptions::new()
        .write(true)
        .open(fixture.path("a"))
        .unwrap()
        .set_modified(before)
        .unwrap();

    assert!(matches!(
        rejected(fixture.remove(), "a"),
        StopReason::ContentsChanged
    ));
    assert_eq!(fs::read(fixture.path("a")).unwrap(), b"two");
}

#[test]
fn rejects_same_content_replacement_after_manifest_creation() {
    let fixture = Fixture::new(&[("a", b"same")]);
    fs::rename(fixture.path("a"), fixture.temp.path().join("original")).unwrap();
    fs::write(fixture.path("a"), b"same").unwrap();
    assert!(matches!(
        rejected(fixture.remove(), "a"),
        StopReason::IdentityChanged
    ));
    assert_eq!(fs::read(fixture.path("a")).unwrap(), b"same");
}

#[test]
fn rejects_path_escape_before_opening_any_manifest_file() {
    let mut fixture = Fixture::new(&[("one", b"one")]);
    let outside = fixture.temp.path().join(r"precious\sentinel");
    let escape = r"..\precious\sentinel";
    fixture.manifest.files.insert(
        escape.into(),
        ArtifactFile {
            identity: id(&outside),
            logical_bytes: SENTINEL.len() as u64,
            sha256: Sha256::digest(SENTINEL).into(),
        },
    );
    assert!(matches!(
        rejected(fixture.remove(), escape),
        StopReason::InvalidManifest
    ));
    assert_eq!(fs::read(fixture.path("one")).unwrap(), b"one");
}

#[test]
fn denies_file_and_ancestor_replacement_while_handles_are_held() {
    let fixture = Fixture::new(&[(r"a\one", b"one")]);
    let outcome = remove(&fixture.manifest, || {
        let attempts = [
            fixture.path(r"a\one"),
            fixture.path("a"),
            fixture.manifest.root.clone(),
        ];
        thread::scope(|scope| {
            scope
                .spawn(|| {
                    for path in &attempts {
                        let error =
                            fs::rename(path, fixture.temp.path().join("moved")).unwrap_err();
                        assert_eq!(
                            error.raw_os_error(),
                            Some(ERROR_SHARING_VIOLATION as i32),
                            "{error}"
                        );
                    }
                    let error = fs::write(&attempts[0], SENTINEL).unwrap_err();
                    assert_eq!(error.raw_os_error(), Some(ERROR_SHARING_VIOLATION as i32));
                })
                .join()
                .unwrap();
        });
    });
    assert!(outcome.stopped.is_none(), "{outcome:?}");
    assert_eq!(outcome.removed, [PathBuf::from(r"a\one")]);
    fixture.sentinels_survive();
}

#[test]
fn rejects_held_file_before_removing_any_peer() {
    let fixture = Fixture::new(&[("a", b"one"), ("z", b"held")]);
    let held = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(fixture.path("z"))
        .unwrap();
    let reason = rejected(fixture.remove(), "z");
    assert!(matches!(reason, StopReason::Io { error, .. }
        if error.raw_os_error() == Some(ERROR_SHARING_VIOLATION as i32)));
    drop(held);
    assert_eq!(fs::read(fixture.path("a")).unwrap(), b"one");
    assert_eq!(fs::read(fixture.path("z")).unwrap(), b"held");
}

#[test]
fn a_posix_style_replacement_cannot_be_deleted_by_the_staged_handle() {
    #[repr(C)]
    struct Rename {
        flags: u32,
        root: HANDLE,
        name_bytes: u32,
        name: [u16; 512],
    }

    let fixture = Fixture::new(&[("a", b"artifact")]);
    let mut replaced = false;
    let outcome = remove(&fixture.manifest, || {
        let source = fixture.path("source");
        fs::write(&source, SENTINEL).unwrap();
        let file = OpenOptions::new()
            .access_mode(DELETE)
            .open(&source)
            .unwrap();
        let target: Vec<_> = fixture.path("a").as_os_str().encode_wide().collect();
        let mut rename = Rename {
            flags: FILE_RENAME_REPLACE_IF_EXISTS | FILE_RENAME_POSIX_SEMANTICS,
            root: null_mut(),
            name_bytes: size_of_val(target.as_slice()) as u32,
            name: [0; 512],
        };
        rename.name[..target.len()].copy_from_slice(&target);
        // The absolute target is always inside the freshly created fixture.
        replaced = unsafe {
            SetFileInformationByHandle(
                file.as_raw_handle(),
                FileRenameInfoEx,
                (&raw const rename).cast(),
                offset_of!(Rename, name) as u32 + rename.name_bytes,
            )
        } != 0;
        if !replaced {
            let error = io::Error::last_os_error();
            assert!(
                error
                    .raw_os_error()
                    .is_some_and(|code| code == ERROR_SHARING_VIOLATION as i32
                        || code == ERROR_ACCESS_DENIED as i32),
                "{error}"
            );
            drop(file);
            fs::remove_file(source).unwrap();
        }
    });
    if replaced {
        assert!(outcome.removed.is_empty(), "{outcome:?}");
        assert!(outcome.stopped.is_some());
        assert_eq!(fs::read(fixture.path("a")).unwrap(), SENTINEL);
    } else {
        assert!(outcome.stopped.is_none(), "{outcome:?}");
        assert_eq!(outcome.removed, [PathBuf::from("a")]);
    }
    fixture.sentinels_survive();
}

#[test]
fn rejects_links_and_reparse_ancestry() {
    let mut fixture = Fixture::new(&[("one", b"one")]);
    let peer = fixture.temp.path().join("peer");
    fs::hard_link(fixture.path("one"), &peer).unwrap();
    assert!(matches!(
        rejected(fixture.remove(), "one"),
        StopReason::MultipleLinks
    ));
    assert_eq!(fs::read(&peer).unwrap(), b"one");

    let alias = fixture.temp.path().join("alias");
    let output = Command::new("cmd.exe")
        .args(["/d", "/c", "mklink", "/J", "alias", "artifacts"])
        .current_dir(fixture.temp.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    fixture.manifest.root = alias.join("unused");
    let reason = rejected(fixture.remove(), alias.to_str().unwrap());
    assert!(matches!(reason, StopReason::ReparsePoint));
    fs::remove_dir(alias).unwrap();
    assert_eq!(
        fs::read(fixture.temp.path().join(r"artifacts\one")).unwrap(),
        b"one"
    );
}

#[test]
fn rejects_a_reparse_point_in_place_of_a_listed_file() {
    let fixture = Fixture::new(&[("one", b"one")]);
    let file = fixture.path("one");
    fs::remove_file(&file).unwrap();
    symlink_file(fixture.temp.path().join(r"precious\sentinel"), &file).unwrap();
    assert!(matches!(
        rejected(fixture.remove(), "one"),
        StopReason::ReparsePoint
    ));
    assert!(file.is_symlink());
}

#[test]
fn rejects_alternate_data() {
    let fixture = Fixture::new(&[("one", b"one")]);
    let alternate = fixture.path("one:unique");
    fs::write(&alternate, SENTINEL).unwrap();
    assert!(matches!(
        rejected(fixture.remove(), "one"),
        StopReason::AlternateData
    ));
    assert_eq!(fs::read(alternate).unwrap(), SENTINEL);
}

#[test]
fn guards_alternate_data_created_during_staging() {
    let fixture = Fixture::new(&[("one", b"one")]);
    let alternate = fixture.path("one:unique");
    let mut planted = false;
    let outcome = remove(&fixture.manifest, || {
        match fs::write(&alternate, SENTINEL) {
            Ok(()) => planted = true,
            Err(error) => assert_eq!(error.raw_os_error(), Some(ERROR_SHARING_VIOLATION as i32)),
        }
    });
    if planted {
        assert!(matches!(
            rejected(outcome, "one"),
            StopReason::AlternateData
        ));
        assert_eq!(fs::read(alternate).unwrap(), SENTINEL);
    } else {
        assert!(outcome.stopped.is_none(), "{outcome:?}");
        assert_eq!(outcome.removed, [PathBuf::from("one")]);
    }
    fixture.sentinels_survive();
}

#[test]
fn reports_disposition_failure_after_removing_one_file() {
    let fixture = Fixture::new(&[("a", b"one"), ("b", b"read only"), ("c", b"three")]);
    let previous = fs::metadata(fixture.path("b")).unwrap().permissions();
    let mut permissions = previous.clone();
    permissions.set_readonly(true);
    fs::set_permissions(fixture.path("b"), permissions).unwrap();
    let outcome = fixture.remove();
    fs::set_permissions(fixture.path("b"), previous).unwrap();

    assert_eq!(outcome.removed, [PathBuf::from("a")], "{outcome:?}");
    let stop = outcome.stopped.unwrap();
    assert_eq!(stop.path, Path::new("b"));
    assert!(!stop.disposition_accepted);
    assert!(matches!(
        stop.reason,
        StopReason::Io {
            operation: "set file disposition",
            ..
        }
    ));
    assert!(!fixture.path("a").exists());
    assert_eq!(fs::read(fixture.path("b")).unwrap(), b"read only");
    assert_eq!(fs::read(fixture.path("c")).unwrap(), b"three");
}

#[test]
fn reports_an_accepted_disposition_separately_until_removal_is_observed() {
    let fixture = Fixture::new(&[("a", b"one"), ("b", b"two")]);
    // An attributes-only open doesn't participate in ordinary data sharing
    // checks, but it still keeps an NTFS file pending after disposition.
    let metadata = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .open(fixture.path("a"))
        .unwrap();
    let outcome = fixture.remove();
    assert!(outcome.removed.is_empty(), "{outcome:?}");
    let stop = outcome.stopped.unwrap();
    assert_eq!(stop.path, Path::new("a"));
    assert!(stop.disposition_accepted, "{stop:?}");
    assert!(matches!(stop.reason, StopReason::DeletePending));
    drop(metadata);
    assert!(!fixture.path("a").exists());
    assert_eq!(fs::read(fixture.path("b")).unwrap(), b"two");
}
