//! Desktop GUI for Diskravel: a Tauri shell around the shared scanner,
//! report and deletion crates.
//!
//! The frontend is plain HTML/CSS/Canvas (no bundler), so `cargo run -p
//! diskravel-gui` is enough to launch the app. All filesystem work happens in
//! the Rust commands below; the webview only renders the scanned tree.
//!
//! IPC contract:
//! * entry updates: `{type: "entry", root, parent, node}` where `parent` is a
//!   numeric `EntryId` or `null` and `node.id` is the numeric `EntryId`;
//! * issue updates: `{type: "issue", id, issue, skipped}`;
//! * recovery: `list_scan_entries(scanId, offset)` returns at most 512
//!   authoritative entry records with `{updates, nextOffset}`;
//! * deletion commands accept `{scanId, entryIds, ...}` and resolve exact
//!   native paths from the matching last session index.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, UNIX_EPOCH};

use diskravel_core::{Entry, EntryId, EntryKind, Index, ScanIssue};
use diskravel_delete::{execute, DeleteMode, DeleteOutcome, DeletePlan, DeleteRequest};
use diskravel_report::{export, Format, Report, ReportOptions};
use diskravel_scanner::{
    spawn_scan_live, LiveEvent, ProgressSnapshot, ScanOptions, ScanPhase, ScanPriority, ScanResult,
};
use serde::{Deserialize, Serialize};
use tauri::Emitter;
use tokio_util::sync::CancellationToken;

const RECOVERY_PAGE_SIZE: usize = 512;

/// Everything the commands need to remember between invocations.
#[derive(Default)]
struct AppState {
    inner: Mutex<StateInner>,
}

#[derive(Default)]
struct StateInner {
    last: Option<LastScan>,
    active: Option<ActiveScan>,
    priority: Option<ScanPriority>,
    next_generation: u64,
}

struct ActiveScan {
    generation: u64,
    cancel: CancellationToken,
}

impl AppState {
    fn lock_inner(&self) -> MutexGuard<'_, StateInner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Clears the active-scan marker on every exit path, including task failures
/// and dropped futures, so the backend never gets stuck in "scanning" state.
struct ActiveScanGuard<'a> {
    state: &'a AppState,
    generation: u64,
}

impl Drop for ActiveScanGuard<'_> {
    fn drop(&mut self) {
        let mut inner = self.state.lock_inner();
        if inner
            .active
            .as_ref()
            .is_some_and(|active| active.generation == self.generation)
        {
            inner.active = None;
            inner.priority = None;
        }
    }
}

struct LastScan {
    scan_id: String,
    index: Arc<Index>,
    paths: Vec<PathBuf>,
    elapsed: Duration,
    cancelled: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct ScanRequest {
    follow_symlinks: bool,
    cross_filesystems: bool,
    include_hidden: bool,
    max_depth: Option<u32>,
    workers: Option<usize>,
}

impl Default for ScanRequest {
    fn default() -> Self {
        Self {
            follow_symlinks: false,
            cross_filesystems: false,
            include_hidden: true,
            max_depth: None,
            workers: None,
        }
    }
}

impl ScanRequest {
    fn options(&self) -> ScanOptions {
        ScanOptions {
            follow_symlinks: self.follow_symlinks,
            cross_filesystems: self.cross_filesystems,
            include_hidden: self.include_hidden,
            max_depth: self.max_depth,
            workers: self.workers.unwrap_or_default(),
            progress_interval: Duration::from_millis(100),
            ..ScanOptions::default()
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProgressDto {
    phase: &'static str,
    files_scanned: u64,
    dirs_scanned: u64,
    bytes_scanned: u64,
    errors: u64,
    current_path: Option<String>,
    elapsed_ms: u64,
    files_per_second: f64,
    cancelled: bool,
    finished: bool,
}

fn kind_label(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::File => "file",
        EntryKind::Directory => "directory",
        EntryKind::Symlink => "symlink",
        EntryKind::Other => "other",
    }
}

#[derive(Clone, Serialize)]
struct LiveIssue<'a> {
    kind: String,
    message: &'a str,
}

impl<'a> From<&'a ScanIssue> for LiveIssue<'a> {
    fn from(issue: &'a ScanIssue) -> Self {
        Self {
            kind: format!("{:?}", issue.kind),
            message: &issue.message,
        }
    }
}

#[derive(Clone, Serialize)]
struct LiveNode<'a> {
    id: u32,
    name: Cow<'a, str>,
    path: Cow<'a, str>,
    kind: &'static str,
    size: u64,
    apparent_size: u64,
    files: u64,
    dirs: u64,
    depth: u32,
    modified_unix: Option<u64>,
    hidden: bool,
    symlink: bool,
    skipped: bool,
    hard_link_duplicate: bool,
    issue: Option<LiveIssue<'a>>,
    children: [(); 0],
}

impl<'a> LiveNode<'a> {
    fn own(id: EntryId, path: &'a Path, entry: &'a Entry) -> Self {
        let directory = entry.kind.is_dir();
        Self {
            id: id.0,
            name: entry.name.to_string_lossy(),
            path: path.to_string_lossy(),
            kind: kind_label(entry.kind),
            size: if directory { 0 } else { entry.size },
            apparent_size: if directory { 0 } else { entry.apparent_size },
            files: u64::from(entry.kind.is_file()),
            dirs: 0,
            depth: entry.depth,
            modified_unix: entry
                .modified
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|duration| duration.as_secs()),
            hidden: entry.is_hidden,
            symlink: entry.is_symlink,
            skipped: entry.skipped,
            hard_link_duplicate: entry.hard_link_duplicate,
            issue: entry.issue.as_ref().map(LiveIssue::from),
            children: [],
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ScanUpdate<'a> {
    Entry {
        root: bool,
        parent: Option<u32>,
        node: LiveNode<'a>,
    },
    Issue {
        id: Option<u32>,
        issue: Option<LiveIssue<'a>>,
        skipped: bool,
    },
}

impl<'a> From<&'a LiveEvent> for ScanUpdate<'a> {
    fn from(event: &'a LiveEvent) -> Self {
        match event {
            LiveEvent::Entry {
                id,
                parent,
                path,
                entry,
                root,
            } => Self::Entry {
                root: *root,
                parent: parent.map(|id| id.0),
                node: LiveNode::own(*id, path, entry),
            },
            LiveEvent::Issue {
                id, issue, skipped, ..
            } => Self::Issue {
                id: id.map(|id| id.0),
                issue: issue.as_ref().map(LiveIssue::from),
                skipped: *skipped,
            },
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ScanBatch<'a> {
    scan_id: &'a str,
    sequence: u64,
    updates: Vec<ScanUpdate<'a>>,
}

#[cfg(test)]
fn live_json(event: LiveEvent) -> serde_json::Value {
    serde_json::to_value(ScanUpdate::from(&event)).unwrap()
}

/// Authoritative recovery record for one final-index entry.
///
/// `size`, `files` and `dirs` are this node's own contribution. The frontend
/// incrementally adds each child contribution to all ancestors, so publishing
/// final subtree aggregates here would double count.
fn recovery_update(index: &Index, id: EntryId) -> Result<serde_json::Value, String> {
    let entry = index
        .entry(id)
        .ok_or_else(|| format!("invalid entry id {}", id.0))?;
    let path = index
        .path_of(id)
        .ok_or_else(|| format!("cannot resolve path for entry id {}", id.0))?;
    serde_json::to_value(ScanUpdate::Entry {
        root: entry.parent.is_none(),
        parent: entry.parent.map(|parent| parent.0),
        node: LiveNode::own(id, &path, entry),
    })
    .map_err(|error| error.to_string())
}

impl From<&ProgressSnapshot> for ProgressDto {
    fn from(snapshot: &ProgressSnapshot) -> Self {
        Self {
            phase: match snapshot.phase {
                ScanPhase::Scanning => "scanning",
                ScanPhase::Finalizing => "finalizing",
                ScanPhase::Finished => "finished",
            },
            files_scanned: snapshot.files_scanned,
            dirs_scanned: snapshot.dirs_scanned,
            bytes_scanned: snapshot.bytes_scanned,
            errors: snapshot.errors,
            current_path: snapshot
                .current_path
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned()),
            elapsed_ms: snapshot.elapsed.as_millis() as u64,
            files_per_second: snapshot.files_per_second,
            cancelled: snapshot.cancelled,
            finished: snapshot.finished,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct QuickPath {
    label: String,
    path: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct InitialState {
    home: Option<String>,
    cwd: String,
    quick_paths: Vec<QuickPath>,
    journal: Option<String>,
}

fn emit_live_batch(
    window: &tauri::Window,
    scan_id: &str,
    batch: Vec<LiveEvent>,
    batches: &mut u64,
    sent_entries: &mut usize,
    emit_failed: &mut bool,
) {
    let entries = batch
        .iter()
        .filter(|event| matches!(event, LiveEvent::Entry { .. }))
        .count();
    let sequence = *batches + 1;
    let payload = ScanBatch {
        scan_id,
        sequence,
        updates: batch.iter().map(ScanUpdate::from).collect(),
    };
    if window.emit("scan-entries", payload).is_ok() {
        *batches = sequence;
        *sent_entries += entries;
    } else {
        *emit_failed = true;
    }
}

fn emit_progress(window: &tauri::Window, scan_id: &str, snapshot: &ProgressSnapshot) {
    let _ = window.emit(
        "scan-progress",
        serde_json::json!({
            "scanId": scan_id,
            "progress": ProgressDto::from(snapshot)
        }),
    );
}

fn invalid_root_error(path: &Path, index: &Index) -> Option<String> {
    if index.roots().is_empty() {
        return Some(format!(
            "cannot scan {}: scan produced no root entry",
            path.display()
        ));
    }
    for &id in index.roots() {
        let Some(entry) = index.entry(id) else {
            continue;
        };
        if entry.skipped {
            let reason = entry
                .issue
                .as_ref()
                .map(|issue| issue.message.clone())
                .unwrap_or_else(|| "scan root was skipped".to_string());
            return Some(format!("cannot scan {}: {reason}", path.display()));
        }
    }
    None
}

/// Scans `path`, streaming entries and returning a compact summary.
#[tauri::command]
async fn scan(
    window: tauri::Window,
    state: tauri::State<'_, AppState>,
    path: String,
    scan_id: String,
    options: Option<ScanRequest>,
) -> Result<serde_json::Value, String> {
    let state_ref: &AppState = &state;
    let path = PathBuf::from(&path);
    let options = options.unwrap_or_default();
    let started = Instant::now();
    let cancel = CancellationToken::new();
    let generation = {
        let mut inner = state_ref.lock_inner();
        if inner.active.is_some() {
            return Err("a scan is already running".to_string());
        }
        let generation = inner.next_generation.wrapping_add(1).max(1);
        inner.next_generation = generation;
        // A new scan invalidates the previous generation immediately, even if
        // this scan later fails or is cancelled before producing a root.
        inner.last = None;
        inner.active = Some(ActiveScan {
            generation,
            cancel: cancel.clone(),
        });
        generation
    };
    let guard = ActiveScanGuard {
        state: state_ref,
        generation,
    };

    let (session, mut live) = spawn_scan_live([path.clone()], options.options(), cancel.clone());
    let priority = session.priority_handle();
    {
        let mut inner = state_ref.lock_inner();
        if inner
            .active
            .as_ref()
            .is_some_and(|active| active.generation == generation)
        {
            inner.priority = Some(priority);
        } else {
            return Err("scan generation is no longer active".to_string());
        }
    }

    let progress = session.progress();
    let mut progress_tick = tokio::time::interval(Duration::from_millis(100));
    progress_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut batches = 0u64;
    let mut sent_entries = 0usize;
    let mut emit_failed = false;
    let mut wait = Box::pin(session.wait_result());
    let mut scan_result: Option<Result<ScanResult, String>> = None;
    let mut live_closed = false;

    loop {
        tokio::select! {
            biased;
            batch = live.recv(), if !live_closed => match batch {
                Some(batch) => emit_live_batch(
                    &window,
                    &scan_id,
                    batch,
                    &mut batches,
                    &mut sent_entries,
                    &mut emit_failed,
                ),
                None => live_closed = true,
            },
            result = wait.as_mut() => {
                scan_result = Some(result);
            }
            _ = progress_tick.tick() => {
                let snapshot = progress.snapshot();
                emit_progress(&window, &scan_id, &snapshot);
            }
        }
        if scan_result.is_some() {
            break;
        }
    }

    // The scanner task is finished, so all batches it could send are already
    // queued or the channel is closed. Drain without waiting on any detached
    // child task that might still hold a sender after a task failure.
    while let Ok(batch) = live.try_recv() {
        emit_live_batch(
            &window,
            &scan_id,
            batch,
            &mut batches,
            &mut sent_entries,
            &mut emit_failed,
        );
    }
    let final_snapshot = progress.snapshot();
    emit_progress(&window, &scan_id, &final_snapshot);

    let result = match scan_result {
        Some(Ok(result)) => result,
        Some(Err(error)) => return Err(error),
        None => return Err("scan ended without a result".to_string()),
    };
    let index = result.index;
    let cancelled = result.cancelled || cancel.is_cancelled();
    if !cancelled {
        if let Some(error) = invalid_root_error(&path, &index) {
            return Err(error);
        }
    }
    let stream_complete =
        result.live_updates_complete && !emit_failed && sent_entries == index.len();
    let json = serde_json::json!({
        "cancelled": cancelled,
        "batches": batches,
        "entry_count": index.len(),
        "stream_complete": stream_complete,
        "totals": {
            "size": index.total_size(), "apparent_size": index.total_apparent_size(),
            "files": index.total_files(), "dirs": index.total_dirs(),
            "max_depth": index.max_depth(), "issues": index.issue_count(), "skipped": index.skipped_count()
        }
    });

    {
        let mut inner = state_ref.lock_inner();
        if inner
            .active
            .as_ref()
            .is_none_or(|active| active.generation != generation)
        {
            return Err("scan generation is no longer active".to_string());
        }
        inner.last = Some(LastScan {
            scan_id: scan_id.clone(),
            index: Arc::new(index),
            paths: vec![path],
            elapsed: started.elapsed(),
            cancelled,
        });
    }
    drop(guard);
    Ok(json)
}

#[tauri::command]
fn prioritize_scan(state: tauri::State<'_, AppState>, path: String) -> Result<(), String> {
    let inner = state.lock_inner();
    if let Some(priority) = inner.priority.as_ref() {
        priority.set(Some(PathBuf::from(path)));
    }
    Ok(())
}

/// Requests cancellation of the running scan.
#[tauri::command]
fn cancel_scan(state: tauri::State<'_, AppState>) -> bool {
    let inner = state.lock_inner();
    match inner.active.as_ref() {
        Some(active) => {
            active.cancel.cancel();
            true
        }
        None => false,
    }
}

fn resolve_session_index(inner: &StateInner, scan_id: &str) -> Result<Arc<Index>, String> {
    if inner.active.is_some() {
        return Err("scan is still running".to_string());
    }
    let last = inner
        .last
        .as_ref()
        .ok_or_else(|| "scan a directory before using its entries".to_string())?;
    if last.scan_id != scan_id {
        return Err("stale scan generation; rescan before continuing".to_string());
    }
    Ok(last.index.clone())
}

fn resolve_entry_targets(index: &Index, entry_ids: &[u32]) -> Result<Vec<PathBuf>, String> {
    if entry_ids.is_empty() {
        return Err("no entry ids selected".to_string());
    }
    let mut paths = Vec::with_capacity(entry_ids.len());
    for &raw_id in entry_ids {
        let id = EntryId(raw_id);
        if index.entry(id).is_none() {
            return Err(format!("invalid entry id {raw_id} for the current scan"));
        }
        let path = index
            .path_of(id)
            .ok_or_else(|| format!("cannot resolve path for entry id {raw_id}"))?;
        paths.push(path);
    }
    Ok(paths)
}

/// Returns up to 512 authoritative entry updates from the exact last session.
fn scan_entries_page(
    state: &AppState,
    scan_id: &str,
    offset: usize,
) -> Result<serde_json::Value, String> {
    let inner = state.lock_inner();
    let index = resolve_session_index(&inner, scan_id)?;
    if offset > index.len() {
        return Err(format!(
            "offset {offset} is out of range for a scan with {} entries",
            index.len()
        ));
    }
    let end = offset.saturating_add(RECOVERY_PAGE_SIZE).min(index.len());
    let mut updates = Vec::with_capacity(end - offset);
    for index_in_entries in offset..end {
        let id = EntryId(index_in_entries as u32);
        updates.push(recovery_update(&index, id)?);
    }
    let next_offset = (end < index.len()).then_some(end);
    Ok(serde_json::json!({
        "updates": updates,
        "nextOffset": next_offset
    }))
}

#[tauri::command]
fn list_scan_entries(
    state: tauri::State<'_, AppState>,
    scan_id: String,
    offset: Option<usize>,
) -> Result<serde_json::Value, String> {
    scan_entries_page(&state, &scan_id, offset.unwrap_or(0))
}

fn preview_delete_for(
    state: &AppState,
    scan_id: &str,
    entry_ids: &[u32],
    permanent: bool,
) -> Result<DeletePlan, String> {
    let inner = state.lock_inner();
    let index = resolve_session_index(&inner, scan_id)?;
    let paths = resolve_entry_targets(&index, entry_ids)?;
    let mode = if permanent {
        DeleteMode::Permanent
    } else {
        DeleteMode::Trash
    };
    Ok(DeletePlan::build(paths.iter(), mode))
}

/// Previews a deletion without touching the filesystem.
#[tauri::command]
fn preview_delete(
    state: tauri::State<'_, AppState>,
    scan_id: String,
    entry_ids: Vec<u32>,
    permanent: bool,
) -> Result<DeletePlan, String> {
    preview_delete_for(&state, &scan_id, &entry_ids, permanent)
}

fn delete_for(
    state: &AppState,
    scan_id: &str,
    entry_ids: &[u32],
    permanent: bool,
    request: &DeleteRequest,
) -> Result<DeleteOutcome, String> {
    let inner = state.lock_inner();
    let index = resolve_session_index(&inner, scan_id)?;
    let paths = resolve_entry_targets(&index, entry_ids)?;
    let mode = if permanent {
        DeleteMode::Permanent
    } else {
        DeleteMode::Trash
    };
    let plan = DeletePlan::build(paths.iter(), mode);
    execute(&plan, request).map_err(|error| error.to_string())
}

/// Executes (or dry-runs) a deletion plan.
#[tauri::command]
fn delete(
    state: tauri::State<'_, AppState>,
    scan_id: String,
    entry_ids: Vec<u32>,
    permanent: bool,
    dry_run: bool,
    confirmation: Option<String>,
    journal: Option<String>,
) -> Result<DeleteOutcome, String> {
    let request = DeleteRequest {
        dry_run,
        confirmation,
        journal: journal.map(PathBuf::from),
    };
    delete_for(&state, &scan_id, &entry_ids, permanent, &request)
}

/// Renders the last scan as JSON, CSV, Markdown or HTML.
#[tauri::command]
async fn export_report(
    state: tauri::State<'_, AppState>,
    format: String,
) -> Result<String, String> {
    let format = Format::from_str(&format)?;
    let (index, options) = {
        let inner = state.lock_inner();
        if inner.active.is_some() {
            return Err("scan is still running".to_string());
        }
        let last = inner
            .last
            .as_ref()
            .ok_or_else(|| "scan a directory before exporting a report".to_string())?;
        (
            last.index.clone(),
            ReportOptions {
                source_paths: last.paths.clone(),
                elapsed: last.elapsed,
                cancelled: last.cancelled,
                top_files: 200,
            },
        )
    };
    tokio::task::spawn_blocking(move || {
        let report = Report::from_index(&index, options);
        export(&report, format).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Writes the last scan report to `path`.
#[tauri::command]
async fn save_report(
    state: tauri::State<'_, AppState>,
    format: String,
    path: String,
) -> Result<usize, String> {
    let rendered = export_report(state, format).await?;
    tokio::task::spawn_blocking(move || {
        std::fs::write(&path, rendered.as_bytes())
            .map_err(|error| format!("cannot write {path}: {error}"))?;
        Ok(rendered.len())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Returns the home directory, cwd and a few convenient scan targets.
#[tauri::command]
fn initial_state() -> InitialState {
    let home = dirs::home_dir();
    let mut quick_paths = Vec::new();
    if let Some(home) = &home {
        quick_paths.push(QuickPath {
            label: "Home".to_string(),
            path: home.to_string_lossy().into_owned(),
        });
        for (label, child) in [
            ("Downloads", "Downloads"),
            ("Documents", "Documents"),
            ("Desktop", "Desktop"),
            ("Projects", "Projects"),
            ("Library caches", "Library/Caches"),
        ] {
            let candidate = home.join(child);
            if candidate.is_dir() {
                quick_paths.push(QuickPath {
                    label: label.to_string(),
                    path: candidate.to_string_lossy().into_owned(),
                });
            }
        }
    }

    InitialState {
        home: home.map(|path| path.to_string_lossy().into_owned()),
        cwd: std::env::current_dir()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default(),
        quick_paths,
        journal: diskravel_delete::default_journal_path()
            .map(|path| path.to_string_lossy().into_owned()),
    }
}

fn main() {
    tauri::Builder::default()
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            scan,
            cancel_scan,
            prioritize_scan,
            list_scan_entries,
            preview_delete,
            delete,
            export_report,
            save_report,
            initial_state
        ])
        .run(tauri::generate_context!())
        .expect("error while running the Diskravel GUI");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use diskravel_core::{EntryMeta, IndexBuilder, ScanIssueKind};

    fn file_meta(size: u64) -> EntryMeta {
        EntryMeta::new(EntryKind::File).with_size(size)
    }

    fn dir_meta() -> EntryMeta {
        EntryMeta::new(EntryKind::Directory)
    }

    fn state_with_last(scan_id: &str, index: Index) -> AppState {
        let state = AppState::default();
        {
            let mut inner = state.lock_inner();
            inner.last = Some(LastScan {
                scan_id: scan_id.to_string(),
                index: Arc::new(index),
                paths: Vec::new(),
                elapsed: Duration::ZERO,
                cancelled: false,
            });
        }
        state
    }

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "diskravel-gui-{name}-{}-{unique}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn progress_dto_preserves_counters_and_path() {
        let snapshot = ProgressSnapshot {
            files_scanned: 12,
            dirs_scanned: 3,
            bytes_scanned: 4096,
            errors: 1,
            current_path: Some(PathBuf::from("/tmp/project")),
            elapsed: Duration::from_millis(250),
            files_per_second: 48.0,
            cancelled: true,
            finished: true,
            ..ProgressSnapshot::default()
        };
        let dto = ProgressDto::from(&snapshot);
        assert_eq!(dto.files_scanned, 12);
        assert_eq!(dto.dirs_scanned, 3);
        assert_eq!(dto.bytes_scanned, 4096);
        assert_eq!(dto.errors, 1);
        assert_eq!(dto.current_path.as_deref(), Some("/tmp/project"));
        assert_eq!(dto.elapsed_ms, 250);
        assert!(dto.cancelled);
        assert!(dto.finished);
    }

    #[test]
    fn scan_request_defaults_include_hidden_and_auto_workers() {
        let options = ScanRequest::default().options();
        assert!(options.include_hidden);
        assert!(!options.follow_symlinks);
        assert!(!options.cross_filesystems);
        // 0 means "automatic"; spawn_scan normalises it to the host default.
        assert_eq!(options.workers, 0);
    }

    #[test]
    fn scan_request_flags_map_to_the_scanner() {
        let request = ScanRequest {
            follow_symlinks: true,
            cross_filesystems: true,
            include_hidden: false,
            max_depth: Some(2),
            workers: Some(4),
        };
        let options = request.options();
        assert!(options.follow_symlinks);
        assert!(options.cross_filesystems);
        assert!(!options.include_hidden);
        assert_eq!(options.max_depth, Some(2));
        assert_eq!(options.workers, 4);
    }

    #[test]
    fn initial_state_has_a_working_directory_and_journal() {
        let state = initial_state();
        assert!(!state.cwd.is_empty());
        assert!(state
            .journal
            .as_deref()
            .is_some_and(|path| path.ends_with("delete-journal.jsonl")));
    }

    #[test]
    fn issue_live_updates_use_numeric_entry_ids_and_no_path() {
        let value = live_json(LiveEvent::Issue {
            id: Some(EntryId(7)),
            path: PathBuf::from("/root/denied"),
            issue: Some(ScanIssue::new(ScanIssueKind::Io, "boom")),
            skipped: true,
        });
        assert_eq!(value["type"], "issue");
        assert_eq!(value["id"], 7);
        assert_eq!(value["skipped"], true);
        assert_eq!(value["issue"]["kind"], "Io");
        assert_eq!(value["issue"]["message"], "boom");
        assert!(value.get("path").is_none());
    }

    #[test]
    fn live_entry_updates_carry_numeric_parent_and_node_id() {
        let root_path = PathBuf::from("/root");
        let mut builder = IndexBuilder::new();
        let root = builder.add_root(root_path.clone(), dir_meta());
        let file = builder
            .add_entry(&root_path, Path::new("/root/a.bin"), file_meta(42))
            .unwrap();
        let index = builder.finish();
        let entry = index.entry(file).unwrap().clone();
        let value = live_json(LiveEvent::Entry {
            id: file,
            parent: Some(root),
            path: PathBuf::from("/root/a.bin"),
            entry,
            root: false,
        });
        assert_eq!(value["type"], "entry");
        assert_eq!(value["root"], false);
        assert_eq!(value["parent"], root.0);
        assert!(value["parent"].is_number());
        assert_eq!(value["node"]["id"], file.0);
        assert_eq!(value["node"]["path"], "/root/a.bin");
        assert_eq!(value["node"]["size"], 42);
        assert_eq!(value["node"]["files"], 1);
        assert_eq!(value["node"]["dirs"], 0);
    }

    #[test]
    fn recovery_records_are_own_contributions_with_final_issue_data() {
        let root_path = PathBuf::from("/root");
        let mut builder = IndexBuilder::new();
        let root = builder.add_root(root_path.clone(), dir_meta());
        let sub = builder
            .add_entry(&root_path, Path::new("/root/sub"), dir_meta())
            .unwrap();
        let file = builder
            .add_entry(
                Path::new("/root/sub"),
                Path::new("/root/sub/a.bin"),
                file_meta(100),
            )
            .unwrap();
        builder.record_issue(
            Path::new("/root/sub"),
            ScanIssue::new(ScanIssueKind::PermissionDenied, "denied"),
            true,
        );
        let index = builder.finish();
        assert_eq!(index.entry(root).unwrap().size, 100);

        let state = state_with_last("session-1", index);
        let page = scan_entries_page(&state, "session-1", 0).unwrap();
        let updates = page["updates"].as_array().unwrap();
        assert!(page["nextOffset"].is_null());
        assert_eq!(updates.len(), 3);

        let root_update = &updates[0];
        assert_eq!(root_update["parent"], serde_json::Value::Null);
        assert_eq!(root_update["root"], true);
        assert_eq!(root_update["node"]["id"], root.0);
        assert_eq!(root_update["node"]["size"], 0);
        assert_eq!(root_update["node"]["files"], 0);
        assert_eq!(root_update["node"]["dirs"], 0);
        assert!(root_update["node"]["issue"].is_null());

        let sub_update = &updates[1];
        assert_eq!(sub_update["parent"], root.0);
        assert_eq!(sub_update["root"], false);
        assert_eq!(sub_update["node"]["id"], sub.0);
        assert_eq!(sub_update["node"]["size"], 0);
        assert_eq!(sub_update["node"]["files"], 0);
        assert_eq!(sub_update["node"]["dirs"], 0);
        assert_eq!(sub_update["node"]["skipped"], true);
        assert_eq!(sub_update["node"]["issue"]["kind"], "PermissionDenied");
        assert_eq!(sub_update["node"]["issue"]["message"], "denied");

        let file_update = &updates[2];
        assert_eq!(file_update["parent"], sub.0);
        assert_eq!(file_update["node"]["id"], file.0);
        assert_eq!(file_update["node"]["size"], 100);
        assert_eq!(file_update["node"]["files"], 1);
        assert_eq!(file_update["node"]["dirs"], 0);

        // Simulate the frontend incremental aggregation over recovery records.
        struct Sim {
            parent: Option<u32>,
            size: u64,
            apparent: u64,
            files: u64,
            dirs: u64,
        }
        let mut nodes: HashMap<u32, Sim> = HashMap::new();
        for update in updates {
            let node = &update["node"];
            let id = node["id"].as_u64().unwrap() as u32;
            let parent = update["parent"].as_u64().map(|value| value as u32);
            let size = node["size"].as_u64().unwrap();
            let apparent = node["apparent_size"].as_u64().unwrap();
            let files = node["files"].as_u64().unwrap();
            let dirs = node["dirs"].as_u64().unwrap();
            let is_dir = node["kind"] == "directory";
            nodes.insert(
                id,
                Sim {
                    parent,
                    size,
                    apparent,
                    files,
                    dirs,
                },
            );
            let mut current = parent;
            while let Some(parent_id) = current {
                let parent_node = nodes.get_mut(&parent_id).expect("parent before child");
                parent_node.size += size;
                parent_node.apparent += apparent;
                parent_node.files += files;
                if is_dir {
                    parent_node.dirs += 1;
                }
                current = parent_node.parent;
            }
        }
        let aggregated_root = nodes.get(&root.0).unwrap();
        let index_root = state
            .lock_inner()
            .last
            .as_ref()
            .unwrap()
            .index
            .entry(root)
            .unwrap()
            .clone();
        assert_eq!(aggregated_root.size, index_root.size);
        assert_eq!(aggregated_root.apparent, index_root.apparent_size);
        assert_eq!(aggregated_root.files, index_root.file_count);
        assert_eq!(aggregated_root.dirs, index_root.dir_count);
    }

    #[test]
    fn recovery_pages_are_bounded_to_512_and_end_with_null() {
        let root_path = PathBuf::from("/root");
        let mut builder = IndexBuilder::new();
        builder.add_root(root_path.clone(), dir_meta());
        for index in 0..513 {
            builder
                .add_entry(
                    &root_path,
                    &root_path.join(format!("file-{index}")),
                    file_meta(1),
                )
                .unwrap();
        }
        let index = builder.finish();
        assert_eq!(index.len(), 514);
        let state = state_with_last("session-1", index);

        let first = scan_entries_page(&state, "session-1", 0).unwrap();
        assert_eq!(first["updates"].as_array().unwrap().len(), 512);
        assert_eq!(first["nextOffset"], 512);

        let second = scan_entries_page(&state, "session-1", 512).unwrap();
        assert_eq!(second["updates"].as_array().unwrap().len(), 2);
        assert!(second["nextOffset"].is_null());

        let done = scan_entries_page(&state, "session-1", 514).unwrap();
        assert!(done["updates"].as_array().unwrap().is_empty());
        assert!(done["nextOffset"].is_null());
        assert!(scan_entries_page(&state, "session-1", 515).is_err());
    }

    #[test]
    fn deletion_rejects_stale_generations_and_invalid_ids() {
        let root_path = PathBuf::from("/root");
        let mut builder = IndexBuilder::new();
        let root = builder.add_root(root_path.clone(), dir_meta());
        let file = builder
            .add_entry(&root_path, Path::new("/root/a.bin"), file_meta(10))
            .unwrap();
        let index = builder.finish();
        let state = state_with_last("session-2", index);

        let resolved = resolve_entry_targets(
            state.lock_inner().last.as_ref().unwrap().index.as_ref(),
            &[file.0],
        )
        .unwrap();
        assert_eq!(resolved, vec![PathBuf::from("/root/a.bin")]);

        assert!(scan_entries_page(&state, "session-1", 0).is_err());
        assert!(preview_delete_for(&state, "session-1", &[file.0], false).is_err());
        assert!(preview_delete_for(&state, "session-2", &[9999], false).is_err());
        assert!(preview_delete_for(&state, "session-2", &[], false).is_err());
        assert!(preview_delete_for(&state, "session-2", &[root.0, u32::MAX], false).is_err());

        let request = DeleteRequest {
            dry_run: true,
            confirmation: None,
            journal: None,
        };
        assert!(delete_for(&state, "session-1", &[file.0], false, &request).is_err());
        assert!(delete_for(&state, "session-2", &[9999], false, &request).is_err());

        // Any request while a scan is active is rejected.
        {
            let mut inner = state.lock_inner();
            inner.active = Some(ActiveScan {
                generation: 3,
                cancel: CancellationToken::new(),
            });
        }
        assert!(scan_entries_page(&state, "session-2", 0).is_err());
        assert!(preview_delete_for(&state, "session-2", &[file.0], false).is_err());
        assert!(delete_for(&state, "session-2", &[file.0], false, &request).is_err());
    }

    #[test]
    fn deletion_uses_authoritative_native_paths_and_preserves_dry_run() {
        let temp = TempDir::new("delete");
        let victim = temp.path().join("victim.txt");
        std::fs::write(&victim, b"hello").unwrap();
        let root_path = temp.path().to_path_buf();

        let mut builder = IndexBuilder::new();
        let root = builder.add_root(root_path.clone(), dir_meta());
        let file = builder
            .add_entry(&root_path, &victim, file_meta(5))
            .unwrap();
        let index = builder.finish();
        let state = state_with_last("session-7", index);

        let plan = preview_delete_for(&state, "session-7", &[file.0], false).unwrap();
        assert_eq!(plan.mode, DeleteMode::Trash);
        assert_eq!(plan.targets.len(), 1);
        assert_eq!(plan.targets[0].path, victim);
        assert!(plan.executable);

        let permanent = preview_delete_for(&state, "session-7", &[file.0], true).unwrap();
        assert_eq!(permanent.mode, DeleteMode::Permanent);

        let outcome = delete_for(
            &state,
            "session-7",
            &[file.0],
            false,
            &DeleteRequest {
                dry_run: true,
                confirmation: None,
                journal: None,
            },
        )
        .unwrap();
        assert!(outcome.dry_run);
        assert_eq!(outcome.results.len(), 1);
        assert_eq!(outcome.results[0].path, victim);
        assert_eq!(
            outcome.results[0].status,
            diskravel_delete::OutcomeStatus::WouldDelete
        );
        assert!(victim.exists(), "dry run must not touch the filesystem");

        // The root entry is still addressable by its numeric id.
        let root_plan = preview_delete_for(&state, "session-7", &[root.0], false).unwrap();
        assert_eq!(root_plan.targets[0].path, root_path);
    }

    #[cfg(unix)]
    #[test]
    fn native_lossy_path_collisions_resolve_by_entry_id_not_display_path() {
        use std::ffi::{OsStr, OsString};
        use std::os::unix::ffi::OsStringExt;

        let temp = TempDir::new("lossy");
        let first_name = OsString::from_vec(b"same-\xff.bin".to_vec());
        let second_name = OsString::from_vec(b"same-\xfe.bin".to_vec());
        assert_eq!(first_name.to_string_lossy(), second_name.to_string_lossy());
        let first_path = temp.path().join(&first_name);
        let second_path = temp.path().join(&second_name);
        // Some filesystems reject raw non-UTF-8 names; target resolution is
        // index-based and still exact either way.
        let first_created = std::fs::write(&first_path, b"a").is_ok();
        let second_created = std::fs::write(&second_path, b"bb").is_ok();

        let root_path = temp.path().to_path_buf();
        let mut builder = IndexBuilder::new();
        let root = builder.add_root(root_path.clone(), dir_meta());
        let first = builder
            .add_entry(&root_path, &first_path, file_meta(1))
            .unwrap();
        let second = builder
            .add_entry(&root_path, &second_path, file_meta(2))
            .unwrap();
        let index = builder.finish();

        // Native paths stay distinct in the index and recovery lookup.
        assert_eq!(
            index.path_of(first).unwrap().as_os_str(),
            first_path.as_os_str()
        );
        assert_eq!(
            index.path_of(second).unwrap().as_os_str(),
            second_path.as_os_str()
        );
        let state = state_with_last("session-lossy", index);

        let page = scan_entries_page(&state, "session-lossy", 0).unwrap();
        let updates = page["updates"].as_array().unwrap();
        let first_update = updates
            .iter()
            .find(|update| update["node"]["id"] == first.0)
            .unwrap();
        let second_update = updates
            .iter()
            .find(|update| update["node"]["id"] == second.0)
            .unwrap();
        assert_eq!(first_update["parent"], root.0);
        assert_eq!(second_update["parent"], root.0);
        // Display strings collide, but ids/parents distinguish the entries.
        assert_eq!(first_update["node"]["path"], second_update["node"]["path"]);
        assert_ne!(first_update["node"]["id"], second_update["node"]["id"]);

        let resolved = resolve_entry_targets(
            state.lock_inner().last.as_ref().unwrap().index.as_ref(),
            &[second.0],
        )
        .unwrap();
        assert_eq!(resolved.len(), 1);
        assert_eq!(resolved[0].as_os_str(), second_path.as_os_str());
        assert_ne!(resolved[0].as_os_str(), OsStr::new(&first_name));

        let plan = preview_delete_for(&state, "session-lossy", &[second.0], false).unwrap();
        assert_eq!(plan.targets.len(), 1);
        assert_eq!(plan.targets[0].path.as_os_str(), second_path.as_os_str());
        if first_created && second_created {
            assert_eq!(plan.targets[0].size, 2);
        }

        let outcome = delete_for(
            &state,
            "session-lossy",
            &[first.0, second.0],
            false,
            &DeleteRequest {
                dry_run: true,
                confirmation: None,
                journal: None,
            },
        )
        .unwrap();
        assert_eq!(outcome.results.len(), 2);
        if first_created {
            assert!(first_path.exists());
        }
        if second_created {
            assert!(second_path.exists());
        }
    }

    #[test]
    fn invalid_skipped_root_produces_an_error_message() {
        let missing = PathBuf::from("/definitely/not/here");
        let mut builder = IndexBuilder::new();
        let mut meta = EntryMeta::new(EntryKind::Other);
        meta.issue = Some(ScanIssue::new(ScanIssueKind::NotFound, "No such file"));
        meta.skipped = true;
        builder.add_root(missing.clone(), meta);
        let index = builder.finish();
        let error = invalid_root_error(&missing, &index).expect("invalid root error");
        assert!(error.contains("/definitely/not/here"));
        assert!(error.contains("No such file"));
    }

    #[test]
    fn active_scan_guard_clears_only_its_own_generation() {
        let state = AppState::default();
        {
            let mut inner = state.lock_inner();
            inner.active = Some(ActiveScan {
                generation: 2,
                cancel: CancellationToken::new(),
            });
            inner.priority = Some(ScanPriority::default());
        }
        drop(ActiveScanGuard {
            state: &state,
            generation: 2,
        });
        {
            let inner = state.lock_inner();
            assert!(inner.active.is_none());
            assert!(inner.priority.is_none());
        }

        {
            let mut inner = state.lock_inner();
            inner.active = Some(ActiveScan {
                generation: 3,
                cancel: CancellationToken::new(),
            });
        }
        drop(ActiveScanGuard {
            state: &state,
            generation: 2,
        });
        assert_eq!(state.lock_inner().active.as_ref().unwrap().generation, 3);
    }
}
