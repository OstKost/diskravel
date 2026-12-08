# diskravel-cli

The `diskravel` command-line interface (task 13).

```bash
diskravel scan <PATH>... [--top N] [--format json|csv|markdown|html]
diskravel top <PATH>... [-n N] [--json]
diskravel export <PATH>... [--format FMT] [-o FILE] [--top N] [--dry-run]
diskravel delete <PATH>... [--dry-run] [--permanent] [--yes] [--confirm PHRASE]
```

Scanning flags on every command:

| Flag | Meaning |
|---|---|
| `--follow` | follow symlinks/reparse points (cycle-safe) |
| `--cross-fs` | descend into other filesystems |
| `--no-hidden` | skip dotfiles and Windows hidden entries |
| `--max-depth N` | stop at depth N (root is 0) |
| `--workers N` | directory reads in flight |
| `--total-bytes N` | known total, enables ETA |
| `--quiet` | no live progress on stderr |

`export` writes to stdout unless `-o/--output` is given. The format is inferred
from the extension (`.json`, `.csv`, `.md`, `.html`) when `--format` is omitted,
and defaults to JSON otherwise. `--dry-run` renders the report and prints its
size without writing a file.

Examples:

```bash
diskravel scan ~/Projects
diskravel top ~/Projects -n 10
diskravel export ~/Projects --format json > report.json
diskravel export ~/Projects -o report.md --dry-run

# Deletion: preview, then trash, then permanent
diskravel delete ~/Downloads/old.iso --dry-run
diskravel delete ~/Downloads/old.iso
diskravel delete ~/Downloads/old.iso --permanent --yes
```

## Deletion

`delete` always builds a plan from fresh metadata and prints path, size, file
count and risk before doing anything.

| Flag | Meaning |
|---|---|
| `--dry-run` | print the plan; nothing is moved or removed |
| `--permanent` | remove irreversibly instead of using the OS trash |
| `--yes` | skip the interactive `y/N` prompt (required when stdin is not a TTY) |
| `--confirm PHRASE` | typed phrase for permanent deletions `>= 10 GiB` (`delete permanently`) |
| `--journal FILE` | append the operation to FILE instead of the default journal |
| `--json` | print the plan/outcome as JSON |

System paths (`/`, `/usr`, `/etc`, `/System`, `C:\Windows`, …) and the home
directory itself are refused. Symlinks are removed without following them. The
exit code is non-zero when any target fails.

Progress is printed to stderr only when stderr is a terminal; Ctrl+C cancels the
scan and returns the partial result. The exit code is non-zero on I/O errors and
`2` on invalid arguments (clap).

## Verification

```bash
cargo test -p diskravel-cli
```
