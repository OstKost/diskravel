//! Snapshot files and snapshot comparison.
//!
//! A snapshot stores the scanned tree as JSON. Paths below a scan root are
//! relative (`project/src/main.rs`), so a snapshot can be diffed after the
//! volume is mounted at a different location as long as the root path matches.
//! The format is versioned through the crate version and the `tool` field.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use diskravel_core::{EntryId, EntryKind, Index};
use serde::{Deserialize, Serialize};

/// Kind of a node stored in a snapshot.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotKind {
    File,
    Directory,
    Symlink,
    #[default]
    Other,
}

impl From<EntryKind> for SnapshotKind {
    fn from(kind: EntryKind) -> Self {
        match kind {
            EntryKind::File => Self::File,
            EntryKind::Directory => Self::Directory,
            EntryKind::Symlink => Self::Symlink,
            EntryKind::Other => Self::Other,
        }
    }
}

impl SnapshotKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Directory => "directory",
            Self::Symlink => "symlink",
            Self::Other => "other",
        }
    }

    pub const fn is_directory(self) -> bool {
        matches!(self, Self::Directory)
    }
}

/// Options used when taking a snapshot.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct SnapshotOptions {
    /// Store files and symlinks in addition to directories. Disabling this
    /// produces a much smaller "directory sizes only" snapshot.
    pub include_files: bool,
}

impl Default for SnapshotOptions {
    fn default() -> Self {
        Self {
            include_files: true,
        }
    }
}

/// One entry below (or at) a scan root. `relative` is `/`-separated and empty
/// for the root itself.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SnapshotNode {
    pub relative: String,
    pub kind: SnapshotKind,
    pub size: u64,
    pub files: u64,
    pub dirs: u64,
    pub modified_unix: Option<i64>,
}

/// One scan root and its nodes.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SnapshotRoot {
    /// Absolute path that was scanned.
    pub path: String,
    pub nodes: Vec<SnapshotNode>,
}

/// Aggregate counters stored with a snapshot.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct SnapshotTotals {
    pub size: u64,
    pub apparent_size: u64,
    pub files: u64,
    pub dirs: u64,
    pub max_depth: u32,
    pub nodes: usize,
}

/// A serialisable disk snapshot.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub tool: String,
    pub version: String,
    pub created_at_unix: i64,
    pub source_paths: Vec<String>,
    #[serde(default)]
    pub options: SnapshotOptions,
    pub totals: SnapshotTotals,
    pub roots: Vec<SnapshotRoot>,
}

impl Snapshot {
    /// Captures an index without touching the filesystem.
    pub fn from_index<P: AsRef<Path>>(
        index: &Index,
        source_paths: impl IntoIterator<Item = P>,
        options: SnapshotOptions,
    ) -> Self {
        let mut roots = Vec::with_capacity(index.roots().len());
        let mut nodes = 0;

        for &root_id in index.roots() {
            let root_path = index
                .path_of(root_id)
                .map(|path| path.to_string_lossy().into_owned())
                .unwrap_or_default();
            let mut root_nodes = Vec::new();
            let mut stack: Vec<(EntryId, String)> = vec![(root_id, String::new())];

            while let Some((id, relative)) = stack.pop() {
                let Some(entry) = index.entry(id) else {
                    continue;
                };
                let kind = SnapshotKind::from(entry.kind);
                if kind.is_directory() || options.include_files {
                    root_nodes.push(SnapshotNode {
                        relative: relative.clone(),
                        kind,
                        size: entry.size,
                        files: entry.file_count,
                        dirs: entry.dir_count,
                        modified_unix: entry.modified.and_then(unix_seconds),
                    });
                    nodes += 1;
                }
                if kind.is_directory() {
                    for &child in index.children(id).iter().rev() {
                        let Some(child_entry) = index.entry(child) else {
                            continue;
                        };
                        let name = child_entry.name_lossy();
                        let child_relative = if relative.is_empty() {
                            name
                        } else {
                            format!("{relative}/{name}")
                        };
                        stack.push((child, child_relative));
                    }
                }
            }

            roots.push(SnapshotRoot {
                path: root_path,
                nodes: root_nodes,
            });
        }

        Self {
            tool: "diskravel".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            created_at_unix: unix_seconds(SystemTime::now()).unwrap_or_default(),
            source_paths: source_paths
                .into_iter()
                .map(|path| path.as_ref().to_string_lossy().into_owned())
                .collect(),
            options,
            totals: SnapshotTotals {
                size: index.total_size(),
                apparent_size: index.total_apparent_size(),
                files: index.total_files(),
                dirs: index.total_dirs(),
                max_depth: index.max_depth(),
                nodes,
            },
            roots,
        }
    }

    /// Compares this snapshot (before) with `after`.
    pub fn diff(&self, after: &Snapshot) -> SnapshotDiff {
        SnapshotDiff::between(self, after)
    }

    pub fn to_json(&self) -> Result<String, SnapshotError> {
        serde_json::to_string_pretty(self).map_err(SnapshotError::Json)
    }

    pub fn from_json(json: &str) -> Result<Self, SnapshotError> {
        serde_json::from_str(json).map_err(SnapshotError::Json)
    }

    /// Writes the snapshot as pretty JSON.
    pub fn write(&self, path: impl AsRef<Path>) -> Result<usize, SnapshotError> {
        let json = serde_json::to_vec_pretty(self).map_err(SnapshotError::Json)?;
        std::fs::write(path, &json).map_err(SnapshotError::Io)?;
        Ok(json.len())
    }

    /// Reads a snapshot written by [`Snapshot::write`].
    pub fn read(path: impl AsRef<Path>) -> Result<Self, SnapshotError> {
        let bytes = std::fs::read(path).map_err(SnapshotError::Io)?;
        serde_json::from_slice(&bytes).map_err(SnapshotError::Json)
    }

    /// Full display path for a root-relative node.
    pub fn display_path(root: &str, relative: &str) -> String {
        if relative.is_empty() {
            root.to_string()
        } else if root.ends_with(['/', '\\']) {
            format!("{root}{relative}")
        } else {
            format!("{root}/{relative}")
        }
    }
}

/// What happened to an entry between two snapshots.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Added,
    Removed,
    Grew,
    Shrunk,
    Replaced,
}

impl ChangeKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Removed => "removed",
            Self::Grew => "grew",
            Self::Shrunk => "shrunk",
            Self::Replaced => "replaced",
        }
    }
}

/// One changed entry in a [`SnapshotDiff`].
#[derive(Clone, Debug, Serialize)]
pub struct DiffEntry {
    pub path: String,
    pub relative: String,
    pub change: ChangeKind,
    pub before_kind: Option<SnapshotKind>,
    pub after_kind: Option<SnapshotKind>,
    pub before_size: u64,
    pub after_size: u64,
    pub delta_size: i64,
    pub before_files: u64,
    pub after_files: u64,
    pub delta_files: i64,
    pub modified_unix: Option<i64>,
}

/// Difference between two snapshots.
#[derive(Clone, Debug, Serialize)]
pub struct SnapshotDiff {
    pub before_created_at_unix: i64,
    pub after_created_at_unix: i64,
    pub before: SnapshotTotals,
    pub after: SnapshotTotals,
    pub delta_size: i64,
    pub delta_files: i64,
    pub added: usize,
    pub removed: usize,
    pub grew: usize,
    pub shrunk: usize,
    pub replaced: usize,
    pub added_size: u64,
    pub removed_size: u64,
    pub growth: u64,
    pub shrink: u64,
    pub entries: Vec<DiffEntry>,
}

impl SnapshotDiff {
    /// Builds a diff with duplicate ancestors removed: an added directory
    /// appears once with its full size instead of once per descendant file.
    /// Grown and shrunk directories are hidden because their files explain the
    /// change.
    pub fn between(before: &Snapshot, after: &Snapshot) -> Self {
        let before_nodes = nodes(before);
        let after_nodes = nodes(after);
        let mut keys: BTreeSet<&str> = BTreeSet::new();
        keys.extend(before_nodes.keys().map(String::as_str));
        keys.extend(after_nodes.keys().map(String::as_str));

        let added_keys: BTreeSet<&str> = keys
            .iter()
            .copied()
            .filter(|key| !before_nodes.contains_key(*key) && after_nodes.contains_key(*key))
            .collect();
        let removed_keys: BTreeSet<&str> = keys
            .iter()
            .copied()
            .filter(|key| before_nodes.contains_key(*key) && !after_nodes.contains_key(*key))
            .collect();

        let mut entries = Vec::new();
        let mut added = 0;
        let mut removed = 0;
        let mut grew = 0;
        let mut shrunk = 0;
        let mut replaced = 0;
        let mut added_size = 0;
        let mut removed_size = 0;
        let mut growth = 0;
        let mut shrink = 0;

        for key in keys {
            let before_node = before_nodes.get(key);
            let after_node = after_nodes.get(key);
            let change = match (before_node, after_node) {
                (None, Some(_)) => ChangeKind::Added,
                (Some(_), None) => ChangeKind::Removed,
                (Some(old), Some(new)) if old.kind != new.kind => ChangeKind::Replaced,
                (Some(old), Some(new)) if new.size > old.size => ChangeKind::Grew,
                (Some(old), Some(new)) if new.size < old.size => ChangeKind::Shrunk,
                _ => continue,
            };

            let keep = match change {
                ChangeKind::Added => !has_ancestor(&added_keys, key),
                ChangeKind::Removed => !has_ancestor(&removed_keys, key),
                ChangeKind::Grew | ChangeKind::Shrunk => !after_node
                    .or(before_node)
                    .is_some_and(|node| node.kind.is_directory()),
                ChangeKind::Replaced => true,
            };
            if !keep {
                continue;
            }

            let old = before_node.cloned().unwrap_or_default();
            let new = after_node.cloned().unwrap_or_default();
            let delta = signed_delta(old.size, new.size);
            let delta_files = signed_delta(old.files, new.files);
            match change {
                ChangeKind::Added => {
                    added += 1;
                    added_size += new.size;
                }
                ChangeKind::Removed => {
                    removed += 1;
                    removed_size += old.size;
                }
                ChangeKind::Grew => {
                    grew += 1;
                    growth += delta.unsigned_abs();
                }
                ChangeKind::Shrunk => {
                    shrunk += 1;
                    shrink += delta.unsigned_abs();
                }
                ChangeKind::Replaced => {
                    replaced += 1;
                    if delta >= 0 {
                        growth += delta.unsigned_abs();
                    } else {
                        shrink += delta.unsigned_abs();
                    }
                }
            }
            entries.push(DiffEntry {
                path: Snapshot::display_path(
                    if after_node.is_some() {
                        &new.root
                    } else {
                        &old.root
                    },
                    if after_node.is_some() {
                        &new.relative
                    } else {
                        &old.relative
                    },
                ),
                relative: if after_node.is_some() {
                    new.relative.clone()
                } else {
                    old.relative.clone()
                },
                change,
                before_kind: before_node.map(|node| node.kind),
                after_kind: after_node.map(|node| node.kind),
                before_size: old.size,
                after_size: new.size,
                delta_size: delta,
                before_files: old.files,
                after_files: new.files,
                delta_files,
                modified_unix: new.modified_unix.or(old.modified_unix),
            });
        }

        entries.sort_by(|a, b| {
            b.delta_size
                .unsigned_abs()
                .cmp(&a.delta_size.unsigned_abs())
                .then_with(|| a.path.cmp(&b.path))
        });

        Self {
            before_created_at_unix: before.created_at_unix,
            after_created_at_unix: after.created_at_unix,
            before: before.totals,
            after: after.totals,
            delta_size: signed_delta(before.totals.size, after.totals.size),
            delta_files: signed_delta(before.totals.files, after.totals.files),
            added,
            removed,
            grew,
            shrunk,
            replaced,
            added_size,
            removed_size,
            growth,
            shrink,
            entries,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[derive(Clone, Debug, Default)]
struct NodeView {
    root: String,
    relative: String,
    kind: SnapshotKind,
    size: u64,
    files: u64,
    modified_unix: Option<i64>,
}

fn nodes(snapshot: &Snapshot) -> BTreeMap<String, NodeView> {
    let mut map = BTreeMap::new();
    for root in &snapshot.roots {
        for node in &root.nodes {
            map.insert(
                key(&root.path, &node.relative),
                NodeView {
                    root: root.path.clone(),
                    relative: node.relative.clone(),
                    kind: node.kind,
                    size: node.size,
                    files: node.files,
                    modified_unix: node.modified_unix,
                },
            );
        }
    }
    map
}

fn key(root: &str, relative: &str) -> String {
    format!("{root}\u{0}{relative}")
}

fn has_ancestor(keys: &BTreeSet<&str>, key: &str) -> bool {
    let Some((root, relative)) = key.split_once('\u{0}') else {
        return false;
    };
    let mut current = relative;
    while let Some((parent, _)) = current.rsplit_once('/') {
        if keys.contains(self::key(root, parent).as_str()) {
            return true;
        }
        current = parent;
    }
    false
}

fn signed_delta(before: u64, after: u64) -> i64 {
    let delta = i128::from(after) - i128::from(before);
    delta.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
}

fn unix_seconds(time: SystemTime) -> Option<i64> {
    let duration = time.duration_since(UNIX_EPOCH).ok()?;
    Some(duration.as_secs() as i64)
}

/// Errors from reading or writing snapshot files.
#[derive(Debug)]
pub enum SnapshotError {
    Io(io::Error),
    Json(serde_json::Error),
}

impl fmt::Display for SnapshotError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "snapshot I/O error: {error}"),
            Self::Json(error) => write!(formatter, "snapshot JSON error: {error}"),
        }
    }
}

impl std::error::Error for SnapshotError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Json(error) => Some(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use diskravel_core::{EntryKind, EntryMeta, IndexBuilder};

    use super::*;

    fn index(size: u64, with_old: bool, with_new: bool) -> Index {
        let root = PathBuf::from("/root");
        let mut builder = IndexBuilder::new();
        builder.add_root(root.clone(), EntryMeta::new(EntryKind::Directory));
        builder
            .add_entry(
                &root,
                Path::new("/root/a.txt"),
                EntryMeta::new(EntryKind::File).with_size(size),
            )
            .unwrap();
        if with_old {
            builder
                .add_entry(
                    &root,
                    Path::new("/root/old"),
                    EntryMeta::new(EntryKind::Directory),
                )
                .unwrap();
            builder
                .add_entry(
                    Path::new("/root/old"),
                    Path::new("/root/old/old.bin"),
                    EntryMeta::new(EntryKind::File).with_size(50),
                )
                .unwrap();
        }
        if with_new {
            builder
                .add_entry(
                    &root,
                    Path::new("/root/new"),
                    EntryMeta::new(EntryKind::Directory),
                )
                .unwrap();
            builder
                .add_entry(
                    Path::new("/root/new"),
                    Path::new("/root/new/new.bin"),
                    EntryMeta::new(EntryKind::File).with_size(300),
                )
                .unwrap();
        }
        builder.finish()
    }

    fn snapshot(index: &Index) -> Snapshot {
        Snapshot::from_index(index, ["/root"], SnapshotOptions::default())
    }

    #[test]
    fn snapshot_round_trips_through_json() {
        let snapshot = snapshot(&index(100, false, false));
        let json = snapshot.to_json().unwrap();
        let parsed = Snapshot::from_json(&json).unwrap();
        assert_eq!(parsed.totals.size, snapshot.totals.size);
        assert_eq!(parsed.roots.len(), 1);
        assert_eq!(parsed.roots[0].nodes.len(), 2);
        assert_eq!(parsed.roots[0].nodes[0].relative, "");
        assert_eq!(parsed.roots[0].nodes[1].relative, "a.txt");
    }

    #[test]
    fn snapshot_can_skip_files() {
        let snapshot = Snapshot::from_index(
            &index(100, false, false),
            ["/root"],
            SnapshotOptions {
                include_files: false,
            },
        );
        assert_eq!(snapshot.roots[0].nodes.len(), 1);
        assert_eq!(snapshot.totals.nodes, 1);
    }

    #[test]
    fn diff_reports_growth_added_and_removed_without_duplicate_ancestors() {
        let before = snapshot(&index(100, true, false));
        let after = snapshot(&index(250, false, true));
        let diff = before.diff(&after);

        assert_eq!(diff.added, 1);
        assert_eq!(diff.removed, 1);
        assert_eq!(diff.grew, 1);
        assert_eq!(diff.shrunk, 0);
        assert_eq!(diff.added_size, 300);
        assert_eq!(diff.removed_size, 50);
        assert_eq!(diff.growth, 150);
        assert_eq!(diff.delta_size, 400);
        let paths: Vec<_> = diff
            .entries
            .iter()
            .map(|entry| entry.path.as_str())
            .collect();
        assert!(paths.contains(&"/root/a.txt"));
        assert!(paths.contains(&"/root/new"));
        assert!(paths.contains(&"/root/old"));
        assert!(!paths.contains(&"/root/new/new.bin"));
        assert!(!paths.contains(&"/root/old/old.bin"));
        assert_eq!(
            diff.entries[0].change,
            ChangeKind::Added,
            "largest change is the new directory"
        );
    }

    #[test]
    fn diff_of_identical_snapshots_is_empty() {
        let snapshot = snapshot(&index(100, true, true));
        assert!(snapshot.diff(&snapshot).is_empty());
    }

    #[test]
    fn display_path_handles_windows_separators() {
        assert_eq!(
            Snapshot::display_path("C:\\Users\\me", "src/main.rs"),
            "C:\\Users\\me/src/main.rs"
        );
        assert_eq!(Snapshot::display_path("/root/", "src"), "/root/src");
        assert_eq!(Snapshot::display_path("/root", ""), "/root");
    }

    #[test]
    fn write_and_read_a_snapshot() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("snapshot.json");
        let snapshot = snapshot(&index(100, false, false));
        let written = snapshot.write(&path).unwrap();
        assert!(written > 0);
        let parsed = Snapshot::read(&path).unwrap();
        assert_eq!(parsed.totals.files, snapshot.totals.files);
    }
}
