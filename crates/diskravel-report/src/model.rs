use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use diskravel_core::{EntryId, EntryKind, Index, ScanIssueKind};
use serde::Serialize;

/// Kind of a report entry, serialized as a stable lowercase string.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    File,
    Directory,
    Symlink,
    Other,
}

impl From<EntryKind> for Kind {
    fn from(kind: EntryKind) -> Self {
        match kind {
            EntryKind::File => Self::File,
            EntryKind::Directory => Self::Directory,
            EntryKind::Symlink => Self::Symlink,
            EntryKind::Other => Self::Other,
        }
    }
}

impl Kind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Directory => "directory",
            Self::Symlink => "symlink",
            Self::Other => "other",
        }
    }
}

/// A non-fatal issue attached to an entry.
#[derive(Clone, Debug, Serialize)]
pub struct IssueRecord {
    pub path: String,
    pub kind: String,
    pub message: String,
}

/// A leaf worth highlighting in the "top files" list.
#[derive(Clone, Debug, Serialize)]
pub struct FileRecord {
    pub path: String,
    pub size: u64,
    pub apparent_size: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modified_unix: Option<i64>,
}

/// A node in the exported tree.
#[derive(Clone, Debug, Serialize)]
pub struct ReportNode {
    pub name: String,
    pub path: String,
    pub kind: Kind,
    /// Disk usage in bytes; hard links are counted once.
    pub size: u64,
    /// Logical size in bytes.
    pub apparent_size: u64,
    pub files: u64,
    pub dirs: u64,
    pub depth: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modified_unix: Option<i64>,
    pub hidden: bool,
    pub symlink: bool,
    pub skipped: bool,
    pub hard_link_duplicate: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue: Option<IssueRecord>,
    pub children: Vec<ReportNode>,
}

/// Aggregate counters for the whole report.
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct Totals {
    pub size: u64,
    pub apparent_size: u64,
    pub files: u64,
    pub dirs: u64,
    pub max_depth: u32,
    pub issues: u64,
    pub skipped: u64,
}

/// Options used to build a report.
#[derive(Clone, Debug)]
pub struct ReportOptions {
    pub source_paths: Vec<PathBuf>,
    pub elapsed: Duration,
    pub cancelled: bool,
    /// Number of files in the `top_files` list. `0` disables the list.
    pub top_files: usize,
}

impl Default for ReportOptions {
    fn default() -> Self {
        Self {
            source_paths: Vec::new(),
            elapsed: Duration::ZERO,
            cancelled: false,
            top_files: 20,
        }
    }
}

/// A self-contained scan report.
#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub tool: &'static str,
    pub version: &'static str,
    pub generated_at_unix: i64,
    pub source_paths: Vec<String>,
    pub elapsed_ms: u64,
    pub cancelled: bool,
    pub totals: Totals,
    pub issues: Vec<IssueRecord>,
    pub top_files: Vec<FileRecord>,
    pub roots: Vec<ReportNode>,
}

impl Report {
    /// Builds a report from a finished (or cancelled) scan index.
    pub fn from_index(index: &Index, options: ReportOptions) -> Self {
        let roots = index
            .roots()
            .iter()
            .filter_map(|&id| node(index, id, Path::new("")))
            .collect();
        let issues = index
            .iter()
            .filter_map(|(id, entry)| {
                let issue = entry.issue.as_ref()?;
                Some(IssueRecord {
                    path: path_string(index, id),
                    kind: issue_kind_label(issue.kind).to_string(),
                    message: issue.message.clone(),
                })
            })
            .collect();
        let top_files = top_files(index, options.top_files);

        Self {
            tool: "diskravel",
            version: env!("CARGO_PKG_VERSION"),
            generated_at_unix: unix_seconds(SystemTime::now()).unwrap_or_default(),
            source_paths: options
                .source_paths
                .iter()
                .map(|path| path.to_string_lossy().into_owned())
                .collect(),
            elapsed_ms: duration_millis(options.elapsed),
            cancelled: options.cancelled,
            totals: Totals {
                size: index.total_size(),
                apparent_size: index.total_apparent_size(),
                files: index.total_files(),
                dirs: index.total_dirs(),
                max_depth: index.max_depth(),
                issues: index.issue_count(),
                skipped: index.skipped_count(),
            },
            issues,
            top_files,
            roots,
        }
    }

    /// Depth-first traversal of all nodes.
    pub fn walk(&self) -> impl Iterator<Item = &ReportNode> + '_ {
        let mut stack: Vec<&ReportNode> = self.roots.iter().rev().collect();
        std::iter::from_fn(move || {
            let node = stack.pop()?;
            stack.extend(node.children.iter().rev());
            Some(node)
        })
    }

    /// Items for a character-cell treemap.
    ///
    /// A single root is expanded into its children, so the map shows what is
    /// actually taking space. Multiple roots are kept separate and their
    /// children are prefixed with the root name.
    pub fn treemap_items(&self) -> Vec<(String, u64)> {
        let multi_root = self.roots.len() > 1;
        let mut items = Vec::new();
        for root in &self.roots {
            let root_label = root_name(root);
            if root.children.is_empty() {
                items.push((root_label, root.size));
                continue;
            }
            for child in &root.children {
                if child.size == 0 {
                    continue;
                }
                let label = if multi_root {
                    format!("{root_label}/{}", child.name)
                } else {
                    child.name.clone()
                };
                items.push((label, child.size));
            }
        }
        items
    }
}

fn root_name(root: &ReportNode) -> String {
    Path::new(&root.path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| root.path.clone())
}

fn node(index: &Index, id: EntryId, parent: &Path) -> Option<ReportNode> {
    let entry = index.entry(id)?;
    let path = parent.join(&entry.name);
    let children = index
        .children(id)
        .iter()
        .filter_map(|&child| node(index, child, &path))
        .collect();
    let path = path.to_string_lossy().into_owned();
    let issue = entry.issue.as_ref().map(|issue| IssueRecord {
        path: path.clone(),
        kind: issue_kind_label(issue.kind).to_string(),
        message: issue.message.clone(),
    });

    Some(ReportNode {
        name: entry.name_lossy(),
        path,
        kind: entry.kind.into(),
        size: entry.size,
        apparent_size: entry.apparent_size,
        files: entry.file_count,
        dirs: entry.dir_count,
        depth: entry.depth,
        modified_unix: entry.modified.and_then(unix_seconds),
        hidden: entry.is_hidden,
        symlink: entry.is_symlink,
        skipped: entry.skipped,
        hard_link_duplicate: entry.hard_link_duplicate,
        issue,
        children,
    })
}

fn top_files(index: &Index, limit: usize) -> Vec<FileRecord> {
    if limit == 0 {
        return Vec::new();
    }
    let mut files: Vec<_> = index
        .iter()
        .filter(|(_, entry)| entry.kind.is_file())
        .collect();
    // Select by size before constructing paths. Only files tied at the cutoff
    // require paths to decide which entries belong in the top list.
    if files.len() > limit {
        files.select_nth_unstable_by(limit, |a, b| b.1.size.cmp(&a.1.size));
        let cutoff = files[limit].1.size;
        files.retain(|(_, entry)| entry.size >= cutoff);
    }
    let mut files: Vec<FileRecord> = files
        .into_iter()
        .map(|(id, entry)| FileRecord {
            path: path_string(index, id),
            size: entry.size,
            apparent_size: entry.apparent_size,
            modified_unix: entry.modified.and_then(unix_seconds),
        })
        .collect();
    let order =
        |a: &FileRecord, b: &FileRecord| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path));
    if files.len() > limit {
        files.select_nth_unstable_by(limit, order);
        files.truncate(limit);
    }
    files.sort_unstable_by(order);
    files
}

fn path_string(index: &Index, id: EntryId) -> String {
    index
        .path_of(id)
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn issue_kind_label(kind: ScanIssueKind) -> &'static str {
    match kind {
        ScanIssueKind::PermissionDenied => "permission_denied",
        ScanIssueKind::NotFound => "not_found",
        ScanIssueKind::LoopDetected => "loop_detected",
        ScanIssueKind::CrossFilesystem => "cross_filesystem",
        ScanIssueKind::MaxDepth => "max_depth",
        ScanIssueKind::Io => "io",
    }
}

fn unix_seconds(time: SystemTime) -> Option<i64> {
    let duration = time.duration_since(UNIX_EPOCH).ok()?;
    Some(duration.as_secs() as i64)
}

fn duration_millis(duration: Duration) -> u64 {
    let millis = duration.as_millis();
    u64::try_from(millis).unwrap_or(u64::MAX)
}

/// Formats a byte count with binary units (`1.5 MiB`).
pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use diskravel_core::{EntryMeta, IndexBuilder};

    use super::*;

    fn index() -> Index {
        let root = PathBuf::from("/root");
        let mut builder = IndexBuilder::new();
        builder.add_root(root.clone(), EntryMeta::new(EntryKind::Directory));
        builder
            .add_entry(
                &root,
                Path::new("/root/large"),
                EntryMeta::new(EntryKind::File).with_size(100),
            )
            .unwrap();
        builder
            .add_entry(
                &root,
                Path::new("/root/small"),
                EntryMeta::new(EntryKind::File).with_size(1),
            )
            .unwrap();
        builder.finish()
    }

    #[test]
    fn report_expands_a_single_root_for_the_treemap() {
        let report = Report::from_index(&index(), ReportOptions::default());
        let items = report.treemap_items();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0], ("large".to_string(), 100));
        assert_eq!(items[1], ("small".to_string(), 1));
    }

    #[test]
    fn report_totals_and_top_files_are_filled() {
        let report = Report::from_index(
            &index(),
            ReportOptions {
                source_paths: vec![PathBuf::from("/root")],
                elapsed: Duration::from_millis(250),
                cancelled: true,
                top_files: 1,
            },
        );
        assert_eq!(report.totals.files, 2);
        assert_eq!(report.totals.size, 101);
        assert_eq!(report.elapsed_ms, 250);
        assert!(report.cancelled);
        assert_eq!(report.top_files.len(), 1);
        assert_eq!(report.top_files[0].size, 100);
        assert!(report.top_files[0].path.ends_with("large"));
    }

    #[test]
    fn top_files_preserves_name_order_at_size_cutoff() {
        let root = PathBuf::from("/root");
        let mut builder = IndexBuilder::new();
        builder.add_root(root.clone(), EntryMeta::new(EntryKind::Directory));
        for (name, size) in [("z", 3), ("b", 5), ("a", 5), ("big", 10), ("c", 5)] {
            builder
                .add_entry(
                    &root,
                    &root.join(name),
                    EntryMeta::new(EntryKind::File).with_size(size),
                )
                .unwrap();
        }
        let index = builder.finish();
        let paths: Vec<_> = top_files(&index, 3)
            .into_iter()
            .map(|file| file.path)
            .collect();
        assert_eq!(
            paths,
            ["big", "a", "b"].map(|name| root.join(name).display().to_string())
        );
    }

    #[test]
    fn empty_root_is_its_own_treemap_tile() {
        let root = PathBuf::from("/empty");
        let mut builder = IndexBuilder::new();
        builder.add_root(root, EntryMeta::new(EntryKind::Directory));
        let index = builder.finish();
        let report = Report::from_index(&index, ReportOptions::default());
        assert_eq!(report.treemap_items(), vec![("empty".to_string(), 0)]);
    }

    #[test]
    fn human_bytes_uses_binary_units() {
        assert_eq!(human_bytes(0), "0 B");
        assert_eq!(human_bytes(1023), "1023 B");
        assert_eq!(human_bytes(1024), "1.0 KiB");
        assert_eq!(human_bytes(1024 * 1024 * 3 / 2), "1.5 MiB");
    }
}
