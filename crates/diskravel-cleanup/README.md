# diskravel-cleanup

Profiles for regenerable developer artifacts and disk snapshots/diff (Etap 5).

```bash
cargo doc -p diskravel-cleanup --no-deps --open
```

## Cleanup profiles

`CleanupReport::from_index` walks an existing `diskravel_core::Index` and finds
candidates without extra filesystem traversal:

| Profile | Examples |
|---|---|
| `Developer` | `node_modules`, `target`, `.next`, `.nuxt`, `__pycache__`, `.venv`, `dist`, `build`, `Pods`, `DerivedData` |
| `Downloads` | `.zip`, `.tar.gz`, `.dmg`, `.pkg`, `.msi`, `.iso`, `.img`, `.part`, `.torrent` |
| `Media` | `.mp4`, `.mkv`, `.mov`, `.flac`, `.wav`, `.psd`, camera raw |
| `SystemSafe` | `Caches`, `Logs`, `CrashReporter`, `DiagnosticReports`, `tmp`, trash, `.log`/`.dmp` |

Rules are in the public `RULES` constant. A matched directory is reported as
one unit; discovery does not descend into it, so nested build outputs do not
duplicate bytes. Every candidate is checked with
`diskravel_delete::protected_reason`; protected paths are reported but excluded
from `deletable_paths()` and `cleanable_size`.

```rust
use diskravel_cleanup::{CleanupOptions, CleanupReport, Profile};

let report = CleanupReport::from_index(
    &index,
    ["/home/me/Projects"],
    CleanupOptions {
        profiles: Some(vec![Profile::Developer]),
        min_size: 100 * 1024 * 1024,
        older_than_days: None,
        include_protected: true,
    },
);
println!("{} bytes cleanable", report.totals.cleanable_size);
```

The crate never deletes. Pass `report.deletable_paths()` to
`diskravel_delete::DeletePlan` to get the usual gates, confirmation and journal.

## Snapshots

```rust
use diskravel_cleanup::{Snapshot, SnapshotOptions};

let before = Snapshot::from_index(&before_index, ["/home/me"], SnapshotOptions::default());
let after = Snapshot::from_index(&after_index, ["/home/me"], SnapshotOptions::default());
let diff = before.diff(&after);

for entry in &diff.entries {
    println!("{:?} {:+} {}", entry.change, entry.delta_size, entry.path);
}
```

Snapshots are pretty JSON with `tool`, `version`, `created_at_unix`,
`source_paths`, `options`, `totals` and `roots[].nodes[]`. Paths inside a root
are relative and `/`-separated, so diff keys are stable across mounts of the
same path. `SnapshotOptions { include_files: false }` stores directories only.

Diff behaviour:

- added/removed directories are shown once, with their full size;
- grown/shrunk directories are hidden because their files explain the change;
- a node whose type changed is `replaced`;
- entries are sorted by absolute size delta.

## CLI

```bash
diskravel cleanup ~/Projects --profile developer
diskravel cleanup ~/Projects --profile downloads --min-size 104857600 --json
diskravel cleanup ~/Projects --delete --yes
diskravel snapshot save ~/Projects -o before.json
diskravel snapshot save ~/Projects -o after.json
diskravel snapshot diff before.json after.json --min-delta 1048576
```

See [`docs/API.md`](../../docs/API.md) for JSON schemas and
[`docs/FAQ.md`](../../docs/FAQ.md) for troubleshooting.
