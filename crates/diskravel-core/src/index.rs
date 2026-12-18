use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Stable identity of a file on a volume.
///
/// On Unix this is `(st_dev, st_ino)`, on Windows
/// `(volume serial number, file index)`. It is used to recognise hard links
/// and, when symlinks are followed, directory cycles.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct FileId {
    pub volume: u64,
    pub index: u64,
}

impl FileId {
    pub const fn new(volume: u64, index: u64) -> Self {
        Self { volume, index }
    }
}

/// Identifier of a node inside [`Index`].
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct EntryId(pub u32);

impl EntryId {
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// Kind of a filesystem entry.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum EntryKind {
    File,
    Directory,
    /// A symlink, junction or other reparse point that was not followed.
    Symlink,
    /// Sockets, FIFOs, devices and anything else that has no useful size.
    Other,
}

impl EntryKind {
    pub const fn is_dir(self) -> bool {
        matches!(self, Self::Directory)
    }

    pub const fn is_file(self) -> bool {
        matches!(self, Self::File)
    }
}

/// Classification of a non-fatal scan issue.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum ScanIssueKind {
    /// The OS denied access to an entry.
    PermissionDenied,
    /// An entry disappeared or a symlink target was missing.
    NotFound,
    /// Following symlinks/reparse points would revisit a directory.
    LoopDetected,
    /// A mount point on another filesystem was skipped.
    CrossFilesystem,
    /// `ScanOptions::max_depth` stopped the traversal here.
    MaxDepth,
    /// Any other I/O problem.
    Io,
}

/// A non-fatal problem encountered while scanning.
///
/// Access errors and broken links never abort a scan; they are attached to the
/// affected entry (when it exists) and counted in the scan progress.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScanIssue {
    pub kind: ScanIssueKind,
    pub message: String,
}

impl ScanIssue {
    pub fn new(kind: ScanIssueKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    pub fn from_io(error: &io::Error) -> Self {
        let kind = match error.kind() {
            io::ErrorKind::PermissionDenied => ScanIssueKind::PermissionDenied,
            io::ErrorKind::NotFound => ScanIssueKind::NotFound,
            _ => ScanIssueKind::Io,
        };
        Self::new(kind, error.to_string())
    }
}

/// A node in the scanned tree.
#[derive(Clone, Debug)]
pub struct Entry {
    /// Last path component. For a scan root this is the full path.
    pub name: OsString,
    pub kind: EntryKind,
    /// Disk usage in bytes. Hard-linked files are counted once.
    pub size: u64,
    /// Logical size in bytes. Hard-linked files are counted per directory
    /// entry, so the sum can exceed the disk usage.
    pub apparent_size: u64,
    /// Number of regular files in this subtree (for a file: 0 or 1).
    pub file_count: u64,
    /// Number of directories in this subtree, excluding this entry.
    pub dir_count: u64,
    /// Nesting depth relative to the scan root (`0` for roots).
    pub depth: u32,
    pub parent: Option<EntryId>,
    /// Direct children, sorted by size (largest first), then by name.
    pub children: Vec<EntryId>,
    pub modified: Option<SystemTime>,
    /// Number of hard links to the file (1 for ordinary files).
    pub link_count: u32,
    /// Filesystem identity when the platform exposes it.
    pub file_id: Option<FileId>,
    /// `true` when this file was already charged to another hard link.
    pub hard_link_duplicate: bool,
    /// `true` when the path itself is a symlink/reparse point.
    pub is_symlink: bool,
    /// `true` for dotfiles and Windows hidden attributes.
    pub is_hidden: bool,
    /// Non-fatal problem attached to this entry.
    pub issue: Option<ScanIssue>,
    /// `true` when traversal stopped at this entry (permissions, max depth,
    /// another filesystem or a symlink loop).
    pub skipped: bool,
}

impl Entry {
    pub fn is_dir(&self) -> bool {
        self.kind.is_dir()
    }

    pub fn is_file(&self) -> bool {
        self.kind.is_file()
    }

    /// Returns the raw path components from this entry up to its root.
    ///
    /// Prefer [`Index::path_of`], which reconstructs the full path.
    pub fn name_lossy(&self) -> String {
        self.name.to_string_lossy().into_owned()
    }
}

/// Metadata supplied by the scanner for a new index entry.
#[derive(Clone, Debug)]
pub struct EntryMeta {
    pub kind: EntryKind,
    pub apparent_size: u64,
    pub modified: Option<SystemTime>,
    pub link_count: u32,
    pub file_id: Option<FileId>,
    pub is_symlink: bool,
    pub is_hidden: bool,
    pub issue: Option<ScanIssue>,
    pub skipped: bool,
}

impl EntryMeta {
    pub fn new(kind: EntryKind) -> Self {
        Self {
            kind,
            apparent_size: 0,
            modified: None,
            link_count: 1,
            file_id: None,
            is_symlink: false,
            is_hidden: false,
            issue: None,
            skipped: false,
        }
    }

    pub fn with_size(mut self, size: u64) -> Self {
        self.apparent_size = size;
        self
    }

    pub fn with_issue(mut self, issue: ScanIssue) -> Self {
        self.issue = Some(issue);
        self
    }

    pub fn skipped(mut self, skipped: bool) -> Self {
        self.skipped = skipped;
        self
    }
}

impl Default for EntryMeta {
    fn default() -> Self {
        Self::new(EntryKind::Other)
    }
}

/// Immutable in-memory snapshot of a scan.
#[derive(Debug)]
pub struct Index {
    entries: Vec<Entry>,
    roots: Vec<EntryId>,
    total_size: u64,
    total_apparent_size: u64,
    total_files: u64,
    total_dirs: u64,
    max_depth: u32,
    issue_count: u64,
    skipped_count: u64,
}

impl Index {
    pub fn roots(&self) -> &[EntryId] {
        &self.roots
    }

    pub fn entry(&self, id: EntryId) -> Option<&Entry> {
        self.entries.get(id.index())
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Iterates over all entries together with their ids.
    pub fn iter(&self) -> impl Iterator<Item = (EntryId, &Entry)> + '_ {
        self.entries
            .iter()
            .enumerate()
            .map(|(i, entry)| (EntryId(i as u32), entry))
    }

    pub fn children(&self, id: EntryId) -> &[EntryId] {
        self.entry(id)
            .map(|entry| entry.children.as_slice())
            .unwrap_or(&[])
    }

    /// Finds a direct child by name.
    pub fn child(&self, parent: EntryId, name: impl AsRef<OsStr>) -> Option<EntryId> {
        let name = name.as_ref();
        self.children(parent)
            .iter()
            .copied()
            .find(|&child| self.entries[child.index()].name.as_os_str() == name)
    }

    /// Reconstructs the absolute path of an entry.
    pub fn path_of(&self, id: EntryId) -> Option<PathBuf> {
        let mut chain = Vec::new();
        let mut current = Some(id);
        while let Some(entry_id) = current {
            let entry = self.entry(entry_id)?;
            chain.push(entry.name.clone());
            current = entry.parent;
        }
        let mut components = chain.into_iter().rev();
        let mut path = PathBuf::from(components.next()?);
        for component in components {
            path.push(component);
        }
        Some(path)
    }

    /// Paths of all scan roots, in the order they were scanned.
    pub fn root_paths(&self) -> impl Iterator<Item = PathBuf> + '_ {
        self.roots.iter().filter_map(|&id| self.path_of(id))
    }

    /// Total disk usage: hard-linked files are counted once.
    pub fn total_size(&self) -> u64 {
        self.total_size
    }

    /// Sum of logical file sizes; hard links may be counted more than once.
    pub fn total_apparent_size(&self) -> u64 {
        self.total_apparent_size
    }

    pub fn total_files(&self) -> u64 {
        self.total_files
    }

    /// Number of directory entries, including scan roots.
    pub fn total_dirs(&self) -> u64 {
        self.total_dirs
    }

    /// Maximum entry depth in the whole scan (`0` for a root-only scan).
    pub fn max_depth(&self) -> u32 {
        self.max_depth
    }

    /// Number of non-fatal issues that were attached to entries.
    pub fn issue_count(&self) -> u64 {
        self.issue_count
    }

    /// Number of entries where traversal was intentionally stopped.
    pub fn skipped_count(&self) -> u64 {
        self.skipped_count
    }
}

/// Builds an [`Index`] incrementally from scanner events.
///
/// Entries must be added after their parent. The builder keeps a path-to-id map
/// for directories, so the scanner can emit events in any order between
/// independent branches.
#[derive(Debug)]
pub struct IndexBuilder {
    index: Index,
    dir_paths: HashMap<PathBuf, EntryId>,
    seen_hard_links: HashSet<FileId>,
    dedupe_hard_links: bool,
    issue_limit: Option<usize>,
    stored_issues: usize,
}

impl Default for IndexBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl IndexBuilder {
    /// Returns an entry already accepted by the builder.
    pub fn entry(&self, id: EntryId) -> Option<&Entry> {
        self.index.entries.get(id.index())
    }

    /// Resolves the id of a known directory entry from its native path.
    ///
    /// The lookup uses the original `PathBuf` key, never a lossy string, so
    /// distinct non-UTF-8 paths cannot collide. Used by the scanner to attach
    /// live issue events to authoritative entry ids.
    pub fn entry_id_for_path(&self, path: &Path) -> Option<EntryId> {
        self.dir_paths.get(path).copied()
    }

    pub fn new() -> Self {
        Self {
            index: Index {
                entries: Vec::new(),
                roots: Vec::new(),
                total_size: 0,
                total_apparent_size: 0,
                total_files: 0,
                total_dirs: 0,
                max_depth: 0,
                issue_count: 0,
                skipped_count: 0,
            },
            dir_paths: HashMap::new(),
            seen_hard_links: HashSet::new(),
            dedupe_hard_links: true,
            issue_limit: None,
            stored_issues: 0,
        }
    }

    pub fn with_capacity(entries: usize) -> Self {
        let mut builder = Self::new();
        builder.index.entries.reserve(entries);
        builder
    }

    /// Enables or disables global hard-link deduplication.
    pub fn dedupe_hard_links(mut self, dedupe: bool) -> Self {
        self.dedupe_hard_links = dedupe;
        self
    }

    /// Bounds the number of stored issue messages (the counter is unbounded).
    pub fn issue_limit(mut self, limit: Option<usize>) -> Self {
        self.issue_limit = limit;
        self
    }

    /// Adds a scan root. Returns its id.
    pub fn add_root(&mut self, path: PathBuf, meta: EntryMeta) -> EntryId {
        let (size, hard_link_duplicate) = self.charge_size(&meta);
        let (issue, skipped) = self.prepare_issue(meta.issue, meta.skipped);
        let id = EntryId(self.index.entries.len() as u32);
        let entry = Entry {
            name: path.clone().into_os_string(),
            kind: meta.kind,
            size,
            apparent_size: if meta.kind.is_file() {
                meta.apparent_size
            } else {
                0
            },
            file_count: 0,
            dir_count: 0,
            depth: 0,
            parent: None,
            children: Vec::new(),
            modified: meta.modified,
            link_count: meta.link_count.max(1),
            file_id: meta.file_id,
            hard_link_duplicate,
            is_symlink: meta.is_symlink,
            is_hidden: meta.is_hidden,
            issue,
            skipped,
        };
        self.index.entries.push(entry);
        self.index.roots.push(id);
        if meta.kind.is_dir() {
            self.dir_paths.insert(path, id);
        }
        id
    }

    /// Adds a child entry below `parent_path`.
    ///
    /// Returns `None` when the parent is unknown; the caller can treat this as
    /// an internal inconsistency or a vanished directory.
    pub fn add_entry(
        &mut self,
        parent_path: &Path,
        path: &Path,
        meta: EntryMeta,
    ) -> Option<EntryId> {
        let parent = self.dir_paths.get(parent_path).copied()?;
        let depth = self.index.entries[parent.index()].depth.saturating_add(1);
        let name = path
            .file_name()
            .map(OsStr::to_os_string)
            .unwrap_or_else(|| path.as_os_str().to_os_string());
        let (size, hard_link_duplicate) = self.charge_size(&meta);
        let (issue, skipped) = self.prepare_issue(meta.issue, meta.skipped);
        let id = EntryId(self.index.entries.len() as u32);
        let entry = Entry {
            name,
            kind: meta.kind,
            size,
            apparent_size: if meta.kind.is_file() {
                meta.apparent_size
            } else {
                0
            },
            file_count: 0,
            dir_count: 0,
            depth,
            parent: Some(parent),
            children: Vec::new(),
            modified: meta.modified,
            link_count: meta.link_count.max(1),
            file_id: meta.file_id,
            hard_link_duplicate,
            is_symlink: meta.is_symlink,
            is_hidden: meta.is_hidden,
            issue,
            skipped,
        };
        self.index.entries.push(entry);
        self.index.entries[parent.index()].children.push(id);
        if meta.kind.is_dir() {
            self.dir_paths.insert(path.to_path_buf(), id);
        }
        Some(id)
    }

    /// Attaches an issue to an already-known directory (for example when
    /// `read_dir` fails after the directory entry was emitted).
    pub fn record_issue(&mut self, path: &Path, issue: ScanIssue, skipped: bool) {
        self.record_issue_opt(path, Some(issue), skipped);
    }

    /// Same as [`IndexBuilder::record_issue`], but the message may have been
    /// dropped because of the issue limit.
    pub fn record_issue_opt(&mut self, path: &Path, issue: Option<ScanIssue>, skipped: bool) {
        self.index.issue_count += 1;
        let stored = self.take_stored_issue(issue);
        let Some(id) = self.dir_paths.get(path).copied() else {
            return;
        };
        let entry = &mut self.index.entries[id.index()];
        if entry.issue.is_none() {
            entry.issue = stored;
        }
        if skipped && !entry.skipped {
            entry.skipped = true;
            self.index.skipped_count += 1;
        }
    }

    /// Counts an issue that has no corresponding entry (for example a
    /// directory that vanished before its event was collected).
    pub fn note_issue(&mut self) {
        self.index.issue_count += 1;
    }

    /// Marks an existing entry as skipped without adding a message.
    pub fn mark_skipped(&mut self, path: &Path) {
        if let Some(id) = self.dir_paths.get(path).copied() {
            let entry = &mut self.index.entries[id.index()];
            if !entry.skipped {
                entry.skipped = true;
                self.index.skipped_count += 1;
            }
        }
    }

    /// Completes aggregation and returns the immutable index.
    pub fn finish(mut self) -> Index {
        let len = self.index.entries.len();
        // Children are always created after their parent, so reverse order is
        // a valid post-order traversal.
        for i in (0..len).rev() {
            if self.index.entries[i].kind.is_dir() {
                let (size, apparent, files, dirs) = {
                    let children = &self.index.entries[i].children;
                    let mut size = 0u64;
                    let mut apparent = 0u64;
                    let mut files = 0u64;
                    let mut dirs = 0u64;
                    for &child in children {
                        let child = &self.index.entries[child.index()];
                        size += child.size;
                        apparent += child.apparent_size;
                        files += child.file_count;
                        if child.kind.is_dir() {
                            dirs += child.dir_count + 1;
                        }
                    }
                    (size, apparent, files, dirs)
                };
                let entry = &mut self.index.entries[i];
                entry.size = size;
                entry.apparent_size = apparent;
                entry.file_count = files;
                entry.dir_count = dirs;
            } else {
                let entry = &mut self.index.entries[i];
                entry.file_count = u64::from(entry.kind.is_file());
                entry.dir_count = 0;
            }
        }

        // Sort children by size (descending) with a stable name tie-breaker.
        for i in 0..len {
            if !self.index.entries[i].kind.is_dir() {
                continue;
            }
            let mut children = std::mem::take(&mut self.index.entries[i].children);
            children.sort_unstable_by(|&a, &b| {
                let a = &self.index.entries[a.index()];
                let b = &self.index.entries[b.index()];
                b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name))
            });
            self.index.entries[i].children = children;
        }

        self.index.total_size = self
            .index
            .roots
            .iter()
            .map(|&id| self.index.entries[id.index()].size)
            .sum();
        self.index.total_apparent_size = self
            .index
            .roots
            .iter()
            .map(|&id| self.index.entries[id.index()].apparent_size)
            .sum();
        self.index.total_files = self
            .index
            .roots
            .iter()
            .map(|&id| self.index.entries[id.index()].file_count)
            .sum();
        self.index.total_dirs = self
            .index
            .entries
            .iter()
            .filter(|entry| entry.kind.is_dir())
            .count() as u64;
        self.index.max_depth = self
            .index
            .entries
            .iter()
            .map(|entry| entry.depth)
            .max()
            .unwrap_or(0);
        self.index
    }

    fn charge_size(&mut self, meta: &EntryMeta) -> (u64, bool) {
        if !meta.kind.is_file() {
            return (0, false);
        }
        if !self.dedupe_hard_links || meta.link_count <= 1 {
            return (meta.apparent_size, false);
        }
        let Some(file_id) = meta.file_id else {
            return (meta.apparent_size, false);
        };
        if self.seen_hard_links.insert(file_id) {
            (meta.apparent_size, false)
        } else {
            (0, true)
        }
    }

    fn prepare_issue(
        &mut self,
        issue: Option<ScanIssue>,
        skipped: bool,
    ) -> (Option<ScanIssue>, bool) {
        if issue.is_some() {
            self.index.issue_count += 1;
        }
        let issue = self.take_stored_issue(issue);
        if skipped {
            self.index.skipped_count += 1;
        }
        (issue, skipped)
    }

    fn take_stored_issue(&mut self, issue: Option<ScanIssue>) -> Option<ScanIssue> {
        let issue = issue?;
        if self
            .issue_limit
            .is_some_and(|limit| self.stored_issues >= limit)
        {
            return None;
        }
        self.stored_issues += 1;
        Some(issue)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file_meta(size: u64) -> EntryMeta {
        EntryMeta::new(EntryKind::File).with_size(size)
    }

    fn dir_meta() -> EntryMeta {
        EntryMeta::new(EntryKind::Directory)
    }

    #[test]
    fn aggregates_sizes_files_and_dirs() {
        let mut builder = IndexBuilder::new();
        let root_path = PathBuf::from("/root");
        let root = builder.add_root(root_path.clone(), dir_meta());

        let a = builder
            .add_entry(&root_path, Path::new("/root/a"), file_meta(100))
            .unwrap();
        let b = builder
            .add_entry(&root_path, Path::new("/root/b"), file_meta(50))
            .unwrap();
        let child_dir = builder
            .add_entry(&root_path, Path::new("/root/sub"), dir_meta())
            .unwrap();
        let c = builder
            .add_entry(
                Path::new("/root/sub"),
                Path::new("/root/sub/c"),
                file_meta(25),
            )
            .unwrap();

        let index = builder.finish();
        let root = index.entry(root).unwrap();
        assert_eq!(root.size, 175);
        assert_eq!(root.apparent_size, 175);
        assert_eq!(root.file_count, 3);
        assert_eq!(root.dir_count, 1);
        assert_eq!(index.total_files(), 3);
        assert_eq!(index.total_dirs(), 2);
        assert_eq!(index.max_depth(), 2);
        assert_eq!(index.entry(a).unwrap().file_count, 1);
        assert_eq!(index.entry(b).unwrap().size, 50);
        assert_eq!(index.entry(child_dir).unwrap().size, 25);
        assert_eq!(index.entry(c).unwrap().depth, 2);
    }

    #[test]
    fn hard_links_are_charged_once() {
        let mut builder = IndexBuilder::new();
        let root_path = PathBuf::from("/root");
        let root = builder.add_root(root_path.clone(), dir_meta());
        let id = FileId::new(1, 42);

        let mut first = file_meta(1000);
        first.link_count = 2;
        first.file_id = Some(id);
        let mut second = file_meta(1000);
        second.link_count = 2;
        second.file_id = Some(id);

        builder
            .add_entry(&root_path, Path::new("/root/one"), first)
            .unwrap();
        let duplicate = builder
            .add_entry(&root_path, Path::new("/root/two"), second)
            .unwrap();

        let index = builder.finish();
        let root = index.entry(root).unwrap();
        assert_eq!(root.size, 1000);
        assert_eq!(root.apparent_size, 2000);
        assert_eq!(root.file_count, 2);
        let duplicate = index.entry(duplicate).unwrap();
        assert!(duplicate.hard_link_duplicate);
        assert_eq!(duplicate.size, 0);
        assert_eq!(duplicate.apparent_size, 1000);
    }

    #[test]
    fn hard_link_dedup_can_be_disabled() {
        let mut builder = IndexBuilder::new().dedupe_hard_links(false);
        let root_path = PathBuf::from("/root");
        let root = builder.add_root(root_path.clone(), dir_meta());
        let id = FileId::new(1, 42);
        for name in ["a", "b"] {
            let mut meta = file_meta(100);
            meta.link_count = 2;
            meta.file_id = Some(id);
            builder
                .add_entry(&root_path, &Path::new("/root").join(name), meta)
                .unwrap();
        }
        let index = builder.finish();
        assert_eq!(index.entry(root).unwrap().size, 200);
    }

    #[test]
    fn path_of_reconstructs_root_and_children() {
        let mut builder = IndexBuilder::new();
        let root_path = PathBuf::from("/root");
        let root = builder.add_root(root_path.clone(), dir_meta());
        let sub = builder
            .add_entry(&root_path, Path::new("/root/sub"), dir_meta())
            .unwrap();
        let file = builder
            .add_entry(
                Path::new("/root/sub"),
                Path::new("/root/sub/file.txt"),
                file_meta(1),
            )
            .unwrap();
        let index = builder.finish();
        assert_eq!(index.path_of(root).unwrap(), PathBuf::from("/root"));
        assert_eq!(index.path_of(sub).unwrap(), PathBuf::from("/root/sub"));
        assert_eq!(
            index.path_of(file).unwrap(),
            PathBuf::from("/root/sub/file.txt")
        );
        assert_eq!(
            index
                .child(root, "sub")
                .map(|id| index.path_of(id).unwrap()),
            Some(PathBuf::from("/root/sub"))
        );
    }

    #[test]
    fn children_are_sorted_by_size_desc() {
        let mut builder = IndexBuilder::new();
        let root_path = PathBuf::from("/root");
        let root = builder.add_root(root_path.clone(), dir_meta());
        builder
            .add_entry(&root_path, Path::new("/root/small"), file_meta(1))
            .unwrap();
        builder
            .add_entry(&root_path, Path::new("/root/large"), file_meta(100))
            .unwrap();
        let index = builder.finish();
        let names: Vec<_> = index
            .children(root)
            .iter()
            .map(|&id| index.entry(id).unwrap().name_lossy())
            .collect();
        assert_eq!(names, ["large", "small"]);
    }

    #[test]
    fn issue_limit_keeps_counter_but_drops_messages() {
        let mut builder = IndexBuilder::new().issue_limit(Some(1));
        let root_path = PathBuf::from("/root");
        builder.add_root(root_path.clone(), dir_meta());
        let issue = ScanIssue::new(ScanIssueKind::PermissionDenied, "denied");
        builder.record_issue(&root_path, issue.clone(), true);
        builder.record_issue(&root_path, issue, true);
        let index = builder.finish();
        assert_eq!(index.issue_count(), 2);
        assert_eq!(index.skipped_count(), 1);
        assert!(index.entry(index.roots()[0]).unwrap().issue.is_some());
    }

    #[test]
    fn issue_limit_still_counts_entry_issues() {
        let mut builder = IndexBuilder::new().issue_limit(Some(1));
        let root_path = PathBuf::from("/root");
        builder.add_root(root_path.clone(), dir_meta());
        for name in ["a", "b", "c"] {
            let mut meta = file_meta(1);
            meta.issue = Some(ScanIssue::new(ScanIssueKind::Io, "boom"));
            builder
                .add_entry(&root_path, &Path::new("/root").join(name), meta)
                .unwrap();
        }
        let index = builder.finish();
        assert_eq!(index.issue_count(), 3);
        let with_message = index
            .iter()
            .filter(|(_, entry)| entry.issue.is_some())
            .count();
        assert_eq!(with_message, 1);
    }

    #[test]
    fn multi_root_totals_are_summed() {
        let mut builder = IndexBuilder::new();
        builder.add_root(PathBuf::from("/a"), dir_meta());
        builder
            .add_entry(Path::new("/a"), Path::new("/a/one"), file_meta(10))
            .unwrap();
        builder.add_root(PathBuf::from("/b"), dir_meta());
        builder
            .add_entry(Path::new("/b"), Path::new("/b/two"), file_meta(20))
            .unwrap();
        let index = builder.finish();
        assert_eq!(index.roots().len(), 2);
        assert_eq!(index.total_size(), 30);
        assert_eq!(index.total_files(), 2);
        assert_eq!(index.total_dirs(), 2);
    }
}
