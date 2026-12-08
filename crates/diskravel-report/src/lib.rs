//! Report model and exporters for Diskravel.
//!
//! The report is built from an immutable [`diskravel_core::Index`] and can be
//! rendered as JSON (full tree), CSV (flat list for spreadsheets), Markdown or
//! HTML. Markdown and HTML embed a character-cell treemap, so the same report
//! works in a terminal, in CI logs and in a browser.
//!
//! ```no_run
//! use diskravel_core::Index;
//! use diskravel_report::{export, Format, Report, ReportOptions};
//!
//! # fn example(index: &Index) {
//! let report = Report::from_index(
//!     index,
//!     ReportOptions {
//!         source_paths: vec!["/home".into()],
//!         elapsed: std::time::Duration::from_secs(1),
//!         cancelled: false,
//!         top_files: 20,
//!         ..ReportOptions::default()
//!     },
//! );
//! let json = export(&report, Format::Json).unwrap();
//! # let _ = json;
//! # }
//! ```

mod export;
mod model;
pub mod treemap;

pub use export::{export, ExportError, Format};
pub use model::{
    human_bytes, FileRecord, IssueRecord, Kind, Report, ReportNode, ReportOptions, Totals,
};
pub use treemap::{render as render_treemap, TreemapItem};
