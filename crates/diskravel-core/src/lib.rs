//! Core data model and in-memory index for Diskravel.
//!
//! The index is an arena-backed tree. Every scan root is a node with depth `0`;
//! its children are the entries directly inside it. Directories are aggregated
//! bottom-up after the scan:
//!
//! * [`Entry::size`] — disk usage that counts hard-linked files once;
//! * [`Entry::apparent_size`] — sum of the logical file sizes (hard links may
//!   be counted more than once);
//! * [`Entry::file_count`] and [`Entry::dir_count`] — number of files and
//!   directories in the subtree;
//! * [`Entry::depth`] — nesting depth relative to the scan root.
//!
//! Keeping the model free from platform and async code makes it usable by the
//! scanner, the TUI, the GUI and report generation alike.

mod index;
mod search;
mod sort;

pub use index::{
    Entry, EntryId, EntryKind, EntryMeta, FileId, Index, IndexBuilder, ScanIssue, ScanIssueKind,
};
pub use search::{name_matches, search, SearchHit, SearchOptions};
pub use sort::{sort_ids, SortKey, SortOrder};
