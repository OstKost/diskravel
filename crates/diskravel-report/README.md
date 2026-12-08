# diskravel-report

Report model and exporters for Diskravel (stage 2, tasks 12 and 13).

```rust
use diskravel_report::{export, Format, Report, ReportOptions};

let report = Report::from_index(
    &index,
    ReportOptions {
        source_paths: vec!["/home".into()],
        elapsed,
        cancelled: false,
        top_files: 20,
    },
);

let json = export(&report, Format::Json)?;
let csv = export(&report, Format::Csv)?;
let markdown = export(&report, Format::Markdown)?;
let html = export(&report, Format::Html)?;
```

## What is implemented

| Requirement | Where |
|---|---|
| JSON: full tree + totals + top-N + issues | `src/model.rs`, `src/export.rs` |
| CSV: flat list with hierarchy and metadata | `src/export.rs` |
| Markdown/HTML: summary, top files, size map | `src/export.rs` |
| ASCII/Unicode treemap | `src/treemap.rs` |
| Binary byte formatting | `src/model.rs` |

The treemap splits rectangles at the weighted median along the longer side, so
tile areas are proportional to sizes. Markdown and HTML embed the same map, and
the TUI renders it live for the current directory.

## Verification

```bash
cargo test -p diskravel-report
cargo clippy -p diskravel-report --all-targets -- -D warnings
```
