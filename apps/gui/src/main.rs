//! Desktop GUI for Diskravel: a Tauri shell around the shared scanner,
//! report and deletion crates.
//!
//! The frontend is plain HTML/CSS/Canvas (no bundler), so `cargo run -p
//! diskravel-gui` is enough to launch the app. All filesystem work happens in
//! the Rust commands below; the webview only renders the scanned tree.

use std::path::PathBuf;
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use diskravel_delete::{execute, DeleteMode, DeleteOutcome, DeletePlan, DeleteRequest};
use diskravel_report::{export, Format, Report, ReportOptions};
use diskravel_scanner::{
    spawn_scan_live, LiveEvent, ProgressSnapshot, ScanOptions, ScanPhase, ScanPriority,
};
use serde::{Deserialize, Serialize};
use tauri::Emitter;
use tokio_util::sync::CancellationToken;

/// Everything the commands need to remember between invocations.
#[derive(Default)]
struct AppState {
    last: Mutex<Option<LastScan>>,
    cancel: Mutex<Option<CancellationToken>>,
    priority: Mutex<Option<ScanPriority>>,
}

struct LastScan {
    index: Arc<diskravel_core::Index>,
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

fn live_json(event: LiveEvent) -> serde_json::Value {
    match event {
        LiveEvent::Entry { path, entry, root } => {
            let kind = match entry.kind {
                diskravel_core::EntryKind::File => "file",
                diskravel_core::EntryKind::Directory => "directory",
                diskravel_core::EntryKind::Symlink => "symlink",
                diskravel_core::EntryKind::Other => "other",
            };
            let issue = entry.issue.as_ref().map(
                |i| serde_json::json!({"kind": format!("{:?}", i.kind), "message": i.message}),
            );
            let modified = entry
                .modified
                .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs());
            serde_json::json!({"type":"entry", "root":root, "parent":path.parent().map(|p| p.to_string_lossy().into_owned()), "node": {
                "name": entry.name_lossy(), "path": path.to_string_lossy(), "kind": kind,
                "size": entry.size, "apparent_size":entry.apparent_size,
                "files": u64::from(entry.kind.is_file()), "dirs":0, "depth":entry.depth,
                "modified_unix":modified, "hidden":entry.is_hidden, "symlink":entry.is_symlink,
                "skipped":entry.skipped, "hard_link_duplicate":entry.hard_link_duplicate,
                "issue":issue, "children":[]
            }})
        }
        LiveEvent::Issue {
            path,
            issue,
            skipped,
        } => serde_json::json!({
            "type":"issue", "path":path.to_string_lossy(), "skipped":skipped,
            "issue":issue.map(|i| serde_json::json!({"kind":format!("{:?}", i.kind), "message":i.message}))
        }),
    }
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

/// Scans `path`, streaming entries and returning a compact summary.
#[tauri::command]
async fn scan(
    window: tauri::Window,
    state: tauri::State<'_, AppState>,
    path: String,
    scan_id: String,
    options: Option<ScanRequest>,
) -> Result<serde_json::Value, String> {
    let path = PathBuf::from(&path);
    let options = options.unwrap_or_default();
    let started = Instant::now();
    let cancel = CancellationToken::new();
    {
        let mut active = state
            .cancel
            .lock()
            .map_err(|_| "scan state poisoned".to_string())?;
        if active.is_some() {
            return Err("a scan is already running".to_string());
        }
        *active = Some(cancel.clone());
    }
    let (session, mut live) = spawn_scan_live([path.clone()], options.options(), cancel.clone());
    *state
        .priority
        .lock()
        .map_err(|_| "scan state poisoned".to_string())? = Some(session.priority_handle());
    let mut progress_tick = tokio::time::interval(Duration::from_millis(100));
    let mut batches = 0u64;
    let mut sent_entries = 0usize;
    let mut emit_failed = false;

    loop {
        tokio::select! {
            batch = live.recv() => match batch {
                Some(batch) => {
                    let entries = batch.iter().filter(|event| matches!(event, LiveEvent::Entry { .. })).count();
                    let updates: Vec<_> = batch.into_iter().map(live_json).collect();
                    let sequence = batches + 1;
                    if window.emit("scan-entries", serde_json::json!({"scanId":scan_id,"sequence":sequence,"updates":updates})).is_ok() {
                        batches = sequence;
                        sent_entries += entries;
                    } else { emit_failed = true; }
                }
                None => break,
            },
            _ = progress_tick.tick() => {
                let snapshot = session.snapshot();
                let _ = window.emit("scan-progress", serde_json::json!({"scanId":scan_id,"progress":ProgressDto::from(&snapshot)}));
            }
        }
    }

    loop {
        let snapshot = session.snapshot();
        let _ = window.emit(
            "scan-progress",
            serde_json::json!({"scanId":scan_id,"progress":ProgressDto::from(&snapshot)}),
        );
        if snapshot.finished {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    let result = session.wait().await;
    let index = result.index;
    let cancelled = result.cancelled || cancel.is_cancelled();
    let json = serde_json::json!({
        "cancelled": cancelled,
        "batches": batches,
        "stream_complete": !emit_failed && sent_entries == index.len(),
        "totals": {
            "size": index.total_size(), "apparent_size": index.total_apparent_size(),
            "files": index.total_files(), "dirs": index.total_dirs(),
            "max_depth": index.max_depth(), "issues": index.issue_count(), "skipped": index.skipped_count()
        }
    });

    let mut last = state
        .last
        .lock()
        .map_err(|_| "scan state poisoned".to_string())?;
    *last = Some(LastScan {
        index: Arc::new(index),
        paths: vec![path],
        elapsed: started.elapsed(),
        cancelled,
    });
    *state
        .priority
        .lock()
        .map_err(|_| "scan state poisoned".to_string())? = None;
    *state
        .cancel
        .lock()
        .map_err(|_| "scan state poisoned".to_string())? = None;

    Ok(json)
}

#[tauri::command]
fn prioritize_scan(state: tauri::State<'_, AppState>, path: String) -> Result<(), String> {
    if let Some(priority) = state
        .priority
        .lock()
        .map_err(|_| "scan state poisoned".to_string())?
        .as_ref()
    {
        priority.set(Some(PathBuf::from(path)));
    }
    Ok(())
}

/// Requests cancellation of the running scan.
#[tauri::command]
fn cancel_scan(state: tauri::State<'_, AppState>) -> bool {
    let Ok(cancel) = state.cancel.lock() else {
        return false;
    };
    match cancel.as_ref() {
        Some(token) => {
            token.cancel();
            true
        }
        None => false,
    }
}

fn ensure_idle(state: &AppState) -> Result<(), String> {
    let active = state
        .cancel
        .lock()
        .map_err(|_| "scan state poisoned".to_string())?;
    if active.is_some() {
        Err("scan is still running".to_string())
    } else {
        Ok(())
    }
}

/// Previews a deletion without touching the filesystem.
#[tauri::command]
fn preview_delete(
    state: tauri::State<'_, AppState>,
    paths: Vec<String>,
    permanent: bool,
) -> Result<DeletePlan, String> {
    ensure_idle(&state)?;
    let mode = if permanent {
        DeleteMode::Permanent
    } else {
        DeleteMode::Trash
    };
    Ok(DeletePlan::build(paths.iter().map(PathBuf::from), mode))
}

/// Executes (or dry-runs) a deletion plan.
#[tauri::command]
fn delete(
    state: tauri::State<'_, AppState>,
    paths: Vec<String>,
    permanent: bool,
    dry_run: bool,
    confirmation: Option<String>,
    journal: Option<String>,
) -> Result<DeleteOutcome, String> {
    ensure_idle(&state)?;
    let mode = if permanent {
        DeleteMode::Permanent
    } else {
        DeleteMode::Trash
    };
    let plan = DeletePlan::build(paths.iter().map(PathBuf::from), mode);
    execute(
        &plan,
        &DeleteRequest {
            dry_run,
            confirmation,
            journal: journal.map(PathBuf::from),
        },
    )
    .map_err(|error| error.to_string())
}

/// Renders the last scan as JSON, CSV, Markdown or HTML.
#[tauri::command]
async fn export_report(
    state: tauri::State<'_, AppState>,
    format: String,
) -> Result<String, String> {
    ensure_idle(&state)?;
    let format = Format::from_str(&format)?;
    let (index, options) = {
        let last = state
            .last
            .lock()
            .map_err(|_| "scan state poisoned".to_string())?;
        let last = last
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
}
