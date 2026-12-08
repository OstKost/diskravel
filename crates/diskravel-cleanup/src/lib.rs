//! Developer cleanup profiles and disk snapshots for Diskravel (Etap 5).
//!
//! The crate adds two read-only capabilities on top of [`diskravel_core::Index`]:
//!
//! * [`CleanupReport`] finds safely-regenerable artifacts (`node_modules`,
//!   `target`, `.next`, caches, old downloads, large media) and groups them in
//!   profiles. It never deletes anything; a candidate list can be handed to
//!   [`diskravel_delete`], which applies the usual gates.
//! * [`Snapshot`] serialises a scan tree to JSON and [`Snapshot::diff`] compares
//!   two snapshots, reporting added, removed, grown and shrunk entries.
//!
//! ```no_run
//! use diskravel_cleanup::{CleanupOptions, CleanupReport, Snapshot};
//! # fn example(index: &diskravel_core::Index, older: &Snapshot, newer: &Snapshot) {
//! let report = CleanupReport::from_index(
//!     index,
//!     Vec::<std::path::PathBuf>::new(),
//!     CleanupOptions::default(),
//! );
//! println!("{} candidates, {} bytes", report.totals.candidates, report.totals.size);
//!
//! let diff = older.diff(newer);
//! println!("disk changed by {} bytes", diff.delta_size);
//! # }
//! ```

mod profiles;
mod snapshot;

pub use profiles::{
    find_candidates, CleanupCandidate, CleanupOptions, CleanupReport, CleanupTotals, Profile, Rule,
    RULES,
};
pub use snapshot::{
    ChangeKind, DiffEntry, Snapshot, SnapshotDiff, SnapshotNode, SnapshotOptions, SnapshotTotals,
};
