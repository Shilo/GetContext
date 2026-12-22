use std::process::Command;

use notify::event::{CreateKind, Flag, ModifyKind, RenameMode};
use tempfile::TempDir;

use super::*;

const TEST_TIMEOUT: Duration = Duration::from_secs(8);
const PLAN_CHANGED: Invalidation = Invalidation::Reconcile(ReconcileReason::PlanChanged);

fn await_change(stream: &InvalidationStream, change: &Invalidation) -> InvalidationBatch {
    let deadline = Instant::now() + TEST_TIMEOUT;
    loop {
        let batch = stream
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap_or_else(|error| panic!("waiting for {change:?}: {error}"));
        if batch.changes.contains(change) {
            return batch;
        }
        assert!(
            Instant::now() < deadline,
            "waiting for {change:?}: saw {batch:?}"
        );
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let mut command = Command::new("git");
    for variable in [
        "GIT_DIR",
        "GIT_COMMON_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_CONFIG_COUNT",
        "GIT_CONFIG_PARAMETERS",
    ] {
        command.env_remove(variable);
    }
    let output = command
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", dir.join("nonexistent-global-config"))
        .args([
            "-c",
            "user.name=Watcher Fixture",
            "-c",
            "user.email=watcher@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn ignoring(policy: impl Fn(&Path, &Path) -> bool + Send + Sync + 'static) -> Arc<dyn PathFilter> {
    Arc::new(policy)
}

fn make_dir(path: PathBuf) -> PathBuf {
    fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn native_git_changes_across_roots_and_external_worktree() {
    let fixture = TempDir::new().unwrap();
    let projects = make_dir(fixture.path().join("projects"));
    let second = make_dir(fixture.path().join("second"));
    let repo = make_dir(projects.join("repo"));
    let submodule = make_dir(repo.join("deps/module"));
    let linked = fixture.path().join("external-山");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["commit", "-qm", "initial", "--allow-empty"]);
    git(&repo, &["branch", "alternate"]);
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            linked.to_str().unwrap(),
        ],
    );
    let common = repo.join(".git");
    let linked_git_dir = PathBuf::from(git(&linked, &["rev-parse", "--absolute-git-dir"]));
    let main = CheckoutPaths::new(&repo, &common, &common).unwrap();
    let external = CheckoutPaths::new(&linked, &linked_git_dir, &common).unwrap();
    let mut plan = WatchPlan::default();
    plan.add_root(&projects).unwrap();
    let second_root = plan.add_root(&second).unwrap();
    plan.add_checkout(main.clone());
    plan.add_checkout(external.clone());
    let submodule = submodule.canonicalize().unwrap();
    plan.add_submodule(&main.checkout, submodule.clone());
    let (service, changes) = WatchService::start(plan.clone()).unwrap();
    await_change(&changes, &PLAN_CHANGED);
    service.replace_plan(plan).unwrap();
    assert!(matches!(
        changes.recv_timeout(Duration::from_millis(350)),
        Err(RecvTimeoutError::Timeout)
    ));

    git(&repo, &["switch", "-q", "alternate"]);
    await_change(
        &changes,
        &Invalidation::Checkout(main.checkout.clone(), CheckoutChange::Head),
    );

    let file = "café 山.txt";
    fs::write(linked.join(file), b"fixture edit").unwrap();
    await_change(
        &changes,
        &Invalidation::Checkout(external.checkout.clone(), CheckoutChange::Worktree),
    );
    git(&linked, &["add", "--", file]);
    let index = await_change(
        &changes,
        &Invalidation::Checkout(external.checkout.clone(), CheckoutChange::Index),
    );
    assert!(!index.changes.contains(&Invalidation::Checkout(
        main.checkout.clone(),
        CheckoutChange::Index
    )));
    git(&linked, &["commit", "-qm", "detached"]);
    await_change(
        &changes,
        &Invalidation::Checkout(external.checkout.clone(), CheckoutChange::Head),
    );

    let oid = git(&linked, &["rev-parse", "HEAD"]);
    let refs = Invalidation::Repository(main.common_dir.clone(), RepositoryChange::Refs);
    git(&repo, &["update-ref", "refs/heads/main", &oid]);
    await_change(&changes, &refs);
    git(&repo, &["pack-refs", "--all"]);
    await_change(&changes, &refs);

    let rebase = make_dir(linked_git_dir.join("rebase-merge"));
    let operation = Invalidation::Checkout(external.checkout.clone(), CheckoutChange::Operation);
    await_change(&changes, &operation);
    fs::write(rebase.join("msgnum"), b"2").unwrap();
    await_change(&changes, &operation);

    let lock_path = linked_git_dir.join("index.lock");
    fs::write(&lock_path, b"fixture lock").unwrap();
    let lock = await_change(&changes, &operation);
    assert!(!lock.changes.contains(&Invalidation::Checkout(
        main.checkout.clone(),
        CheckoutChange::Operation
    )));
    fs::remove_file(lock_path).unwrap();
    await_change(&changes, &operation);

    fs::write(submodule.join(".git"), b"gitdir: disposable-fixture").unwrap();
    let layout = Invalidation::Checkout(main.checkout.clone(), CheckoutChange::Layout);
    let initialized = await_change(&changes, &layout);
    assert!(
        !initialized
            .changes
            .contains(&Invalidation::Discovery(second_root.clone()))
    );

    let new_repo = make_dir(second.join("new-repo"));
    git(&new_repo, &["init", "-q"]);
    await_change(&changes, &Invalidation::Discovery(second_root));

    service.replace_plan(WatchPlan::default()).unwrap();
    await_change(&changes, &PLAN_CHANGED);
    fs::write(linked.join("after-removal.txt"), b"fixture edit").unwrap();
    assert!(matches!(
        changes.recv_timeout(Duration::from_millis(650)),
        Err(RecvTimeoutError::Timeout)
    ));
    service.shutdown();
    assert!(changes.recv().is_err());
}

#[test]
fn replacement_preserves_both_debounced_and_published_topology() {
    let (tx, messages) = mpsc::sync_channel(1);
    let (wake, ready) = mpsc::sync_channel(1);
    let pending = Arc::new(Mutex::new(BTreeSet::new()));
    let stream = InvalidationStream {
        ready,
        pending: pending.clone(),
    };
    let mut worker = Worker {
        ingress: Ingress {
            tx,
            overflowed: Arc::default(),
        },
        messages,
        pending: Mailbox { wake, pending },
        stopping: Arc::default(),
        checking: Arc::default(),
        plan: WatchPlan::default(),
        debounce: Debouncer::default(),
        backend: None,
        watches: BTreeMap::new(),
        unwatched: BTreeMap::new(),
        paused: BTreeMap::new(),
        interval: DEFAULT_CHECK,
        checks: 0,
    };
    let published = Invalidation::Discovery(PathBuf::from("published"));
    let debounced = Invalidation::Discovery(PathBuf::from("debounced"));
    worker.pending.publish(BTreeSet::from([published.clone()]));
    worker
        .debounce
        .add(Instant::now(), BTreeSet::from([debounced.clone()]));
    worker.replace(WatchPlan::default());
    assert_eq!(
        stream.recv_timeout(TEST_TIMEOUT).unwrap().changes,
        BTreeSet::from([published, debounced, PLAN_CHANGED])
    );
}

#[test]
fn undeclared_nested_markers_do_not_change_checkout_layout() {
    let fixture = TempDir::new().unwrap();
    let repo = make_dir(fixture.path().join("repo"));
    let git_dir = make_dir(repo.join(".git"));
    let checkout = CheckoutPaths::new(&repo, &git_dir, &git_dir).unwrap();
    let mut plan = WatchPlan::default();
    plan.add_root(fixture.path()).unwrap();
    plan.add_checkout(checkout.clone());
    plan.add_submodule(&checkout.checkout, checkout.checkout.join("deps/declared"));
    plan.index();
    let create = |path: &str| {
        Event::new(EventKind::Create(CreateKind::File)).add_path(checkout.checkout.join(path))
    };
    let layout = Invalidation::Checkout(checkout.checkout.clone(), CheckoutChange::Layout);
    assert!(!route(&plan, &create("deps/other/.git")).contains(&layout));
    assert!(route(&plan, &create("deps/declared/.git/HEAD")).contains(&layout));
}

#[test]
fn generated_storm_stays_quiet_and_next_write_is_seen() {
    let fixture = TempDir::new().unwrap();
    let checkout = make_dir(fixture.path().join("checkout"));
    let git_dir = make_dir(checkout.join(".git"));
    let generated = make_dir(checkout.join("node_modules"));
    let claude = make_dir(checkout.join(".claude").join("worktrees").join("agent"));
    let paths = CheckoutPaths::new(&checkout, &git_dir, &git_dir).unwrap();
    let mut plan =
        WatchPlan::default().with_ignore(ignoring(|_, path| path.starts_with("node_modules")));
    plan.add_root(fixture.path()).unwrap();
    plan.add_checkout(paths.clone());
    let (service, changes) = WatchService::start(plan).unwrap();
    await_change(&changes, &PLAN_CHANGED);

    let storm = Instant::now();
    for i in 0..5000 {
        fs::write(generated.join(format!("package-{i}.txt")), b"fixture").unwrap();
    }
    fs::write(claude.join("agent.txt"), b"fixture").unwrap();
    let storm_elapsed = storm.elapsed();
    let mut recovery = BTreeSet::new();
    loop {
        match changes.recv_timeout(Duration::from_millis(650)) {
            Ok(batch) => {
                // A real backend or ingress overflow may warrant one broad read,
                // but ignored or agent files alone must not schedule a path refresh.
                for change in batch.changes {
                    assert!(
                        matches!(
                            change,
                            Invalidation::Reconcile(
                                ReconcileReason::BackendRescan | ReconcileReason::QueueOverflow
                            )
                        ),
                        "{change:?}"
                    );
                    recovery.insert(change);
                }
            }
            Err(RecvTimeoutError::Timeout) => break,
            Err(error) => panic!("{error}"),
        }
    }
    let landing = Instant::now();
    let marker = checkout.join("after-storm.txt");
    let worktree = Invalidation::Checkout(paths.checkout, CheckoutChange::Worktree);
    fs::write(&marker, b"fixture").unwrap();
    await_change(&changes, &worktree);
    eprintln!(
        "5000 generated writes in {storm_elapsed:?}, next invalidation in {:?}, recovery {recovery:?}",
        landing.elapsed()
    );
    for bytes in [b"updated" as &[u8], b"revised", b"changed"] {
        fs::write(&marker, bytes).unwrap();
        await_change(&changes, &worktree);
    }
    drop(changes);
    service.shutdown();
}

#[test]
fn resuming_a_checkout_reconciles_and_restores_its_watch() {
    let temp = TempDir::new().unwrap();
    let root = make_dir(temp.path().join("linked"));
    let common = make_dir(temp.path().join("repo/.git"));
    let admin = make_dir(common.join("worktrees/linked"));
    let paths = CheckoutPaths::new(&root, &admin, &common).unwrap();
    let mut plan = WatchPlan::default();
    plan.add_checkout(paths.clone());
    let (service, changes) = WatchService::start(plan).unwrap();
    await_change(&changes, &PLAN_CHANGED);
    let lease = service
        .pause_checkout(paths.checkout(), paths.git_dir())
        .unwrap();
    drop(lease);
    await_change(&changes, &PLAN_CHANGED);
    fs::write(root.join("edit.txt"), "visible again").unwrap();
    await_change(
        &changes,
        &Invalidation::Checkout(paths.checkout().into(), CheckoutChange::Worktree),
    );
    service.shutdown();
}

/// The app reads Git for everything this stream reports, so an idle workspace
/// has to report nothing at all.
#[test]
fn an_idle_workspace_emits_nothing_through_many_checks() {
    let fixture = TempDir::new().unwrap();
    let mut plan = WatchPlan::default();
    plan.add_root(fixture.path()).unwrap();
    for name in ["one", "two", "three"] {
        let repo = make_dir(fixture.path().join(name));
        let git_dir = make_dir(repo.join(".git"));
        plan.add_checkout(CheckoutPaths::new(&repo, &git_dir, &git_dir).unwrap());
    }
    let (service, changes) =
        WatchService::start_with_check_interval(plan.clone(), Duration::from_millis(100)).unwrap();
    assert_eq!(
        await_change(&changes, &PLAN_CHANGED).changes,
        BTreeSet::from([PLAN_CHANGED])
    );
    assert!(matches!(
        changes.recv_timeout(Duration::from_millis(1200)),
        Err(RecvTimeoutError::Timeout)
    ));

    // A new worktree asks for a read of itself, not of its neighbors.
    let added = make_dir(fixture.path().join("added"));
    let admin = make_dir(fixture.path().join("one/.git/worktrees/added"));
    let common = fixture.path().join("one/.git");
    let added = CheckoutPaths::new(&added, &admin, &common).unwrap();
    let added_path = added.checkout().to_owned();
    plan.add_checkout(added);
    service.replace_plan(plan).unwrap();
    let batch = await_change(&changes, &PLAN_CHANGED);
    let checkouts: Vec<_> = batch
        .changes
        .iter()
        .filter_map(|change| match change {
            Invalidation::Checkout(path, CheckoutChange::Registered) => Some(path.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(checkouts, [added_path]);
}

#[test]
fn a_hidden_app_does_not_check_and_catches_up_on_return() {
    let fixture = TempDir::new().unwrap();
    let root = make_dir(fixture.path().join("root"));
    let mut plan = WatchPlan::default();
    let canonical = plan.add_root(&root).unwrap();
    fs::remove_dir(&root).unwrap();
    let (service, changes) =
        WatchService::start_with_check_interval(plan, Duration::from_millis(100)).unwrap();
    await_change(&changes, &PLAN_CHANGED);
    service.set_checking(false);
    thread::sleep(Duration::from_millis(150));
    fs::create_dir(&root).unwrap();
    assert!(matches!(
        changes.recv_timeout(Duration::from_millis(900)),
        Err(RecvTimeoutError::Timeout)
    ));
    service.set_checking(true);
    await_change(&changes, &Invalidation::Discovery(canonical));
}

/// Dev servers and builds write all the time. None of that is an agent editing.
#[test]
fn ignored_writes_are_filtered_and_real_ones_are_not() {
    let fixture = TempDir::new().unwrap();
    let repo = make_dir(fixture.path().join("repo"));
    git(&repo, &["init", "-q", "-b", "main"]);
    fs::write(repo.join(".gitignore"), "node_modules/\n*.log\n").unwrap();
    let cache = make_dir(repo.join("node_modules/.vite"));
    let logs = make_dir(repo.join("logs"));
    let source = make_dir(repo.join("src"));
    let git_dir = repo.join(".git");
    let paths = CheckoutPaths::new(&repo, &git_dir, &git_dir).unwrap();
    let checkout = paths.checkout().to_owned();
    let detected = crate::git::Git::detect().unwrap();
    let filter = Arc::new(IgnoreFilter::default());
    let mut plan = WatchPlan::default().with_ignore(filter.clone());
    plan.add_checkout(paths);
    let (_service, changes) = WatchService::start(plan).unwrap();
    await_change(&changes, &PLAN_CHANGED);

    let worktree = Invalidation::Checkout(checkout.clone(), CheckoutChange::Worktree);
    // What the app does with a batch: only a settled write counts.
    let writing = |wait: Duration| {
        let end = Instant::now() + wait;
        while let Ok(batch) = changes.recv_timeout(end.saturating_duration_since(Instant::now())) {
            if batch.changes.contains(&worktree) && filter.settle(&checkout, Some(&detected)) {
                return true;
            }
        }
        false
    };
    for i in 0..6 {
        fs::write(cache.join("c"), format!("{i}")).unwrap();
        fs::write(cache.join(format!("chunk-{i}")), "x").unwrap();
        fs::write(logs.join("dev.log"), format!("{i}")).unwrap();
        thread::sleep(Duration::from_millis(100));
    }
    assert!(!writing(Duration::from_millis(1500)));

    // Once known, the paths don't even wake the app.
    fs::write(cache.join("another"), "x").unwrap();
    fs::write(logs.join("dev.log"), "again").unwrap();
    assert!(matches!(
        changes.recv_timeout(Duration::from_millis(900)),
        Err(RecvTimeoutError::Timeout)
    ));

    fs::write(source.join("app.ts"), "work").unwrap();
    assert!(writing(TEST_TIMEOUT));
}

#[test]
fn a_nested_checkout_claims_its_own_writes() {
    let fixture = TempDir::new().unwrap();
    let outer = make_dir(fixture.path().join("repo"));
    let common = make_dir(outer.join(".git"));
    let inner = make_dir(outer.join("trees/agent"));
    let admin = make_dir(common.join("worktrees/agent"));
    let mut plan = WatchPlan::default();
    plan.add_checkout(CheckoutPaths::new(&outer, &common, &common).unwrap());
    let inner = CheckoutPaths::new(&inner, &admin, &common).unwrap();
    plan.add_checkout(inner.clone());
    plan.index();
    let event = Event::new(EventKind::Modify(ModifyKind::Any))
        .add_path(inner.checkout().join("src/file.ts"));
    assert_eq!(
        route(&plan, &event),
        BTreeSet::from([Invalidation::Checkout(
            inner.checkout().to_owned(),
            CheckoutChange::Worktree
        )])
    );
}

#[test]
fn only_folders_that_can_hold_a_repository_start_a_scan() {
    let fixture = TempDir::new().unwrap();
    let mut plan = WatchPlan::default();
    let root = plan.add_root(fixture.path()).unwrap();
    let repo = make_dir(root.join("group/repo"));
    let git_dir = make_dir(repo.join(".git"));
    plan.add_checkout(CheckoutPaths::new(&repo, &git_dir, &git_dir).unwrap());
    plan.index();
    let scan = Invalidation::Discovery(root.clone());
    let routed = |kind, path: PathBuf| route(&plan, &Event::new(kind).add_path(path));
    let created = EventKind::Create(CreateKind::Any);
    let removed = EventKind::Remove(notify::event::RemoveKind::Any);

    assert!(!routed(created, make_dir(root.join("empty"))).contains(&scan));
    assert!(!routed(removed, root.join("gone")).contains(&scan));
    // Moved in with its contents, or moved away with a known repository.
    make_dir(root.join("moved/project/.git"));
    assert!(routed(created, root.join("moved")).contains(&scan));
    assert!(routed(removed, root.join("group")).contains(&scan));
    assert!(routed(created, root.join("empty/.git")).contains(&scan));
}

#[test]
fn a_missing_watch_is_retried_and_reported_once_it_is_back() {
    let fixture = TempDir::new().unwrap();
    let root = make_dir(fixture.path().join("root"));
    let mut plan = WatchPlan::default();
    let canonical = plan.add_root(&root).unwrap();
    fs::remove_dir(&root).unwrap();
    let (service, changes) =
        WatchService::start_with_check_interval(plan, Duration::from_millis(800)).unwrap();
    await_change(&changes, &PLAN_CHANGED);
    fs::create_dir(&root).unwrap();
    await_change(&changes, &Invalidation::Discovery(canonical.clone()));
    make_dir(root.join("new-repo").join(".git"));
    await_change(&changes, &Invalidation::Discovery(canonical));
    drop(service);
}

#[test]
fn rename_routes_both_ends_and_rejects_escaping_paths() {
    let fixture = TempDir::new().unwrap();
    let checkout = make_dir(fixture.path().join("repo"));
    let git_dir = make_dir(checkout.join(".git"));
    let paths = CheckoutPaths::new(&checkout, &git_dir, &git_dir).unwrap();
    let mut plan =
        WatchPlan::default().with_ignore(ignoring(|_, path| path == Path::new("ignored.txt")));
    plan.add_checkout(paths.clone());
    plan.index();
    let event = Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::Both)))
        .add_path(paths.checkout.join("tracked.txt"))
        .add_path(paths.checkout.join("ignored.txt"));
    assert_eq!(
        route(&plan, &event),
        BTreeSet::from([Invalidation::Checkout(
            paths.checkout.clone(),
            CheckoutChange::Worktree
        )])
    );
    let mut raw = paths.checkout.into_os_string();
    raw.push(std::path::MAIN_SEPARATOR_STR);
    raw.push("..");
    raw.push(std::path::MAIN_SEPARATOR_STR);
    raw.push("outside");
    let event = Event::new(EventKind::Create(CreateKind::File)).add_path(raw.into());
    assert_eq!(
        route(&plan, &event),
        BTreeSet::from([Invalidation::Reconcile(ReconcileReason::BackendRescan)])
    );
}

#[test]
fn reports_rescan_and_queue_overflow_even_without_a_path() {
    let (tx, messages) = mpsc::sync_channel(1);
    let ingress = Ingress {
        tx,
        overflowed: Arc::default(),
    };
    ingress.event(Ok(Event::new(EventKind::Other).set_flag(Flag::Rescan)));
    ingress.event(Ok(Event::new(EventKind::Any)));
    let stopping = Arc::new(AtomicBool::new(false));
    let (wake, ready) = mpsc::sync_channel(1);
    let pending = Arc::new(Mutex::new(BTreeSet::new()));
    let stream = InvalidationStream {
        ready,
        pending: pending.clone(),
    };
    let mut worker = Worker {
        ingress,
        messages,
        pending: Mailbox { wake, pending },
        stopping: stopping.clone(),
        checking: Arc::default(),
        plan: WatchPlan::default(),
        debounce: Debouncer::default(),
        backend: None,
        watches: BTreeMap::new(),
        unwatched: BTreeMap::new(),
        paused: BTreeMap::new(),
        interval: DEFAULT_CHECK,
        checks: 0,
    };
    let commands = worker.ingress.tx.clone();
    let thread = thread::spawn(move || worker.run());
    let batch = stream.recv_timeout(TEST_TIMEOUT);
    stopping.store(true, Ordering::Release);
    let _ = commands.try_send(Message::Wake);
    thread.join().unwrap();
    assert_eq!(
        batch.unwrap().changes,
        BTreeSet::from([
            Invalidation::Reconcile(ReconcileReason::BackendRescan),
            Invalidation::Reconcile(ReconcileReason::QueueOverflow),
        ])
    );
}

#[test]
fn debounce_waits_for_quiet_and_caps_continuous_activity() {
    let mut debounce = Debouncer::default();
    let first = Instant::now();
    let changes = BTreeSet::from([PLAN_CHANGED]);
    debounce.add(first, changes.clone());
    assert_eq!(
        debounce.deadline(),
        Some(first + Duration::from_millis(300))
    );
    for i in 1..20 {
        let now = first + Duration::from_millis(100 * i);
        debounce.add(now, changes.clone());
        assert_eq!(
            debounce.deadline(),
            Some((now + QUIET).min(first + MAX_WAIT))
        );
    }
    assert_eq!(debounce.take(), changes);
    assert!(debounce.deadline().is_none());
}

#[test]
#[ignore = "manual watcher registration benchmark"]
fn registers_230_checkouts() {
    let fixture = TempDir::new().unwrap();
    let mut plan = WatchPlan::default();
    let common = (0..8)
        .map(|i| make_dir(fixture.path().join(format!("git-{i}"))))
        .collect::<Vec<_>>();
    let mut last = None;
    for i in 0..230 {
        let checkout = make_dir(fixture.path().join(format!("checkout-{i}")));
        let common = &common[i % common.len()];
        let admin = make_dir(common.join("worktrees").join(format!("checkout-{i}")));
        let paths = CheckoutPaths::new(&checkout, &admin, common).unwrap();
        plan.add_checkout(paths.clone());
        last = Some(paths);
    }
    let started = Instant::now();
    let (service, changes) = WatchService::start(plan).unwrap();
    await_change(&changes, &PLAN_CHANGED);
    let registered = started.elapsed();
    let last = last.unwrap();
    fs::write(last.checkout.join("file.txt"), b"fixture").unwrap();
    await_change(
        &changes,
        &Invalidation::Checkout(last.checkout, CheckoutChange::Worktree),
    );
    let stopping = Instant::now();
    service.shutdown();
    eprintln!(
        "230 checkouts registered in {registered:?}, stopped in {:?}",
        stopping.elapsed()
    );
}
