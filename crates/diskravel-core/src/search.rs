//! Live name search over an in-memory index (task 06).
//!
//! The search is an on-demand substring scan: it needs no extra index, handles
//! Unicode through `to_lowercase`, and is fast enough for interactive use on
//! millions of entries. Case sensitivity is configurable; regular expressions
//! are intentionally not part of the MVP.

use crate::{EntryId, EntryKind, Index};

/// Search configuration.
#[derive(Clone, Debug)]
pub struct SearchOptions {
    /// Match case exactly. Off by default.
    pub case_sensitive: bool,
    /// Also match against the full path instead of only the entry name.
    pub include_path: bool,
    /// Restrict results to one kind.
    pub kind: Option<EntryKind>,
    /// Maximum number of hits; `0` means unlimited.
    pub limit: usize,
}

impl Default for SearchOptions {
    fn default() -> Self {
        Self {
            case_sensitive: false,
            include_path: false,
            kind: None,
            limit: 100,
        }
    }
}

/// One search result.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SearchHit {
    pub id: EntryId,
    pub name: String,
    pub path: String,
    pub kind: EntryKind,
    pub size: u64,
    pub files: u64,
}

impl SearchHit {
    pub const fn is_dir(&self) -> bool {
        self.kind.is_dir()
    }
}

/// Returns entries whose name (or path) contains `query`.
///
/// Results are ordered by size, largest first, then by path for determinism.
pub fn search(index: &Index, query: &str, options: &SearchOptions) -> Vec<SearchHit> {
    if query.is_empty() {
        return Vec::new();
    }
    let needle = if options.case_sensitive {
        query.to_string()
    } else {
        query.to_lowercase()
    };

    let mut hits: Vec<SearchHit> = index
        .iter()
        .filter(|(_, entry)| options.kind.is_none_or(|kind| entry.kind == kind))
        .filter_map(|(id, entry)| {
            let name = entry.name_lossy();
            let haystack = if options.include_path {
                index.path_of(id)?.to_string_lossy().into_owned()
            } else {
                name.clone()
            };
            let haystack = if options.case_sensitive {
                haystack
            } else {
                haystack.to_lowercase()
            };
            if !haystack.contains(&needle) {
                return None;
            }
            Some(SearchHit {
                id,
                name,
                path: index
                    .path_of(id)
                    .map(|path| path.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                kind: entry.kind,
                size: entry.size,
                files: entry.file_count,
            })
        })
        .collect();

    hits.sort_unstable_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
    if options.limit > 0 {
        hits.truncate(options.limit);
    }
    hits
}

/// Returns true when `name` contains `query` under the configured case rule.
pub fn name_matches(name: &str, query: &str, case_sensitive: bool) -> bool {
    if query.is_empty() {
        return true;
    }
    if case_sensitive {
        name.contains(query)
    } else {
        name.to_lowercase().contains(&query.to_lowercase())
    }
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
                Path::new("/root/Report.JSON"),
                EntryMeta::new(EntryKind::File).with_size(300),
            )
            .unwrap();
        builder
            .add_entry(
                &root,
                Path::new("/root/report.md"),
                EntryMeta::new(EntryKind::File).with_size(100),
            )
            .unwrap();
        builder
            .add_entry(
                &root,
                Path::new("/root/media"),
                EntryMeta::new(EntryKind::Directory),
            )
            .unwrap();
        builder.finish()
    }

    #[test]
    fn search_is_case_insensitive_by_default() {
        let hits = search(&index(), "report", &SearchOptions::default());
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].name, "Report.JSON");
    }

    #[test]
    fn case_sensitive_search_narrows_results() {
        let options = SearchOptions {
            case_sensitive: true,
            ..SearchOptions::default()
        };
        let hits = search(&index(), "report", &options);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "report.md");
    }

    #[test]
    fn kind_filter_only_returns_directories() {
        let options = SearchOptions {
            kind: Some(EntryKind::Directory),
            ..SearchOptions::default()
        };
        let hits = search(&index(), "media", &options);
        assert_eq!(hits.len(), 1);
        assert!(hits[0].is_dir());
    }

    #[test]
    fn limit_and_empty_query_are_respected() {
        let options = SearchOptions {
            limit: 1,
            ..SearchOptions::default()
        };
        assert_eq!(search(&index(), "report", &options).len(), 1);
        assert!(search(&index(), "", &SearchOptions::default()).is_empty());
    }

    #[test]
    fn name_matches_handles_case_and_empty_query() {
        assert!(name_matches("Report", "repo", false));
        assert!(!name_matches("Report", "repo", true));
        assert!(name_matches("Report", "", true));
    }
}
