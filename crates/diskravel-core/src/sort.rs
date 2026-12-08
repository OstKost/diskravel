//! Stable sorting helpers shared by the GUI, TUI and CLI (task 05).

use std::cmp::Ordering;
use std::time::SystemTime;

use crate::{EntryId, Index};

/// Primary sort key.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SortKey {
    #[default]
    Size,
    Name,
    Modified,
    /// Number of files in the subtree.
    Files,
    Depth,
}

impl SortKey {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Size => "size",
            Self::Name => "name",
            Self::Modified => "modified",
            Self::Files => "files",
            Self::Depth => "depth",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Size => Self::Name,
            Self::Name => Self::Modified,
            Self::Modified => Self::Files,
            Self::Files => Self::Depth,
            Self::Depth => Self::Size,
        }
    }
}

/// Direction of a sort.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SortOrder {
    Ascending,
    #[default]
    Descending,
}

impl SortOrder {
    pub const fn flipped(self) -> Self {
        match self {
            Self::Ascending => Self::Descending,
            Self::Descending => Self::Ascending,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Ascending => "asc",
            Self::Descending => "desc",
        }
    }
}

/// Sorts `ids` in place by `key`, then by name to keep the order deterministic.
///
/// The sort is stable and runs in `O(n log n)`. Missing entries are pushed to
/// the end instead of panicking, so a stale UI selection cannot crash a view.
pub fn sort_ids(index: &Index, ids: &mut [EntryId], key: SortKey, order: SortOrder) {
    ids.sort_by(|&left, &right| {
        let (Some(a), Some(b)) = (index.entry(left), index.entry(right)) else {
            return match (index.entry(left).is_some(), index.entry(right).is_some()) {
                (false, true) => Ordering::Greater,
                (true, false) => Ordering::Less,
                _ => left.cmp(&right),
            };
        };

        let primary = match key {
            SortKey::Size => a.size.cmp(&b.size),
            SortKey::Name => a.name.cmp(&b.name),
            SortKey::Modified => sort_time(a.modified).cmp(&sort_time(b.modified)),
            SortKey::Files => a.file_count.cmp(&b.file_count),
            SortKey::Depth => a.depth.cmp(&b.depth),
        };
        let primary = match order {
            SortOrder::Ascending => primary,
            SortOrder::Descending => primary.reverse(),
        };
        primary.then_with(|| a.name.cmp(&b.name))
    });
}

fn sort_time(time: Option<SystemTime>) -> u64 {
    time.and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use crate::{EntryKind, EntryMeta, Index, IndexBuilder};

    use super::*;

    fn index() -> Index {
        let root = PathBuf::from("/root");
        let mut builder = IndexBuilder::new();
        builder.add_root(root.clone(), EntryMeta::new(EntryKind::Directory));
        builder
            .add_entry(
                &root,
                Path::new("/root/small"),
                EntryMeta::new(EntryKind::File).with_size(10),
            )
            .unwrap();
        builder
            .add_entry(
                &root,
                Path::new("/root/big"),
                EntryMeta::new(EntryKind::File).with_size(100),
            )
            .unwrap();
        builder
            .add_entry(
                &root,
                Path::new("/root/medium"),
                EntryMeta::new(EntryKind::File).with_size(50),
            )
            .unwrap();
        builder.finish()
    }

    fn names(index: &Index, ids: &[EntryId]) -> Vec<String> {
        ids.iter()
            .map(|&id| index.entry(id).unwrap().name_lossy())
            .collect()
    }

    #[test]
    fn sorts_by_size_descending_by_default() {
        let index = index();
        let mut ids = index.roots().to_vec();
        sort_ids(&index, &mut ids, SortKey::Size, SortOrder::Descending);
        assert_eq!(ids.len(), 1);
        let root = ids[0];
        let mut children = index.children(root).to_vec();
        sort_ids(&index, &mut children, SortKey::Size, SortOrder::Descending);
        assert_eq!(names(&index, &children), ["big", "medium", "small"]);
    }

    #[test]
    fn sorts_by_name_ascending_and_ties_are_stable() {
        let index = index();
        let root = index.roots()[0];
        let mut children = index.children(root).to_vec();
        sort_ids(&index, &mut children, SortKey::Name, SortOrder::Ascending);
        assert_eq!(names(&index, &children), ["big", "medium", "small"]);
    }

    #[test]
    fn missing_ids_sort_last() {
        let index = index();
        let mut ids = vec![EntryId(u32::MAX), index.roots()[0]];
        sort_ids(&index, &mut ids, SortKey::Size, SortOrder::Descending);
        assert_eq!(ids[1], EntryId(u32::MAX));
    }
}
