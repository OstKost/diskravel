//! Internal scan events and the single-threaded index collector.
//!
//! Traversal workers produce events concurrently; the collector is the only
//! writer of the [`IndexBuilder`]. That keeps the index build lock-free while
//! still allowing many directories to be read in parallel.

use std::path::{Path, PathBuf};

use diskravel_core::{EntryKind, EntryMeta, IndexBuilder, ScanIssue};
use diskravel_fs::{FsEntryInfo, FsEntryKind};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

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
) -> IndexBuilder {
    loop {
        tokio::select! {
            biased;
            _ = cancel.cancelled() => break,
            event = receiver.recv() => {
                let Some(event) = event else {
                    break;
                };
                apply(&mut builder, event);
            }
        }
    }
    builder
}

fn apply(builder: &mut IndexBuilder, event: ScanEvent) {
    match event {
        ScanEvent::Root { path, meta } => {
            builder.add_root(path, meta);
        }
        ScanEvent::Entry { path, meta } => {
            let parent = path.parent().unwrap_or_else(|| Path::new(""));
            if builder.add_entry(parent, &path, meta).is_none() {
                // A directory disappeared between being emitted and the
                // collector processing its children. Keep the counter honest.
                builder.note_issue();
            }
        }
        ScanEvent::Issue {
            path,
            issue,
            skipped,
        } => {
            builder.record_issue_opt(&path, issue, skipped);
        }
    }
}
