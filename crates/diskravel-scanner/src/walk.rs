//! Parallel directory traversal.
//!
//! Each directory is read on a blocking thread (`spawn_blocking`) and the
//! discovered child directories are scheduled back onto a supervisor task.
//! Concurrency is bounded by a semaphore, cancellation is checked for every
//! directory entry, and all entry-level errors become non-fatal events.

use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use diskravel_core::{EntryKind, EntryMeta, FileId, ScanIssue, ScanIssueKind};
use diskravel_fs as fs;
use tokio::sync::{mpsc, Semaphore};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

use crate::event::{self, ScanEvent};
use crate::progress::ProgressTracker;
use crate::{ScanOptions, ScanPriority};

#[derive(Clone, Debug)]
pub(crate) struct DirTask {
    pub path: PathBuf,
    /// Depth of this directory. Roots are `0`.
    pub depth: u32,
    /// Device/volume of the scan root, for cross-filesystem checks.
    pub root_device: Option<u64>,
}

pub(crate) struct Context {
    pub options: ScanOptions,
    pub cancel: CancellationToken,
    pub events: mpsc::Sender<ScanEvent>,
    pub dirs: mpsc::UnboundedSender<DirTask>,
    pub tracker: Arc<ProgressTracker>,
    priority: ScanPriority,
    visited_dirs: Mutex<HashSet<FileId>>,
    semaphore: Arc<Semaphore>,
}

impl Context {
    pub(crate) fn new(
        options: ScanOptions,
        cancel: CancellationToken,
        events: mpsc::Sender<ScanEvent>,
        dirs: mpsc::UnboundedSender<DirTask>,
        tracker: Arc<ProgressTracker>,
        priority: ScanPriority,
    ) -> Self {
        let semaphore = Arc::new(Semaphore::new(options.workers.max(1)));
        Self {
            options,
            cancel,
            events,
            dirs,
            tracker,
            priority,
            visited_dirs: Mutex::new(HashSet::new()),
            semaphore,
        }
    }

    /// Records the identity of a directory. Returns `false` when it was
    /// already visited (a symlink/reparse-point cycle).
    pub(crate) fn mark_dir_visited(&self, id: FileId) -> bool {
        let mut visited = self
            .visited_dirs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        visited.insert(id)
    }

    pub(crate) fn take_issue(&self, issue: ScanIssue, skipped: bool) -> (Option<ScanIssue>, bool) {
        self.tracker.record_issue();
        if skipped {
            self.tracker.record_skipped();
        }
        // The index builder applies `max_issues` itself, so every issue is
        // counted even when its message is dropped.
        (Some(issue), skipped)
    }
}

pub(crate) async fn supervise(ctx: Arc<Context>, mut dirs: mpsc::UnboundedReceiver<DirTask>) {
    let mut tasks = JoinSet::new();
    let mut pending = 0usize;
    let mut dirs_closed = false;
    let mut normal = VecDeque::<DirTask>::new();
    let mut preferred = VecDeque::<DirTask>::new();
    let mut priority = None::<PathBuf>;

    loop {
        let current_priority = ctx.priority.get();
        if current_priority != priority {
            normal.append(&mut preferred);
            let mut remaining = VecDeque::new();
            while let Some(task) = normal.pop_front() {
                if current_priority
                    .as_ref()
                    .is_some_and(|path| task.path.starts_with(path))
                {
                    preferred.push_back(task);
                } else {
                    remaining.push_back(task);
                }
            }
            normal = remaining;
            priority = current_priority;
        }
        // Drain discovered directories before selecting work, so a recently
        // requested branch can overtake already queued siblings.
        if pending < ctx.options.workers && !dirs_closed {
            for _ in 0..4096 {
                match dirs.try_recv() {
                    Ok(task) => {
                        if priority
                            .as_ref()
                            .is_some_and(|path| task.path.starts_with(path))
                        {
                            preferred.push_back(task);
                        } else {
                            normal.push_back(task);
                        }
                    }
                    Err(mpsc::error::TryRecvError::Empty) => break,
                    Err(mpsc::error::TryRecvError::Disconnected) => {
                        dirs_closed = true;
                        break;
                    }
                }
            }
        }
        while pending < ctx.options.workers {
            let Some(task) = preferred.pop_front().or_else(|| normal.pop_front()) else {
                break;
            };
            spawn_task(&ctx, &mut tasks, &mut pending, task);
        }
        if pending == 0 && normal.is_empty() && preferred.is_empty() && !dirs_closed {
            match dirs.try_recv() {
                Ok(task) => {
                    normal.push_back(task);
                    continue;
                }
                Err(mpsc::error::TryRecvError::Empty) => break,
                Err(mpsc::error::TryRecvError::Disconnected) => dirs_closed = true,
            }
        }
        if pending == 0 && normal.is_empty() && preferred.is_empty() && dirs_closed {
            break;
        }

        tokio::select! {
            biased;
            _ = ctx.cancel.cancelled() => {
                tasks.abort_all();
                break;
            }
            joined = tasks.join_next(), if pending > 0 => {
                pending = pending.saturating_sub(1);
                if matches!(joined, Some(Err(_))) {
                    // A worker panicked. Keep scanning the remaining branches.
                    ctx.tracker.record_issue();
                }
            }
            task = dirs.recv(), if !dirs_closed => {
                match task {
                    Some(task) => {
                        if priority.as_ref().is_some_and(|path| task.path.starts_with(path)) {
                            preferred.push_back(task);
                        } else {
                            normal.push_back(task);
                        }
                    },
                    None => dirs_closed = true,
                }
            }
        }
    }

    tasks.shutdown().await;
}

fn spawn_task(ctx: &Arc<Context>, tasks: &mut JoinSet<()>, pending: &mut usize, task: DirTask) {
    *pending += 1;
    tasks.spawn(process_dir(ctx.clone(), task));
}

async fn process_dir(ctx: Arc<Context>, task: DirTask) {
    let permit = tokio::select! {
        biased;
        _ = ctx.cancel.cancelled() => return,
        permit = ctx.semaphore.clone().acquire_owned() => {
            match permit {
                Ok(permit) => permit,
                Err(_) => return,
            }
        }
    };

    let path = task.path.clone();
    let blocking_ctx = ctx.clone();
    if let Err(error) =
        tokio::task::spawn_blocking(move || read_dir_blocking(&blocking_ctx, task)).await
    {
        let (issue, skipped) = ctx.take_issue(
            ScanIssue::new(ScanIssueKind::Io, format!("scanner worker failed: {error}")),
            true,
        );
        let _ = ctx
            .events
            .send(ScanEvent::Issue {
                path,
                issue,
                skipped,
            })
            .await;
    }
    drop(permit);
}

fn read_dir_blocking(ctx: &Context, task: DirTask) {
    if ctx.cancel.is_cancelled() {
        return;
    }
    ctx.tracker.set_current_path(&task.path);

    let read_dir = match fs::read_dir(&task.path) {
        Ok(read_dir) => read_dir,
        Err(error) => {
            let (issue, skipped) = ctx.take_issue(ScanIssue::from_io(&error), true);
            let _ = ctx.events.blocking_send(ScanEvent::Issue {
                path: task.path,
                issue,
                skipped,
            });
            return;
        }
    };

    for entry in read_dir {
        if ctx.cancel.is_cancelled() {
            return;
        }

        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                let (issue, skipped) = ctx.take_issue(ScanIssue::from_io(&error), false);
                if ctx
                    .events
                    .blocking_send(ScanEvent::Issue {
                        path: task.path.clone(),
                        issue,
                        skipped,
                    })
                    .is_err()
                {
                    return;
                }
                continue;
            }
        };

        // `ReadDir` may return extended-length paths on Windows; keep the
        // index paths in normal form so parent lookups and UI paths remain
        // stable.
        let path = fs::platform::strip_verbatim(entry.path());
        let info = match fs::inspect(&path, ctx.options.follow_symlinks) {
            Ok(info) => info,
            Err(error) => {
                let (issue, skipped) = ctx.take_issue(ScanIssue::from_io(&error), true);
                let mut meta = EntryMeta::new(EntryKind::Other);
                meta.issue = issue;
                meta.skipped = skipped;
                ctx.tracker.record_entry(EntryKind::Other, 0);
                if ctx
                    .events
                    .blocking_send(ScanEvent::Entry { path, meta })
                    .is_err()
                {
                    return;
                }
                continue;
            }
        };

        if !ctx.options.include_hidden && info.is_hidden {
            continue;
        }

        let depth = task.depth.saturating_add(1);
        if ctx
            .options
            .max_depth
            .is_some_and(|max_depth| depth > max_depth)
        {
            continue;
        }
        let at_max_depth = ctx
            .options
            .max_depth
            .is_some_and(|max_depth| depth >= max_depth);
        let is_dir = info.kind.is_dir();

        let cross_filesystem = is_dir
            && !ctx.options.cross_filesystems
            && crosses_filesystem(task.root_device, info.device);

        let mut issue = None;
        let mut skipped = false;
        if cross_filesystem {
            issue = Some(ScanIssue::new(
                ScanIssueKind::CrossFilesystem,
                format!(
                    "skipped mount on another filesystem ({:?} != {:?})",
                    info.device, task.root_device
                ),
            ));
            skipped = true;
        }

        let mut looped = false;
        if is_dir && !cross_filesystem && !at_max_depth && ctx.options.follow_symlinks {
            if let Some(id) = info.file_id {
                looped = !ctx.mark_dir_visited(id);
            }
        }
        if looped {
            issue = Some(ScanIssue::new(
                ScanIssueKind::LoopDetected,
                "directory was already visited through another path",
            ));
            skipped = true;
        }
        if at_max_depth && is_dir && issue.is_none() {
            issue = Some(ScanIssue::new(
                ScanIssueKind::MaxDepth,
                "maximum scan depth reached",
            ));
            skipped = true;
        }

        let (stored_issue, skipped) = match issue {
            Some(issue) => ctx.take_issue(issue, skipped),
            None => (None, false),
        };

        let mut meta = event::meta_from_fs(&info);
        meta.issue = stored_issue;
        meta.skipped = skipped;
        ctx.tracker.record_entry(meta.kind, meta.apparent_size);

        let traverse = is_dir && !skipped;
        let child_path = traverse.then(|| path.clone());

        if ctx
            .events
            .blocking_send(ScanEvent::Entry { path, meta })
            .is_err()
        {
            return;
        }

        if let Some(path) = child_path {
            if ctx
                .dirs
                .send(DirTask {
                    path,
                    depth,
                    root_device: task.root_device,
                })
                .is_err()
            {
                return;
            }
        }
    }
}

fn crosses_filesystem(root_device: Option<u64>, entry_device: Option<u64>) -> bool {
    match (root_device, entry_device) {
        (Some(root), Some(entry)) => root != entry,
        // If the platform cannot report a device id, do not stop the scan.
        _ => false,
    }
}
