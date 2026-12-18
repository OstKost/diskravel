//! Internal scan events and the single-threaded index collector.
//!
//! Traversal workers produce events concurrently; the collector is the only
//! writer of the [`IndexBuilder`]. That keeps the index build lock-free while
//! still allowing many directories to be read in parallel.

use std::path::{Path, PathBuf};

use diskravel_core::{Entry, EntryId, EntryKind, EntryMeta, IndexBuilder, ScanIssue};
use diskravel_fs::{FsEntryInfo, FsEntryKind};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// A batchable notification for entries accepted into the scan index.
#[derive(Clone, Debug)]
pub enum LiveEvent {
    Entry {
        /// Authoritative index id of the accepted entry.
        id: EntryId,
        /// Parent entry id, or `None` for a scan root.
        parent: Option<EntryId>,
        path: PathBuf,
        entry: Entry,
        root: bool,
    },
    Issue {
        /// Entry the final issue belongs to, when it is still known.
        id: Option<EntryId>,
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
) -> (IndexBuilder, bool) {
    let mut batch = Vec::new();
    let mut live_updates_complete = true;
    let mut ticker = tokio::time::interval(std::time::Duration::from_millis(100));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            biased;
            _ = cancel.cancelled() => break,
            _ = ticker.tick(), if live.is_some() && !batch.is_empty() => {
                if let Some(sender) = &live {
                    let permit = tokio::select! { biased; _ = cancel.cancelled() => break, result = sender.reserve() => result };
                    if let Ok(permit) = permit { permit.send(std::mem::take(&mut batch)); } else { live_updates_complete = false; batch.clear(); }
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
                            if let Ok(permit) = permit { permit.send(std::mem::take(&mut batch)); } else { live_updates_complete = false; batch.clear(); }
                        }
                    }
                }
            }
        }
    }
    if let Some(sender) = &live {
        if !batch.is_empty() {
            live_updates_complete &= tokio::select! {
                biased;
                _ = cancel.cancelled() => matches!(tokio::time::timeout(std::time::Duration::from_millis(500), sender.send(batch)).await, Ok(Ok(()))),
                permit = sender.reserve() => {
                    if let Ok(permit) = permit { permit.send(batch); true } else { false }
                }
            };
        }
    }
    (builder, live_updates_complete)
}

fn apply(builder: &mut IndexBuilder, event: ScanEvent, live: bool) -> Option<LiveEvent> {
    match event {
        ScanEvent::Root { path, meta } => {
            let id = builder.add_root(path.clone(), meta);
            live.then(|| live_entry(builder, id, path, true)).flatten()
        }
        ScanEvent::Entry { path, meta } => {
            let parent = path.parent().unwrap_or_else(|| Path::new(""));
            if let Some(id) = builder.add_entry(parent, &path, meta) {
                live.then(|| live_entry(builder, id, path, false)).flatten()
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
            if !live {
                builder.record_issue_opt(&path, issue, skipped);
                return None;
            }
            builder.record_issue_opt(&path, issue.clone(), skipped);
            let id = builder.entry_id_for_path(&path);
            // Publish the issue data stored in the authoritative entry, so a
            // live update cannot disagree with the final index (for example
            // when `max_issues` drops a message or an earlier issue is kept).
            let (issue, skipped) = match id.and_then(|id| builder.entry(id)) {
                Some(entry) => (entry.issue.clone(), entry.skipped),
                None => (issue, skipped),
            };
            Some(LiveEvent::Issue {
                id,
                path,
                issue,
                skipped,
            })
        }
    }
}

fn live_entry(builder: &IndexBuilder, id: EntryId, path: PathBuf, root: bool) -> Option<LiveEvent> {
    let entry = builder.entry(id)?.clone();
    Some(LiveEvent::Entry {
        id,
        parent: entry.parent,
        path,
        entry,
        root,
    })
}

#[cfg(test)]
#[tokio::test]
async fn undelivered_issue_marks_live_updates_incomplete() {
    let path = PathBuf::from("root");
    let mut builder = IndexBuilder::new();
    let id = builder.add_root(path.clone(), EntryMeta::new(EntryKind::Directory));
    let (events, receiver) = mpsc::channel(1);
    events
        .try_send(ScanEvent::Issue {
            path,
            issue: Some(ScanIssue::new(
                diskravel_core::ScanIssueKind::PermissionDenied,
                "test denied",
            )),
            skipped: true,
        })
        .unwrap();
    drop(events);
    let (live, updates) = mpsc::channel(1);
    drop(updates);

    let (builder, complete) =
        collect(receiver, CancellationToken::new(), builder, Some(live)).await;
    assert!(!complete);
    assert!(builder.entry(id).unwrap().skipped);
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    use diskravel_core::{EntryKind, EntryMeta};

    #[test]
    fn live_entries_keep_lossy_colliding_native_paths_and_ids_distinct() {
        let root_path = PathBuf::from("/scan-root");
        let first_name = OsString::from_vec(b"collision-\xff.bin".to_vec());
        let second_name = OsString::from_vec(b"collision-\xfe.bin".to_vec());
        assert_eq!(
            first_name.to_string_lossy(),
            second_name.to_string_lossy(),
            "fixture must collide after lossy conversion"
        );
        let first_path = root_path.join(&first_name);
        let second_path = root_path.join(&second_name);

        let mut builder = IndexBuilder::new();
        let root_event = apply(
            &mut builder,
            ScanEvent::Root {
                path: root_path.clone(),
                meta: EntryMeta::new(EntryKind::Directory),
            },
            true,
        )
        .unwrap();
        let root_id = match root_event {
            LiveEvent::Entry {
                id, parent, root, ..
            } => {
                assert!(root);
                assert!(parent.is_none());
                id
            }
            _ => panic!("expected root entry event"),
        };

        let first_event = apply(
            &mut builder,
            ScanEvent::Entry {
                path: first_path.clone(),
                meta: EntryMeta::new(EntryKind::File).with_size(11),
            },
            true,
        )
        .unwrap();
        let second_event = apply(
            &mut builder,
            ScanEvent::Entry {
                path: second_path.clone(),
                meta: EntryMeta::new(EntryKind::File).with_size(23),
            },
            true,
        )
        .unwrap();
        let (first_id, second_id) = match (first_event, second_event) {
            (
                LiveEvent::Entry {
                    id: first_id,
                    parent: first_parent,
                    path: first_live_path,
                    entry: first_entry,
                    root: first_root,
                },
                LiveEvent::Entry {
                    id: second_id,
                    parent: second_parent,
                    path: second_live_path,
                    entry: second_entry,
                    root: second_root,
                },
            ) => {
                assert!(!first_root);
                assert!(!second_root);
                assert_eq!(first_parent, Some(root_id));
                assert_eq!(second_parent, Some(root_id));
                assert_eq!(first_live_path, first_path);
                assert_eq!(second_live_path, second_path);
                assert_eq!(first_entry.name_lossy(), second_entry.name_lossy());
                assert_ne!(first_id, second_id);
                (first_id, second_id)
            }
            _ => panic!("expected child entry events"),
        };

        let index = builder.finish();
        assert_eq!(index.len(), 3);
        assert_eq!(index.path_of(first_id).unwrap(), first_path);
        assert_eq!(index.path_of(second_id).unwrap(), second_path);
        assert_eq!(index.total_size(), 34);
    }
}
