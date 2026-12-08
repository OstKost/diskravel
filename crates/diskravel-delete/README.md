# diskravel-delete

Safe, auditable deletion for Diskravel (tasks 08 and 09).

The crate turns a set of paths into a [`DeletePlan`], validates it against the
project safety gates, and only then moves or removes anything. Every operation
can be journaled as JSONL.

```rust
use diskravel_delete::{DeleteMode, DeletePlan, DeleteRequest, execute};

let plan = DeletePlan::build(["/home/me/Downloads/old.iso"], DeleteMode::Trash);
assert!(plan.executable);
assert!(plan.requires_confirmation);

// Preview: nothing is touched.
let preview = execute(&plan, &DeleteRequest { dry_run: true, ..Default::default() })?;
assert_eq!(preview.results[0].status, diskravel_delete::OutcomeStatus::WouldDelete);
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Gates

| Gate | Implementation |
|---|---|
| System-path blocklist | `/`, `/usr`, `/bin`, `/sbin`, `/etc`, `/proc`, `/sys`, `/dev`, `/boot`, `/System`, `C:\Windows`, `C:\Program Files`, drive roots; the parent is also canonicalised so a symlinked ancestor cannot bypass the list |
| Home protection | deleting the home directory itself is refused; its contents are allowed |
| Confirmation | every executable plan has `requires_confirmation = true`; the UI always asks |
| Phrase gate | permanent deletion of `>= 10 GiB` requires `delete permanently` |
| Dry run | `DeleteRequest::dry_run` returns `WouldDelete` results without I/O |
| Symlinks | inspected with `symlink_metadata` and removed as links, never followed |
| Journal | non-dry runs append a JSON line to `delete-journal.jsonl` (mode `0600` on Unix) |

Trash is the default and uses the [`trash`](https://crates.io/crates/trash)
crate (Recycle Bin on Windows, Trash on macOS, freedesktop trash on Linux).
Permanent deletion uses `remove_file` / `remove_dir_all` after re-checking the
gates.

## Journal location

`dirs::data_local_dir()/diskravel/delete-journal.jsonl`, overridable with
`--journal` (CLI) or the `journal` command argument (GUI). The TUI uses the
default location.

## Verification

```bash
cargo test -p diskravel-delete
cargo clippy -p diskravel-delete --all-targets -- -D warnings
```
