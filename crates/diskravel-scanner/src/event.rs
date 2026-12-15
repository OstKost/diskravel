//! Internal scan events and the single-threaded index collector.
//!
//! Traversal workers produce events concurrently; the collector is the only
//! writer of the [`IndexBuilder`]. That keeps the index build lock-free while
//! still allowing many directories to be read in parallel.

use std::path::{Path, PathBuf};

use diskravel_core::{Entry, EntryKind, EntryMeta, IndexBuilder, ScanIssue};
use diskravel_fs::{FsEntryInfo, FsEntryKind};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// A batchable notification for entries accepted into the scan index.
#[derive(Clone, Debug)]
pub enum LiveEvent {
    Entry {
        path: PathBuf,
        entry: Entry,
        root: bool,
    },
    Issue {
        path: PathBuf,
        issue: Option<ScanIssue>,
        skipped: bool,
    },
}

pub(crate) enum ScanEvent {
    /// A scan root. Sent before any event below it.
    Root { path: PathBuf, meta: EntryMeta },
    /// A child entry. The collector derives its parent from `path`.
    Entry { path: PathBuf, meta: EntryMeta },
    /// An issue for an entry that has already been emitted (for example a
    /// directory whose `read_dir` failed).
    Issue {
        path: PathBuf,
        issue: Option<ScanIssue>,
        skipped: bool,
    },
}

pub(crate) fn kind_of(kind: FsEntryKind) -> EntryKind {
    match kind {
        FsEntryKind::File => EntryKind::File,
        FsEntryKind::Directory => EntryKind::Directory,
        FsEntryKind::Symlink => EntryKind::Symlink,
        FsEntryKind::Other => EntryKind::Other,
    }
}

pub(crate) fn meta_from_fs(info: &FsEntryInfo) -> EntryMeta {
    let kind = kind_of(info.kind);
    let mut meta = EntryMeta::new(kind).with_size(info.len);
    meta.modified = info.modified;
    meta.link_count = info.link_count;
    meta.file_id = info.file_id;
    meta.is_symlink = info.is_symlink;
    meta.is_hidden = info.is_hidden;
    meta
}

pub(crate) async fn collect(
    mut receiver: mpsc::Receiver<ScanEvent>,
    cancel: CancellationToken,
    mut builder: IndexBuilder,
    live: Option<mpsc::Sender<Vec<LiveEvent>>>,
) -> IndexBuilder {
    let mut batch = Vec::new();
    let mut ticker = tokio::time::interval(std::time::Duration::from_millis(100));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            biased;
            _ = cancel.cancelled() => break,
            _ = ticker.tick(), if live.is_some() && !batch.is_empty() => {
                if let Some(sender) = &live {
                    let permit = tokio::select! { biased; _ = cancel.cancelled() => break, result = sender.reserve() => result };
                    if let Ok(permit) = permit { permit.send(std::mem::take(&mut batch)); } else { batch.clear(); }
                }
            }
            event = receiver.recv() => {
                let Some(event) = event else {
                    break;
                };
                if let Some(update) = apply(&mut builder, event, live.is_some()) {
                    batch.push(update);
                    if batch.len() >= 512 {
                        if let Some(sender) = &live {
                            let permit = tokio::select! { biased; _ = cancel.cancelled() => break, result = sender.reserve() => result };
                            if let Ok(permit) = permit { permit.send(std::mem::take(&mut batch)); } else { batch.clear(); }
                        }
                    }
                }
            }
        }
    }
    if let Some(sender) = &live {
        if !batch.is_empty() {
            tokio::select! {
                biased;
                _ = cancel.cancelled() => { let _ = tokio::time::timeout(std::time::Duration::from_millis(500), sender.send(batch)).await; }
                permit = sender.reserve() => {
                    if let Ok(permit) = permit { permit.send(batch); }
                }
            }
        }
    }
    builder
}

fn apply(builder: &mut IndexBuilder, event: ScanEvent, live: bool) -> Option<LiveEvent> {
    match event {
        ScanEvent::Root { path, meta } => {
            let id = builder.add_root(path.clone(), meta);
            live.then(|| LiveEvent::Entry {
                path,
                entry: builder.entry(id).unwrap().clone(),
                root: true,
            })
        }
        ScanEvent::Entry { path, meta } => {
            let parent = path.parent().unwrap_or_else(|| Path::new(""));
            if let Some(id) = builder.add_entry(parent, &path, meta) {
                live.then(|| LiveEvent::Entry {
                    path,
                    entry: builder.entry(id).unwrap().clone(),
                    root: false,
                })
            } else {
                // A directory disappeared between being emitted and the
                // collector processing its children. Keep the counter honest.
                builder.note_issue();
                None
            }
        }
        ScanEvent::Issue {
            path,
            issue,
            skipped,
        } => {
            builder.record_issue_opt(&path, issue.clone(), skipped);
            live.then_some(LiveEvent::Issue {
                path,
                issue,
                skipped,
            })
        }
    }
}
