use std::fs;
use std::path::Path;
use std::time::Duration;

use diskravel_core::{Entry, EntryId, EntryKind, Index, ScanIssueKind};
use diskravel_scanner::{
    scan, scan_path, scan_with_cancel, spawn_scan, spawn_scan_live, LiveEvent, ScanOptions,
};
use tokio_util::sync::CancellationToken;

fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, bytes).unwrap();
}

/// On Unix a leading dot is enough; Windows needs the hidden attribute.
fn mark_hidden(path: &Path) {
    #[cfg(windows)]
    {
        let status = std::process::Command::new("attrib")
            .arg("+h")
            .arg(path)
            .status()
            .unwrap();
        assert!(status.success(), "attrib +h failed for {}", path.display());
    }
    #[cfg(not(windows))]
    {
        let _ = path;
    }
}

fn find_entry<'a>(index: &'a Index, path: &Path) -> Option<(EntryId, &'a Entry)> {
    index.iter().find(|(id, _)| {
        index
            .path_of(*id)
            .as_deref()
            .is_some_and(|candidate| candidate == path)
    })
}

fn entry_at<'a>(index: &'a Index, path: &Path) -> &'a Entry {
    find_entry(index, path)
        .map(|(_, entry)| entry)
        .unwrap_or_else(|| panic!("entry not found: {}", path.display()))
}

fn root_entry(index: &Index) -> &Entry {
    let root = index.roots().first().copied().expect("scan root");
    index.entry(root).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn scans_nested_tree_and_aggregates() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    write_file(&root.join("a.bin"), &[0u8; 10]);
    write_file(&root.join("sub/b.bin"), &[0u8; 20]);
    write_file(&root.join("sub/deeper/c.bin"), &[0u8; 5]);
    fs::create_dir_all(root.join("empty")).unwrap();

    let result = scan_path(root, ScanOptions::default()).await;
    assert!(!result.cancelled);
    assert_eq!(result.index.roots().len(), 1);
    assert_eq!(result.index.total_size(), 35);
    assert_eq!(result.index.total_apparent_size(), 35);
    assert_eq!(result.index.total_files(), 3);
    assert_eq!(result.index.total_dirs(), 4); // root, sub, deeper, empty
    assert_eq!(result.index.max_depth(), 3);

    let root_entry = root_entry(&result.index);
    assert_eq!(root_entry.size, 35);
    assert_eq!(root_entry.file_count, 3);
    assert_eq!(root_entry.dir_count, 3);
    assert_eq!(root_entry.depth, 0);

    let sub = entry_at(&result.index, &root.join("sub"));
    assert_eq!(sub.size, 25);
    assert_eq!(sub.file_count, 2);
    assert_eq!(sub.dir_count, 1);
    assert_eq!(sub.depth, 1);

    let nested = entry_at(&result.index, &root.join("sub/deeper/c.bin"));
    assert_eq!(nested.size, 5);
    assert_eq!(nested.kind, EntryKind::File);
    assert_eq!(nested.depth, 3);

    // Children are ordered by size, largest first.
    let names: Vec<_> = result
        .index
        .children(result.index.roots()[0])
        .iter()
        .map(|&id| result.index.entry(id).unwrap().name_lossy())
        .collect();
    assert_eq!(names.first().map(String::as_str), Some("sub"));
    assert_eq!(names.last().map(String::as_str), Some("empty"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn scans_multiple_paths_and_deduplicates_nested_roots() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    write_file(&first.path().join("one"), &[0u8; 10]);
    write_file(&first.path().join("sub/two"), &[0u8; 5]);
    write_file(&second.path().join("three"), &[0u8; 20]);

    let result = scan(
        vec![first.path().to_path_buf(), second.path().to_path_buf()],
        ScanOptions::default(),
    )
    .await;
    assert_eq!(result.index.roots().len(), 2);
    assert_eq!(result.index.total_size(), 35);
    assert_eq!(result.index.total_files(), 3);

    // A nested root is removed: sub is already part of the first root.
    let result = scan(
        vec![
            first.path().to_path_buf(),
            first.path().join("sub"),
            second.path().to_path_buf(),
        ],
        ScanOptions::default(),
    )
    .await;
    assert_eq!(result.index.roots().len(), 2);
    assert_eq!(result.index.total_size(), 35);
    assert_eq!(result.index.total_files(), 3);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nested_root_beyond_max_depth_is_still_scanned() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    write_file(&root.join("top.bin"), &[0u8; 10]);
    write_file(&root.join("a/b/deep.bin"), &[0u8; 30]);

    let result = scan(
        vec![root.to_path_buf(), root.join("a/b")],
        ScanOptions {
            max_depth: Some(1),
            ..ScanOptions::default()
        },
    )
    .await;

    // The parent stops at `a`, so the explicit nested root must be scanned.
    assert_eq!(result.index.roots().len(), 2);
    assert_eq!(result.index.total_size(), 40);
    assert_eq!(result.index.total_files(), 2);
    let nested_root = result
        .index
        .roots()
        .iter()
        .filter_map(|&id| result.index.path_of(id))
        .any(|path| path == root.join("a/b"));
    assert!(nested_root);
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nested_root_behind_symlink_is_scanned_when_not_following() {
    use std::os::unix::fs::symlink;

    let scan_root = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    write_file(&scan_root.path().join("top.bin"), &[0u8; 10]);
    write_file(&target.path().join("sub/data.bin"), &[0u8; 30]);
    symlink(target.path(), scan_root.path().join("link")).unwrap();

    let result = scan(
        vec![
            scan_root.path().to_path_buf(),
            scan_root.path().join("link/sub"),
        ],
        ScanOptions::default(),
    )
    .await;

    // The parent sees `link` as a symlink leaf; the explicit root reaches the
    // directory behind it.
    assert_eq!(result.index.roots().len(), 2);
    assert_eq!(result.index.total_size(), 40);
    assert_eq!(result.index.total_files(), 2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn scans_a_single_file_root() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("solo.bin");
    write_file(&file, &[0u8; 42]);

    let result = scan_path(file, ScanOptions::default()).await;
    assert_eq!(result.index.roots().len(), 1);
    assert_eq!(result.index.total_size(), 42);
    assert_eq!(result.index.total_files(), 1);
    assert_eq!(result.index.max_depth(), 0);
    let root = root_entry(&result.index);
    assert_eq!(root.kind, EntryKind::File);
    assert_eq!(root.size, 42);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn hard_links_are_counted_once() {
    let temp = tempfile::tempdir().unwrap();
    let first = temp.path().join("first.bin");
    let second = temp.path().join("second.bin");
    write_file(&first, &[7u8; 1000]);
    fs::hard_link(&first, &second).unwrap();

    let result = scan_path(temp.path(), ScanOptions::default()).await;
    assert_eq!(result.index.total_size(), 1000);
    assert_eq!(result.index.total_apparent_size(), 2000);
    assert_eq!(result.index.total_files(), 2);

    let duplicates = result
        .index
        .iter()
        .filter(|(_, entry)| entry.hard_link_duplicate)
        .count();
    assert_eq!(duplicates, 1);
    let duplicate = result
        .index
        .iter()
        .find(|(_, entry)| entry.hard_link_duplicate)
        .map(|(_, entry)| entry)
        .unwrap();
    assert_eq!(duplicate.size, 0);
    assert_eq!(duplicate.apparent_size, 1000);
    assert_eq!(duplicate.link_count, 2);
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn symlinks_are_not_followed_by_default() {
    use std::os::unix::fs::symlink;

    let temp = tempfile::tempdir().unwrap();
    let target_dir = temp.path().join("target");
    write_file(&target_dir.join("inside.bin"), &[1u8; 100]);
    let visible = temp.path().join("visible.bin");
    write_file(&visible, &[2u8; 10]);
    symlink(&target_dir, temp.path().join("linkdir")).unwrap();
    symlink(&visible, temp.path().join("linkfile")).unwrap();

    let result = scan_path(temp.path(), ScanOptions::default()).await;
    assert_eq!(result.index.total_size(), 110);
    assert_eq!(result.index.total_files(), 2);
    let linkdir = entry_at(&result.index, &temp.path().join("linkdir"));
    assert_eq!(linkdir.kind, EntryKind::Symlink);
    assert_eq!(linkdir.size, 0);
    assert!(linkdir.is_symlink);
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn following_symlinks_stops_cycles() {
    use std::os::unix::fs::symlink;

    let temp = tempfile::tempdir().unwrap();
    let target = temp.path().join("target");
    write_file(&target.join("inside.bin"), &[1u8; 100]);
    symlink(&target, target.join("again")).unwrap();

    let result = scan_path(
        temp.path(),
        ScanOptions {
            follow_symlinks: true,
            ..ScanOptions::default()
        },
    )
    .await;
    assert_eq!(result.index.total_size(), 100);
    assert_eq!(result.index.total_files(), 1);
    assert!(result.index.skipped_count() >= 1);
    assert!(result.index.iter().any(|(_, entry)| entry
        .issue
        .as_ref()
        .is_some_and(|issue| issue.kind == ScanIssueKind::LoopDetected)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn hidden_entries_can_be_excluded() {
    let temp = tempfile::tempdir().unwrap();
    write_file(&temp.path().join("visible.bin"), &[0u8; 10]);
    write_file(&temp.path().join(".secret.bin"), &[0u8; 50]);
    write_file(&temp.path().join(".cache/data.bin"), &[0u8; 100]);
    mark_hidden(&temp.path().join(".secret.bin"));
    mark_hidden(&temp.path().join(".cache"));
    mark_hidden(&temp.path().join(".cache/data.bin"));

    let all = scan_path(temp.path(), ScanOptions::default()).await;
    assert_eq!(all.index.total_size(), 160);
    assert_eq!(all.index.total_files(), 3);

    let filtered = scan_path(
        temp.path(),
        ScanOptions {
            include_hidden: false,
            ..ScanOptions::default()
        },
    )
    .await;
    assert_eq!(filtered.index.total_size(), 10);
    assert_eq!(filtered.index.total_files(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn max_depth_skips_deeper_entries() {
    let temp = tempfile::tempdir().unwrap();
    write_file(&temp.path().join("top.bin"), &[0u8; 10]);
    write_file(&temp.path().join("a/b.bin"), &[0u8; 20]);

    let result = scan_path(
        temp.path(),
        ScanOptions {
            max_depth: Some(1),
            ..ScanOptions::default()
        },
    )
    .await;
    assert_eq!(result.index.total_size(), 10);
    assert_eq!(result.index.total_files(), 1);
    assert_eq!(result.index.total_dirs(), 2);

    let a = entry_at(&result.index, &temp.path().join("a"));
    assert!(a.skipped);
    assert!(a
        .issue
        .as_ref()
        .is_some_and(|issue| issue.kind == ScanIssueKind::MaxDepth));

    let root_only = scan_path(
        temp.path(),
        ScanOptions {
            max_depth: Some(0),
            ..ScanOptions::default()
        },
    )
    .await;
    assert_eq!(root_only.index.total_files(), 0);
    assert_eq!(root_only.index.total_dirs(), 1);
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn permission_errors_do_not_abort_the_scan() {
    use std::os::unix::fs::PermissionsExt;

    let temp = tempfile::tempdir().unwrap();
    write_file(&temp.path().join("ok.bin"), &[0u8; 10]);
    let denied = temp.path().join("denied");
    write_file(&denied.join("secret.bin"), &[0u8; 100]);
    fs::set_permissions(&denied, fs::Permissions::from_mode(0o000)).unwrap();

    // Root can read anything; the test is meaningless when run as root.
    if fs::read_dir(&denied).is_ok() {
        fs::set_permissions(&denied, fs::Permissions::from_mode(0o755)).unwrap();
        return;
    }

    let result = scan_path(temp.path(), ScanOptions::default()).await;
    fs::set_permissions(&denied, fs::Permissions::from_mode(0o755)).unwrap();

    assert!(!result.cancelled);
    assert_eq!(result.index.total_size(), 10);
    assert_eq!(result.index.total_files(), 1);
    assert!(result.index.issue_count() >= 1);
    assert!(result.index.skipped_count() >= 1);

    let denied_entry = entry_at(&result.index, &denied);
    assert!(denied_entry.skipped);
    assert!(denied_entry
        .issue
        .as_ref()
        .is_some_and(|issue| issue.kind == ScanIssueKind::PermissionDenied));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn invalid_root_becomes_an_issue() {
    let missing = std::env::temp_dir().join("diskravel-missing-root-123456789");
    let _ = fs::remove_dir_all(&missing);

    let result = scan_path(&missing, ScanOptions::default()).await;
    assert!(!result.cancelled);
    assert_eq!(result.index.roots().len(), 1);
    assert_eq!(result.index.total_files(), 0);
    assert!(result.index.issue_count() >= 1);
    let root = root_entry(&result.index);
    assert!(root.skipped);
    assert!(root
        .issue
        .as_ref()
        .is_some_and(|issue| issue.kind == ScanIssueKind::NotFound));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn live_updates_preserve_order_and_hard_link_sizes() {
    let temp = tempfile::tempdir().unwrap();
    write_file(&temp.path().join("dir/first"), &[0u8; 10]);
    std::fs::hard_link(
        temp.path().join("dir/first"),
        temp.path().join("dir/second"),
    )
    .unwrap();
    let (session, mut updates) = spawn_scan_live(
        [temp.path().to_path_buf()],
        ScanOptions::default(),
        CancellationToken::new(),
    );
    let mut entries = Vec::new();
    while let Some(batch) = updates.recv().await {
        entries.extend(batch.into_iter().filter_map(|event| match event {
            LiveEvent::Entry {
                id,
                parent,
                path,
                entry,
                root,
            } => Some((id, parent, path, entry, root)),
            LiveEvent::Issue { .. } => None,
        }));
    }
    let result = session.wait().await;
    assert_eq!(entries.len(), 4);
    assert!(entries[0].4);
    assert_eq!(entries[0].0, result.index.roots()[0]);
    assert_eq!(entries[0].1, None);
    for (index, (id, parent, path, entry, root)) in entries.iter().enumerate() {
        assert_eq!(result.index.entry(*id).unwrap().name, entry.name);
        assert_eq!(result.index.path_of(*id).as_deref(), Some(path.as_path()));
        assert_eq!(
            *parent,
            result.index.entry(*id).unwrap().parent,
            "parent id must match the index"
        );
        if !root {
            assert!(entries[..index]
                .iter()
                .any(|(parent_id, _, _, _, _)| Some(*parent_id) == *parent));
        }
    }
    assert_eq!(
        entries
            .iter()
            .map(|(_, _, _, entry, _)| entry.size)
            .sum::<u64>(),
        result.index.total_size()
    );
    assert_eq!(result.index.total_size(), 10);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancellation_flushes_entries_already_added_to_the_index() {
    let temp = tempfile::tempdir().unwrap();
    for index in 0..2000 {
        write_file(&temp.path().join(format!("file-{index}")), &[1]);
    }
    let cancel = CancellationToken::new();
    let (session, mut updates) = spawn_scan_live(
        [temp.path().to_path_buf()],
        ScanOptions::default(),
        cancel.clone(),
    );
    let first = tokio::time::timeout(Duration::from_secs(3), updates.recv())
        .await
        .unwrap()
        .unwrap();
    cancel.cancel();
    let mut entry_count = first
        .iter()
        .filter(|event| matches!(event, LiveEvent::Entry { .. }))
        .count();
    while let Some(batch) = updates.recv().await {
        entry_count += batch
            .iter()
            .filter(|event| matches!(event, LiveEvent::Entry { .. }))
            .count();
    }
    let result = session.wait().await;
    assert!(result.cancelled);
    assert_eq!(entry_count, result.index.len());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn priority_scans_queued_branch_first() {
    let temp = tempfile::tempdir().unwrap();
    for index in 0..30 {
        write_file(&temp.path().join(format!("dir-{index}/file")), &[1]);
    }
    let priority = temp.path().join("dir-29");
    let (session, mut updates) = spawn_scan_live(
        [temp.path().to_path_buf()],
        ScanOptions {
            workers: 1,
            ..ScanOptions::default()
        },
        CancellationToken::new(),
    );
    session.priority_handle().set(Some(priority.clone()));
    let mut files = Vec::new();
    while let Some(batch) = updates.recv().await {
        for event in batch {
            if let LiveEvent::Entry { path, entry, .. } = event {
                if entry.kind.is_file() {
                    files.push(path);
                }
            }
        }
    }
    session.wait().await;
    assert_eq!(files.len(), 30);
    assert!(files[0].starts_with(priority));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancellation_unblocks_a_full_live_queue() {
    let temp = tempfile::tempdir().unwrap();
    for index in 0..6000 {
        write_file(&temp.path().join(format!("file-{index}")), &[0u8; 1]);
    }
    let cancel = CancellationToken::new();
    let (session, _updates) = spawn_scan_live(
        [temp.path().to_path_buf()],
        ScanOptions::default(),
        cancel.clone(),
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    cancel.cancel();
    let result = tokio::time::timeout(Duration::from_secs(3), session.wait())
        .await
        .expect("cancellation blocked on live queue");
    assert!(result.cancelled);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancellation_before_start_returns_partial_result() {
    let temp = tempfile::tempdir().unwrap();
    for index in 0..100 {
        write_file(&temp.path().join(format!("file-{index}")), &[0u8; 1]);
    }

    let cancel = CancellationToken::new();
    cancel.cancel();
    let started = std::time::Instant::now();
    let result =
        scan_with_cancel([temp.path().to_path_buf()], ScanOptions::default(), cancel).await;
    assert!(result.cancelled);
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(result.progress.finished);
    assert!(result.progress.cancelled);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancellation_during_scan_stops_quickly_and_keeps_data() {
    let temp = tempfile::tempdir().unwrap();
    // Enough entries that the first progress tick arrives before completion.
    for dir in 0..40 {
        for file in 0..50 {
            write_file(
                &temp.path().join(format!("dir-{dir}/file-{file}")),
                &[0u8; 8],
            );
        }
    }

    let session = spawn_scan(
        [temp.path().to_path_buf()],
        ScanOptions {
            progress_interval: Duration::from_millis(10),
            ..ScanOptions::default()
        },
    );
    let mut progress = session.progress();

    let saw_progress = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let snapshot = progress.snapshot();
            if snapshot.files_scanned > 0 || snapshot.finished {
                break;
            }
            if progress.changed().await.is_err() {
                break;
            }
        }
    })
    .await
    .is_ok();
    assert!(saw_progress);

    let cancel_started = std::time::Instant::now();
    session.cancel();
    let result = session.wait().await;
    let cancel_latency = cancel_started.elapsed();

    // The scan may finish in a very fast CI run; the cancellation check is
    // still exercised by the pre-start test above. When it does cancel, it
    // must do so promptly and keep everything collected so far.
    if result.cancelled {
        assert!(
            cancel_latency < Duration::from_secs(2),
            "cancel took {cancel_latency:?}"
        );
        assert!(result.progress.files_scanned <= 2000);
        assert!(!result.index.is_empty());
    }
    assert!(result.progress.finished);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn final_progress_contains_totals_speed_and_eta() {
    let temp = tempfile::tempdir().unwrap();
    write_file(&temp.path().join("one"), &[0u8; 100]);
    write_file(&temp.path().join("two"), &[0u8; 300]);

    let session = spawn_scan(
        [temp.path().to_path_buf()],
        ScanOptions {
            total_bytes: Some(400),
            progress_interval: Duration::from_millis(10),
            ..ScanOptions::default()
        },
    );
    let result = session.wait().await;

    assert!(result.progress.finished);
    assert_eq!(result.progress.files_scanned, 2);
    assert_eq!(result.progress.bytes_scanned, 400);
    assert_eq!(result.progress.total_bytes, Some(400));
    assert_eq!(result.progress.fraction, Some(1.0));
    assert_eq!(result.progress.eta, Some(Duration::ZERO));
    assert!(result.progress.files_per_second >= 0.0);
    assert!(!result.progress.cancelled);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn failed_metadata_events_are_not_fatal() {
    // A non-existent descendant exercises the root error path without relying
    // on permissions.
    let temp = tempfile::tempdir().unwrap();
    let missing = temp.path().join("does-not-exist");
    let result = scan([missing], ScanOptions::default()).await;
    assert_eq!(result.index.total_files(), 0);
    assert!(result.progress.errors >= 1);
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn native_lossy_path_collisions_keep_distinct_entries_and_ids() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let temp = tempfile::tempdir().unwrap();
    // These two native names differ only in their invalid UTF-8 byte and
    // therefore have the same `to_string_lossy()` representation.
    let first_name = OsString::from_vec(b"collision-\xff.bin".to_vec());
    let second_name = OsString::from_vec(b"collision-\xfe.bin".to_vec());
    assert_eq!(
        first_name.to_string_lossy(),
        second_name.to_string_lossy(),
        "fixture must collide after lossy conversion"
    );
    let first_path = temp.path().join(&first_name);
    let second_path = temp.path().join(&second_name);
    if let Err(error) = fs::write(&first_path, [1u8; 11]) {
        // Some filesystems (notably macOS APFS/HFS+) reject raw non-UTF-8
        // bytes with EILSEQ. The event-layer unit test above still covers the
        // native PathBuf collision on those hosts.
        eprintln!("filesystem rejects non-UTF-8 names ({error}); skipping disk scan fixture");
        return;
    }
    fs::write(&second_path, [2u8; 23]).unwrap();

    let (session, mut updates) = spawn_scan_live(
        [temp.path().to_path_buf()],
        ScanOptions::default(),
        CancellationToken::new(),
    );
    let mut live_ids = Vec::new();
    let mut live_paths = Vec::new();
    while let Some(batch) = updates.recv().await {
        for event in batch {
            if let LiveEvent::Entry {
                id, path, entry, ..
            } = event
            {
                if matches!(
                    entry.name.to_string_lossy().as_ref(),
                    "collision-\u{fffd}.bin"
                ) {
                    live_ids.push(id);
                    live_paths.push(path);
                }
            }
        }
    }
    let result = session.wait().await;
    assert_eq!(result.index.total_files(), 2);
    assert_eq!(result.index.total_size(), 34);

    // Both sibling files are distinct entries with distinct native paths, even
    // though their display names collide.
    let mut entries: Vec<_> = result
        .index
        .iter()
        .filter(|(_, entry)| entry.kind.is_file())
        .map(|(id, entry)| (id, entry, result.index.path_of(id).unwrap()))
        .collect();
    entries.sort_by_key(|(_, entry, _)| entry.size);
    assert_eq!(entries.len(), 2);
    assert_ne!(entries[0].0, entries[1].0);
    assert_eq!(entries[0].2, first_path);
    assert_eq!(entries[1].2, second_path);
    assert_eq!(entries[0].1.size, 11);
    assert_eq!(entries[1].1.size, 23);

    // Live events also keep both native paths and the numeric ids that the
    // frontend can resolve back to the exact index entries.
    assert_eq!(live_ids.len(), 2);
    assert_ne!(live_ids[0], live_ids[1]);
    live_paths.sort();
    let mut expected = vec![first_path, second_path];
    expected.sort();
    assert_eq!(live_paths, expected);
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn issue_live_events_resolve_the_directory_entry_id() {
    use std::os::unix::fs::PermissionsExt;

    let temp = tempfile::tempdir().unwrap();
    write_file(&temp.path().join("ok.bin"), &[0u8; 10]);
    let denied = temp.path().join("denied");
    write_file(&denied.join("secret.bin"), &[0u8; 100]);
    fs::set_permissions(&denied, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read_dir(&denied).is_ok() {
        fs::set_permissions(&denied, fs::Permissions::from_mode(0o755)).unwrap();
        return;
    }

    let (session, mut updates) = spawn_scan_live(
        [temp.path().to_path_buf()],
        ScanOptions::default(),
        CancellationToken::new(),
    );
    let mut issue_events = Vec::new();
    while let Some(batch) = updates.recv().await {
        for event in batch {
            if let LiveEvent::Issue {
                id,
                path,
                issue,
                skipped,
            } = event
            {
                issue_events.push((id, path, issue, skipped));
            }
        }
    }
    let result = session.wait().await;
    fs::set_permissions(&denied, fs::Permissions::from_mode(0o755)).unwrap();

    let denied_id = find_entry(&result.index, &denied)
        .map(|(id, _)| id)
        .unwrap();
    let denied_entry = result.index.entry(denied_id).unwrap();
    let matched = issue_events
        .iter()
        .find(|(_, path, _, _)| path == &denied)
        .expect("issue event for denied directory");
    assert_eq!(matched.0, Some(denied_id));
    assert_eq!(matched.2, denied_entry.issue);
    assert_eq!(matched.3, denied_entry.skipped);
    assert!(denied_entry.skipped);
}
