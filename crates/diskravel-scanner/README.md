# diskravel-scanner

Parallel, cancellable filesystem scanner for Diskravel (Etap 1: tasks 01, 02,
10, 11, 15).

```rust
use diskravel_scanner::{scan_path, ScanOptions};

# async fn run() {
let result = scan_path("/home", ScanOptions::default()).await;
println!("{} bytes in {} files", result.index.total_size(), result.index.total_files());
# }
```

## What is implemented

| Requirement | Where |
|---|---|
| Parallel directory traversal | `src/walk.rs` (blocking `read_dir` per directory, bounded by `ScanOptions::workers`) |
| Sizes, file counts, depth, hard links | `crates/diskravel-core/src/index.rs` |
| Cancellation with partial results | `ScanSession::cancel`, `CancellationToken` checks per entry |
| Progress: files, path, speed, ETA | `src/progress.rs`, `watch` channel |
| Platform adapters | `crates/diskravel-fs/src/platform.rs` (Unix, Windows, long paths, reparse points, xattrs) |

## API

```rust
// One-shot scan
let result = scan_path(path, ScanOptions::default()).await;

// Live UI: progress + stop button
let session = spawn_scan(paths, options);
let progress = session.progress();
session.cancel();
let partial = session.wait().await;
```

`ScanResult` contains:

* `index` — arena-backed tree with `size`, `apparent_size`, `file_count`,
  `dir_count`, `depth`, per-entry issues and skipped flags;
* `cancelled` — `true` when the caller stopped the scan;
* `elapsed` and `progress` — final snapshot.

## Semantics

* **Hard links** are globally deduplicated for `size` (first entry wins,
  subsequent ones have `hard_link_duplicate = true` and `size = 0`).
  `apparent_size` keeps the logical sum.
* **Symlinks/reparse points** are not followed by default; they are leaves with
  size `0`. With `follow_symlinks`, directory identities are tracked globally
  and cycles are reported as `LoopDetected`.
* **Multiple roots** are made absolute; exact duplicates are removed. A nested
  root is merged into its parent only when the parent walk covers it (same
  filesystem unless `cross_filesystems`, no non-followed symlinked components,
  within `max_depth`); otherwise it is scanned as a separate root.
* **Cross-filesystem mounts** are skipped by default and marked
  `CrossFilesystem`; set `cross_filesystems = true` to descend.
* **Access errors, broken links and vanishing files** never abort the scan.
  They are counted in progress and attached to the affected entry
  (up to `max_issues` stored messages).
* **Cancellation** is checked for every directory entry and returns within one
  entry of the request, preserving everything collected so far.
* **Progress** is published every 50 ms by default. `eta`/`fraction` are
  available when the caller supplies `total_bytes` (the total is unknown for a
  directory scan otherwise).

## Demo

```bash
cargo run -p diskravel-scanner --example scan -- ~/Projects
cargo run -p diskravel-scanner --example scan -- / --follow --no-hidden
cargo run -p diskravel-scanner --example cancel -- ~/Projects --delay-ms 100
```

The cancel demo prints the latency between the stop request and the returned
partial index; on local SSDs it is a few milliseconds.

## Verification

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Tests cover nested trees, multiple/overlapping roots, hard links, symlinks and
cycles, hidden entries, permission denial, invalid roots, depth limits,
cancellation and final progress/ETA.

## Notes

* The scanner uses `spawn_blocking` per directory, not per file, so metadata
  syscalls dominate and the overhead stays low on large trees.
* Index memory is one arena entry per filesystem entry plus directory children
  vectors and path-to-id for directories during collection. The temporary map is
  dropped in `IndexBuilder::finish`.
* NTFS MFT fast mode is a post-MVP optimisation; the current path is
  cross-platform `readdir` + `stat`.
* On Linux, SELinux/AppArmor denials surface as `EACCES` and become
  `PermissionDenied` issues; the scanner does not read policy labels.
* Extended attributes are exposed by `diskravel-fs` for future cleanup rules
  (quarantine flags, cloud placeholders) but are not read during a scan.
