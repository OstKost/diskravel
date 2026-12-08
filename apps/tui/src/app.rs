//! TUI state and navigation logic, independent of rendering.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::SystemTime;

use diskravel_core::{Entry, EntryId, Index};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SortMode {
    Size,
    Name,
    Modified,
}

impl SortMode {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Size => "size",
            Self::Name => "name",
            Self::Modified => "modified",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Size => Self::Name,
            Self::Name => Self::Modified,
            Self::Modified => Self::Size,
        }
    }
}

/// Directory browsing state after a scan has finished.
#[derive(Debug)]
pub struct Browser {
    pub index: Index,
    pub node: EntryId,
    pub cursor: usize,
    pub sort: SortMode,
    pub filter: Option<String>,
    pub input: Option<String>,
    pub marked: BTreeSet<EntryId>,
}

impl Browser {
    pub fn new(index: Index) -> Option<Self> {
        let node = *index.roots().first()?;
        Some(Self {
            index,
            node,
            cursor: 0,
            sort: SortMode::Size,
            filter: None,
            input: None,
            marked: BTreeSet::new(),
        })
    }

    pub fn current(&self) -> Option<&Entry> {
        self.index.entry(self.node)
    }

    pub fn current_path(&self) -> String {
        self.index
            .path_of(self.node)
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// Children of the current directory after filtering and sorting.
    pub fn visible(&self) -> Vec<EntryId> {
        let mut children: Vec<EntryId> = self
            .index
            .children(self.node)
            .iter()
            .copied()
            .filter(|&id| {
                let Some(entry) = self.index.entry(id) else {
                    return false;
                };
                match &self.filter {
                    Some(filter) => entry
                        .name_lossy()
                        .to_ascii_lowercase()
                        .contains(&filter.to_ascii_lowercase()),
                    None => true,
                }
            })
            .collect();

        match self.sort {
            SortMode::Size => children.sort_unstable_by(|&a, &b| {
                let a = self.index.entry(a).expect("child entry");
                let b = self.index.entry(b).expect("child entry");
                b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name))
            }),
            SortMode::Name => children.sort_unstable_by(|&a, &b| {
                let a = self.index.entry(a).expect("child entry");
                let b = self.index.entry(b).expect("child entry");
                a.name.cmp(&b.name)
            }),
            SortMode::Modified => children.sort_unstable_by(|&a, &b| {
                let a = self.index.entry(a).expect("child entry");
                let b = self.index.entry(b).expect("child entry");
                sort_time(b.modified).cmp(&sort_time(a.modified))
            }),
        }
        children
    }

    pub fn selected(&self) -> Option<EntryId> {
        self.visible().get(self.cursor).copied()
    }

    pub fn selected_entry(&self) -> Option<&Entry> {
        self.index.entry(self.selected()?)
    }

    pub fn move_up(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
        }
    }

    pub fn move_down(&mut self) {
        let len = self.visible().len();
        if self.cursor + 1 < len {
            self.cursor += 1;
        }
    }

    pub fn move_home(&mut self) {
        self.cursor = 0;
    }

    pub fn move_end(&mut self) {
        self.cursor = self.visible().len().saturating_sub(1);
    }

    /// Enters the selected directory. Returns false for files.
    pub fn enter(&mut self) -> bool {
        let Some(id) = self.selected() else {
            return false;
        };
        let Some(entry) = self.index.entry(id) else {
            return false;
        };
        if !entry.is_dir() {
            return false;
        }
        self.node = id;
        self.cursor = 0;
        self.filter = None;
        true
    }

    /// Goes to the parent directory. Returns false at a scan root.
    pub fn back(&mut self) -> bool {
        let Some(parent) = self.current().and_then(|entry| entry.parent) else {
            return false;
        };
        let previous = self.node;
        self.node = parent;
        self.cursor = self
            .visible()
            .iter()
            .position(|&id| id == previous)
            .unwrap_or(0);
        self.filter = None;
        true
    }

    pub fn cycle_sort(&mut self) {
        self.sort = self.sort.next();
        self.cursor = 0;
    }

    pub fn toggle_mark(&mut self) {
        let Some(id) = self.selected() else {
            return;
        };
        if !self.marked.remove(&id) {
            self.marked.insert(id);
        }
    }

    pub fn start_search(&mut self) {
        self.input = Some(self.filter.clone().unwrap_or_default());
    }

    pub fn input_push(&mut self, ch: char) {
        if let Some(input) = &mut self.input {
            input.push(ch);
        }
    }

    pub fn input_backspace(&mut self) {
        if let Some(input) = &mut self.input {
            input.pop();
        }
    }

    pub fn apply_search(&mut self) {
        let Some(input) = self.input.take() else {
            return;
        };
        self.filter = (!input.is_empty()).then_some(input);
        self.cursor = 0;
    }

    pub fn cancel_search(&mut self) {
        self.input = None;
    }

    pub fn is_marked(&self, id: EntryId) -> bool {
        self.marked.contains(&id)
    }

    /// Items for the size map: direct children with a non-zero size.
    pub fn treemap_items(&self) -> Vec<(String, u64)> {
        self.visible()
            .iter()
            .filter_map(|&id| {
                let entry = self.index.entry(id)?;
                (entry.size > 0).then(|| (entry.name_lossy(), entry.size))
            })
            .collect()
    }

    pub fn depth(&self) -> u32 {
        self.current().map(|entry| entry.depth).unwrap_or(0)
    }

    /// Paths to delete: marked entries, or the selection when nothing is marked.
    pub fn target_paths(&self) -> Vec<PathBuf> {
        let ids: Vec<EntryId> = if self.marked.is_empty() {
            self.selected().into_iter().collect()
        } else {
            self.marked.iter().copied().collect()
        };
        ids.iter()
            .filter_map(|&id| self.index.path_of(id))
            .collect()
    }

    pub fn root_path(&self) -> Option<PathBuf> {
        self.index
            .roots()
            .first()
            .and_then(|&id| self.index.path_of(id))
    }
}

fn sort_time(time: Option<SystemTime>) -> u64 {
    time.and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use diskravel_core::{EntryKind, EntryMeta, IndexBuilder};

    use super::*;

    fn file(size: u64) -> EntryMeta {
        EntryMeta::new(EntryKind::File).with_size(size)
    }

    fn dir() -> EntryMeta {
        EntryMeta::new(EntryKind::Directory)
    }

    fn index() -> Index {
        let root_path = PathBuf::from("/root");
        let mut builder = IndexBuilder::new();
        builder.add_root(root_path.clone(), dir());
        builder
            .add_entry(&root_path, Path::new("/root/big.bin"), file(300))
            .unwrap();
        builder
            .add_entry(&root_path, Path::new("/root/small.bin"), file(10))
            .unwrap();
        let sub = builder
            .add_entry(&root_path, Path::new("/root/sub"), dir())
            .unwrap();
        let _ = sub;
        builder
            .add_entry(
                Path::new("/root/sub"),
                Path::new("/root/sub/a.txt"),
                file(5),
            )
            .unwrap();
        builder.finish()
    }

    fn browser() -> Browser {
        Browser::new(index()).unwrap()
    }

    fn current(browser: &Browser) -> PathBuf {
        browser
            .index
            .path_of(browser.node)
            .expect("current directory path")
    }

    #[test]
    fn default_sort_is_by_size() {
        let browser = browser();
        let names: Vec<String> = browser
            .visible()
            .iter()
            .map(|&id| browser.index.entry(id).unwrap().name_lossy())
            .collect();
        assert_eq!(names, ["big.bin", "small.bin", "sub"]);
    }

    #[test]
    fn enter_and_back_keep_selection() {
        let mut browser = browser();
        browser.cursor = 2; // sub
        assert!(browser.enter());
        assert_eq!(current(&browser), Path::new("/root/sub"));
        assert!(browser.back());
        assert_eq!(current(&browser), Path::new("/root"));
        assert_eq!(browser.cursor, 2);
    }

    #[test]
    fn files_cannot_be_entered() {
        let mut browser = browser();
        assert!(!browser.enter());
        assert_eq!(current(&browser), Path::new("/root"));
    }

    #[test]
    fn sort_cycles_and_resets_cursor() {
        let mut browser = browser();
        browser.cursor = 2;
        browser.cycle_sort();
        assert_eq!(browser.sort, SortMode::Name);
        assert_eq!(browser.cursor, 0);
        let names: Vec<String> = browser
            .visible()
            .iter()
            .map(|&id| browser.index.entry(id).unwrap().name_lossy())
            .collect();
        assert_eq!(names, ["big.bin", "small.bin", "sub"]);
    }

    #[test]
    fn filter_is_case_insensitive_and_clamped() {
        let mut browser = browser();
        browser.cursor = 2;
        browser.start_search();
        for ch in "SUB".chars() {
            browser.input_push(ch);
        }
        browser.apply_search();
        assert_eq!(browser.filter.as_deref(), Some("SUB"));
        assert_eq!(browser.visible().len(), 1);
        assert_eq!(browser.cursor, 0);
    }

    #[test]
    fn marks_toggle() {
        let mut browser = browser();
        let id = browser.selected().unwrap();
        browser.toggle_mark();
        assert!(browser.is_marked(id));
        browser.toggle_mark();
        assert!(!browser.is_marked(id));
    }

    #[test]
    fn movement_is_bounded() {
        let mut browser = browser();
        browser.move_up();
        assert_eq!(browser.cursor, 0);
        browser.move_end();
        assert_eq!(browser.cursor, 2);
        browser.move_down();
        assert_eq!(browser.cursor, 2);
        browser.move_home();
        assert_eq!(browser.cursor, 0);
    }

    #[test]
    fn treemap_items_exclude_zero_sized_entries() {
        let browser = browser();
        let items = browser.treemap_items();
        assert_eq!(items.len(), 3);
        assert!(items.iter().all(|(_, size)| *size > 0));
    }
}
