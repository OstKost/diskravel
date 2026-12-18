//! Parallel, cancellable filesystem scanner for Diskravel.
//!
//! The public entry points are:
//!
//! * [`scan`] / [`scan_path`] — await a complete (or cancelled) scan;
//! * [`spawn_scan`] / [`spawn_scan_with_cancel`] — get a [`ScanSession`] with
//!   live progress and a cancellation handle, suitable for a GUI or TUI.
//!
//! ```no_run
//! use diskravel_scanner::{scan_path, ScanOptions};
//!
//! # async fn example() {
//! let result = scan_path("/home", ScanOptions::default()).await;
//! println!(
//!     "{} files, {} bytes, {} issues",
//!     result.index.total_files(),
//!     result.index.total_size(),
//!     result.index.issue_count(),
//! );
//! # }
//! ```
//!
//! Key invariants:
//!
//! * entry-level IO errors never abort the scan — they become issues;
//! * hard-linked files are charged to disk usage once (global deduplication);
//! * cancellation is checked for every entry and returns partial results;
//! * symlink loops, cross-filesystem mounts and depth limits are skipped
//!   explicitly and reported on the corresponding entry.

mod event;
mod progress;
mod walk;

use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use diskravel_core::{EntryKind, EntryMeta, Index, IndexBuilder, ScanIssue, ScanIssueKind};
use diskravel_fs as fs;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

pub use event::LiveEvent;
pub use progress::{ProgressHandle, ProgressSnapshot, ScanPhase};

/// Configuration for a scan.
#[derive(Clone, Debug)]
pub struct ScanOptions {
    /// Follow symlinks and Windows reparse points. Off by default.
    ///
    /// When enabled, directory identities are tracked globally to avoid
    /// symlink loops. Broken links become issues instead of entries.
    pub follow_symlinks: bool,
    /// Descend into mounts on another filesystem. Off by default, so scanning
    /// `/` or `C:\` does not unexpectedly include external volumes.
    pub cross_filesystems: bool,
    /// Stop after entries at this depth. A root has depth `0`; `Some(0)`
    /// returns only the roots themselves.
    pub max_depth: Option<u32>,
    /// Include dotfiles and Windows hidden entries. Disk usage tools normally
    /// need them, so this defaults to `true`.
    pub include_hidden: bool,
    /// Maximum number of directory reads in flight. `0` uses the host default.
    pub workers: usize,
    /// Bounded event queue between workers and the index collector.
    pub event_buffer: usize,
    /// Maximum number of issue messages stored in the index. All issues are
    /// still counted in progress and [`Index::issue_count`].
    pub max_issues: usize,
    /// Progress publication interval.
    pub progress_interval: Duration,
    /// Optional known total size in bytes, used for `fraction` and `eta`.
    pub total_bytes: Option<u64>,
    /// Deduplicate hard-linked files globally. On by default.
    pub dedupe_hard_links: bool,
    /// Remove exact duplicate roots and merge nested roots into their parent
    /// when the parent scan will cover them. On by default.
    ///
    /// A nested root stays separate when it is on another filesystem and
    /// [`ScanOptions::cross_filesystems`] is `false`, when it is behind an
    /// intermediate symlink and [`ScanOptions::follow_symlinks`] is `false`,
    /// or when it lies beyond [`ScanOptions::max_depth`].
    pub dedupe_roots: bool,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            follow_symlinks: false,
            cross_filesystems: false,
            max_depth: None,
            include_hidden: true,
            workers: default_workers(),
            event_buffer: 8192,
            max_issues: 1000,
            progress_interval: Duration::from_millis(50),
            total_bytes: None,
            dedupe_hard_links: true,
            dedupe_roots: true,
        }
    }
}

impl ScanOptions {
    fn normalized(mut self) -> Self {
        if self.workers == 0 {
            self.workers = default_workers();
        }
        self.workers = self.workers.clamp(1, 256);
        self.event_buffer = self.event_buffer.clamp(64, 1_048_576);
        self.max_issues = self.max_issues.min(1_000_000);
        if self.progress_interval < Duration::from_millis(10) {
            self.progress_interval = Duration::from_millis(10);
        }
        self
    }
}

/// Result of a scan, including partial results after cancellation.
#[derive(Debug)]
pub struct ScanResult {
    pub index: Index,
    pub cancelled: bool,
    /// Whether all collected updates were sent to the live receiver.
    pub live_updates_complete: bool,
    pub elapsed: Duration,
    /// Final progress snapshot (always has `finished == true`).
    pub progress: ProgressSnapshot,
}

impl ScanResult {
    pub fn total_size(&self) -> u64 {
        self.index.total_size()
    }

    pub fn total_files(&self) -> u64 {
        self.index.total_files()
    }

    pub fn total_dirs(&self) -> u64 {
        self.index.total_dirs()
    }

    pub fn issue_count(&self) -> u64 {
        self.index.issue_count()
    }
}

/// A running scan with live progress and a stop button.
///
/// Dropping the session without calling [`ScanSession::wait`] cancels the
/// scan, so a closed GUI window does not leave background work running.
pub struct ScanSession {
    cancel: CancellationToken,
    progress: ProgressHandle,
    join: Option<JoinHandle<ScanResult>>,
    priority: ScanPriority,
}

/// A hint that queued directories under this path should be scanned first.
#[derive(Clone, Debug, Default)]
pub struct ScanPriority(Arc<Mutex<Option<PathBuf>>>);

impl ScanPriority {
    pub fn set(&self, path: Option<PathBuf>) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = path;
    }
    pub(crate) fn get(&self) -> Option<PathBuf> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl ScanSession {
    pub fn priority_handle(&self) -> ScanPriority {
        self.priority.clone()
    }
    /// Cancellation token, usable from UI event handlers.
    pub fn cancel_token(&self) -> CancellationToken {
        self.cancel.clone()
    }

    /// Requests cancellation. The scan returns within one directory entry and
    /// preserves all entries collected so far.
    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    pub fn progress(&self) -> ProgressHandle {
        self.progress.clone()
    }

    /// Watch receiver for `changed().await` based UIs.
    pub fn progress_receiver(&self) -> tokio::sync::watch::Receiver<ProgressSnapshot> {
        self.progress.receiver()
    }

    pub fn snapshot(&self) -> ProgressSnapshot {
        self.progress.snapshot()
    }

    /// Waits for completion. On cancellation the returned result has
    /// `cancelled == true` and a partial index.
    ///
    /// A failed scanner task is reported as an error instead of hanging the
    /// caller; [`ScanSession::wait`] is the panicking convenience wrapper.
    pub async fn wait_result(mut self) -> Result<ScanResult, String> {
        let result = self
            .join
            .as_mut()
            .expect("a scan session owns its task until completion")
            .await;
        self.join = None;
        if result.is_err() {
            self.cancel.cancel();
        }
        result.map_err(|error| format!("diskravel scanner task failed: {error}"))
    }

    /// Waits for completion, panicking if the scanner task itself failed.
    pub async fn wait(self) -> ScanResult {
        self.wait_result()
            .await
            .unwrap_or_else(|error| panic!("{error}"))
    }
}

impl Drop for ScanSession {
    fn drop(&mut self) {
        if self.join.is_some() {
            self.cancel.cancel();
        }
    }
}

#[cfg(test)]
mod session_tests {
    use std::future::{pending, Future};
    use std::task::{Context, Waker};

    use super::*;

    #[tokio::test]
    async fn failed_scan_task_cancels_the_session() {
        let cancel = CancellationToken::new();
        let (_, progress) = progress::ProgressTracker::new(None);
        let session = ScanSession {
            cancel: cancel.clone(),
            progress,
            join: Some(tokio::spawn(async { panic!("test scanner failure") })),
            priority: ScanPriority::default(),
        };
        assert!(session.wait_result().await.is_err());
        assert!(cancel.is_cancelled());
    }

    #[tokio::test]
    async fn dropping_pending_wait_cancels_the_scan() {
        let cancel = CancellationToken::new();
        let (_, progress) = progress::ProgressTracker::new(None);
        let join = tokio::spawn(pending());
        let abort = join.abort_handle();
        let session = ScanSession {
            cancel: cancel.clone(),
            progress,
            join: Some(join),
            priority: ScanPriority::default(),
        };

        let mut wait = Box::pin(session.wait_result());
        assert!(wait
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_pending());
        drop(wait);
        abort.abort();
        assert!(cancel.is_cancelled());
    }
}

/// Starts a scan on the current Tokio runtime.
pub fn spawn_scan(paths: impl IntoIterator<Item = PathBuf>, options: ScanOptions) -> ScanSession {
    spawn_scan_with_cancel(paths, options, CancellationToken::new())
}

/// Starts a scan that can also be cancelled through an external token.
///
/// The token is shared with the session; cancelling either one stops the scan.
pub fn spawn_scan_with_cancel(
    paths: impl IntoIterator<Item = PathBuf>,
    options: ScanOptions,
    cancel: CancellationToken,
) -> ScanSession {
    spawn_scan_internal(paths.into_iter().collect(), options, cancel, None)
}

/// Starts a scan with bounded, ordered batches of accepted entries.
/// The receiver must be consumed until it closes to avoid slowing the scan.
pub fn spawn_scan_live(
    paths: impl IntoIterator<Item = PathBuf>,
    options: ScanOptions,
    cancel: CancellationToken,
) -> (ScanSession, mpsc::Receiver<Vec<LiveEvent>>) {
    let (sender, receiver) = mpsc::channel(8);
    (
        spawn_scan_internal(paths.into_iter().collect(), options, cancel, Some(sender)),
        receiver,
    )
}

fn spawn_scan_internal(
    paths: Vec<PathBuf>,
    options: ScanOptions,
    cancel: CancellationToken,
    live: Option<mpsc::Sender<Vec<LiveEvent>>>,
) -> ScanSession {
    let options = options.normalized();
    let (tracker, progress) = progress::ProgressTracker::new(options.total_bytes);
    let priority = ScanPriority::default();
    let join = tokio::spawn(run_scan(
        paths,
        options,
        cancel.clone(),
        tracker,
        live,
        priority.clone(),
    ));
    ScanSession {
        cancel,
        progress,
        join: Some(join),
        priority,
    }
}

/// Scans one or more paths and waits for the result.
pub async fn scan(paths: impl IntoIterator<Item = PathBuf>, options: ScanOptions) -> ScanResult {
    spawn_scan(paths, options).wait().await
}

/// Scans a single path and waits for the result.
pub async fn scan_path(path: impl Into<PathBuf>, options: ScanOptions) -> ScanResult {
    scan([path.into()], options).await
}

/// Scans with a caller-owned cancellation token.
pub async fn scan_with_cancel(
    paths: impl IntoIterator<Item = PathBuf>,
    options: ScanOptions,
    cancel: CancellationToken,
) -> ScanResult {
    spawn_scan_with_cancel(paths, options, cancel).wait().await
}

async fn run_scan(
    paths: Vec<PathBuf>,
    options: ScanOptions,
    cancel: CancellationToken,
    tracker: Arc<progress::ProgressTracker>,
    live: Option<mpsc::Sender<Vec<LiveEvent>>>,
    priority: ScanPriority,
) -> ScanResult {
    let started = Instant::now();
    let (ticker, stop_ticker) = progress::spawn_ticker(tracker.clone(), options.progress_interval);
    let stop_ticker = stop_ticker.drop_guard();
    let (builder, live_updates_complete) = run_engine(
        paths,
        options,
        cancel.clone(),
        tracker.clone(),
        live,
        priority,
    )
    .await;
    if cancel.is_cancelled() {
        tracker.set_cancelled();
    }
    tracker.set_finalizing();
    // Building and sorting a large index must not block the async runtime and
    // prevent the UI from receiving progress or cancellation requests.
    let index = tokio::task::spawn_blocking(move || builder.finish())
        .await
        .expect("scan index builder panicked");
    let cancelled = cancel.is_cancelled();
    if cancelled {
        tracker.set_cancelled();
    }
    drop(stop_ticker);
    let _ = ticker.await;
    let progress = tracker.publish(true);
    ScanResult {
        index,
        cancelled,
        live_updates_complete,
        elapsed: started.elapsed(),
        progress,
    }
}

async fn run_engine(
    paths: Vec<PathBuf>,
    options: ScanOptions,
    cancel: CancellationToken,
    tracker: Arc<progress::ProgressTracker>,
    live: Option<mpsc::Sender<Vec<LiveEvent>>>,
    priority: ScanPriority,
) -> (IndexBuilder, bool) {
    let (events_tx, events_rx) = mpsc::channel(options.event_buffer);
    let (dirs_tx, dirs_rx) = mpsc::unbounded_channel();
    let builder = IndexBuilder::new()
        .dedupe_hard_links(options.dedupe_hard_links)
        .issue_limit(Some(options.max_issues));
    let collector = tokio::spawn(event::collect(events_rx, cancel.clone(), builder, live));
    let ctx = Arc::new(walk::Context::new(
        options.clone(),
        cancel.clone(),
        events_tx,
        dirs_tx,
        tracker.clone(),
        priority,
    ));

    let roots = normalize_roots(paths, options.dedupe_roots);
    // Paths of roots that were actually accepted, with the device and kind
    // needed to decide whether a later nested root is already covered.
    let mut accepted_roots: Vec<(PathBuf, Option<u64>, bool)> = Vec::new();
    for root in roots {
        if cancel.is_cancelled() {
            break;
        }
        let inspect_path = root.clone();
        let follow_symlinks = options.follow_symlinks;
        let cross_filesystems = options.cross_filesystems;
        let max_depth = options.max_depth;
        let dedupe_roots = options.dedupe_roots;
        let accepted = accepted_roots.clone();
        let inspection = tokio::task::spawn_blocking(move || {
            let info = fs::inspect(&inspect_path, follow_symlinks)?;
            let covered = dedupe_roots
                && accepted
                    .iter()
                    .any(|(parent, parent_device, parent_is_dir)| {
                        root_is_covered(
                            parent,
                            *parent_device,
                            *parent_is_dir,
                            &inspect_path,
                            info.kind.is_dir(),
                            info.device,
                            follow_symlinks,
                            cross_filesystems,
                            max_depth,
                        )
                    });
            Ok::<_, std::io::Error>((info, covered))
        });
        let inspected = tokio::select! {
            biased;
            _ = cancel.cancelled() => break,
            result = inspection => result,
        };

        match inspected {
            Ok(Ok((info, covered))) => {
                if covered {
                    // The parent root already scans this path; adding a second
                    // root would duplicate entries and totals.
                    continue;
                }
                let is_dir = info.kind.is_dir();
                accepted_roots.push((root.clone(), info.device, is_dir));
                let mut meta = event::meta_from_fs(&info);
                let mut traverse_root =
                    is_dir && options.max_depth.is_none_or(|max_depth| max_depth > 0);

                // Following symlinks: a root that points at an already visited
                // directory would create a second, duplicate tree.
                if is_dir && options.follow_symlinks {
                    if let Some(id) = info.file_id {
                        if !ctx.mark_dir_visited(id) {
                            let (issue, skipped) = ctx.take_issue(
                                ScanIssue::new(
                                    ScanIssueKind::LoopDetected,
                                    "scan root was already visited through another path",
                                ),
                                true,
                            );
                            meta.issue = issue;
                            meta.skipped = skipped;
                            traverse_root = false;
                        }
                    }
                }

                ctx.tracker.record_entry(meta.kind, meta.apparent_size);
                let root_path = root.clone();
                let root_device = info.device;
                if ctx
                    .events
                    .send(event::ScanEvent::Root { path: root, meta })
                    .await
                    .is_err()
                {
                    break;
                }
                if traverse_root
                    && ctx
                        .dirs
                        .send(walk::DirTask {
                            path: root_path,
                            depth: 0,
                            root_device,
                        })
                        .is_err()
                {
                    break;
                }
            }
            Ok(Err(error)) => {
                let (issue, skipped) = ctx.take_issue(ScanIssue::from_io(&error), true);
                let mut meta = EntryMeta::new(EntryKind::Other);
                meta.issue = issue;
                meta.skipped = skipped;
                if ctx
                    .events
                    .send(event::ScanEvent::Root { path: root, meta })
                    .await
                    .is_err()
                {
                    break;
                }
            }
            Err(error) => {
                let (issue, skipped) = ctx.take_issue(
                    ScanIssue::new(
                        ScanIssueKind::Io,
                        format!("failed to inspect scan root: {error}"),
                    ),
                    true,
                );
                let mut meta = EntryMeta::new(EntryKind::Other);
                meta.issue = issue;
                meta.skipped = skipped;
                if ctx
                    .events
                    .send(event::ScanEvent::Root { path: root, meta })
                    .await
                    .is_err()
                {
                    break;
                }
            }
        }
    }

    walk::supervise(ctx.clone(), dirs_rx).await;
    drop(ctx);
    collector.await.expect("scan collector panicked")
}

fn default_workers() -> usize {
    std::thread::available_parallelism()
        .map(|parallelism| parallelism.get().saturating_mul(2))
        .unwrap_or(8)
        .clamp(2, 64)
}

fn normalize_roots(paths: Vec<PathBuf>, dedupe: bool) -> Vec<PathBuf> {
    let current_dir = std::env::current_dir().ok();
    let mut roots: Vec<PathBuf> = paths
        .into_iter()
        .map(|path| {
            let absolute = if path.is_absolute() {
                path
            } else if let Some(current_dir) = &current_dir {
                current_dir.join(path)
            } else {
                path
            };
            fs::platform::strip_verbatim(clean_path(&absolute))
        })
        .collect();

    if dedupe {
        roots.sort();
        roots.dedup();
    }
    roots
}

/// Returns `true` when scanning `parent` already covers `child`.
///
/// A nested root is covered when the parent is a directory, the parent walk
/// reaches the child within `max_depth`, both are on the same filesystem (or
/// crossing is enabled), and no intermediate component is a symlink that the
/// parent walk would not follow.
#[allow(clippy::too_many_arguments)]
fn root_is_covered(
    parent: &Path,
    parent_device: Option<u64>,
    parent_is_dir: bool,
    child: &Path,
    child_is_dir: bool,
    child_device: Option<u64>,
    follow_symlinks: bool,
    cross_filesystems: bool,
    max_depth: Option<u32>,
) -> bool {
    if !parent_is_dir || child == parent {
        return false;
    }
    let Ok(relative) = child.strip_prefix(parent) else {
        return false;
    };
    let depth = relative.components().count() as u32;
    if let Some(max_depth) = max_depth {
        // Directories at `max_depth` are emitted but not entered, so their
        // contents need a separate root. Files are complete when emitted.
        let covered = if child_is_dir {
            depth < max_depth
        } else {
            depth <= max_depth
        };
        if !covered {
            return false;
        }
    }
    if !cross_filesystems && !same_device(parent_device, child_device) {
        return false;
    }
    if !follow_symlinks && has_symlink_component(parent, relative) {
        return false;
    }
    true
}

fn same_device(a: Option<u64>, b: Option<u64>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a == b,
        // If the platform cannot report a device, do not split the scan.
        _ => true,
    }
}

/// Checks the components of `relative` except the last one. The final
/// component is the root itself: when it is a symlink and following is off,
/// the parent scan stores the same leaf, so it is still covered.
fn has_symlink_component(parent: &Path, relative: &Path) -> bool {
    let mut current = parent.to_path_buf();
    let mut components = relative.components().peekable();
    while let Some(component) = components.next() {
        if components.peek().is_none() {
            break;
        }
        match component {
            Component::Normal(name) => current.push(name),
            // A `..` path could resolve differently across a symlink; keep the
            // explicit root instead of guessing.
            _ => return true,
        }
        match fs::symlink_metadata(&current) {
            Ok(meta) => {
                if meta.file_type().is_symlink() || fs::platform::is_reparse_point(&meta) {
                    return true;
                }
            }
            Err(_) => return true,
        }
    }
    false
}

/// Removes `.` components. `..` is kept because resolving it lexically could
/// change the meaning of a path that goes through a symlink.
fn clean_path(path: &Path) -> PathBuf {
    let mut cleaned = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => cleaned.push(".."),
            _ => cleaned.push(component.as_os_str()),
        }
    }
    if cleaned.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roots_are_made_absolute_and_exact_duplicates_are_removed() {
        let cwd = std::env::current_dir().unwrap();
        let roots = normalize_roots(
            vec![
                PathBuf::from("."),
                cwd.clone(),
                cwd.join("."),
                cwd.join("sub"),
            ],
            true,
        );
        assert_eq!(roots, vec![clean_path(&cwd), clean_path(&cwd.join("sub"))]);
    }

    #[test]
    fn nested_roots_are_covered_by_the_parent() {
        let temp = tempfile::tempdir().unwrap();
        let parent = temp.path();
        let child = parent.join("a/b");
        std::fs::create_dir_all(&child).unwrap();

        let covered = |child_device, follow, cross, max_depth| {
            root_is_covered(
                parent,
                Some(7),
                true,
                &child,
                true,
                child_device,
                follow,
                cross,
                max_depth,
            )
        };

        assert!(covered(Some(7), false, false, None));
        // A nested root on another filesystem is skipped by the parent walk.
        assert!(!covered(Some(8), false, false, None));
        assert!(covered(Some(8), false, true, None));
        // A directory at max depth is not entered.
        assert!(!covered(Some(7), false, false, Some(2)));
        assert!(covered(Some(7), false, false, Some(3)));
        // Only directories can contain children.
        assert!(!root_is_covered(
            parent,
            Some(7),
            false,
            &child,
            true,
            Some(7),
            false,
            false,
            None
        ));
        // A direct child is reached without checking intermediate components.
        assert!(root_is_covered(
            parent,
            Some(7),
            true,
            &parent.join("a"),
            true,
            Some(7),
            false,
            false,
            None
        ));
    }

    #[cfg(unix)]
    #[test]
    fn root_coverage_detects_symlinked_components() {
        use std::os::unix::fs::symlink;

        let temp = tempfile::tempdir().unwrap();
        let real = temp.path().join("real");
        std::fs::create_dir_all(real.join("sub")).unwrap();
        let link = temp.path().join("link");
        symlink(&real, &link).unwrap();
        let child = link.join("sub");

        // The parent walk sees `link` as a leaf unless symlinks are followed.
        assert!(!root_is_covered(
            temp.path(),
            Some(1),
            true,
            &child,
            true,
            Some(1),
            false,
            false,
            None
        ));
        assert!(root_is_covered(
            temp.path(),
            Some(1),
            true,
            &child,
            true,
            Some(1),
            true,
            false,
            None
        ));
    }

    #[test]
    fn options_are_normalized() {
        let options = ScanOptions {
            workers: 0,
            event_buffer: 1,
            max_issues: 10_000_000,
            progress_interval: Duration::ZERO,
            ..ScanOptions::default()
        }
        .normalized();
        assert!(options.workers >= 1);
        assert_eq!(options.event_buffer, 64);
        assert_eq!(options.max_issues, 1_000_000);
        assert_eq!(options.progress_interval, Duration::from_millis(10));
    }
}
