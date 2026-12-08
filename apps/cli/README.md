# diskravel-cli

The `diskravel` command-line interface (task 13).

```bash
diskravel scan <PATH>... [--top N] [--format json|csv|markdown|html]
diskravel top <PATH>... [-n N] [--json]
diskravel export <PATH>... [--format FMT] [-o FILE] [--top N] [--dry-run]
diskravel delete <PATH>... [--dry-run] [--permanent] [--yes] [--confirm PHRASE]
diskravel cleanup <PATH>... [--profile developer|downloads|media|system-safe|all]
                              [--min-size BYTES] [--older-than DAYS] [--json]
                              [--delete] [--permanent] [--yes]
diskravel snapshot save <PATH>... [-o FILE] [--dirs-only]
diskravel snapshot diff <BEFORE> <AFTER> [--json] [--limit N] [--min-delta BYTES]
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

## Cleanup

`cleanup` is a preview by default. It finds regenerable artifacts and never
touches the filesystem until `--delete` is passed:

```bash
diskravel cleanup ~/Projects --profile developer
diskravel cleanup ~/Projects --profile downloads --min-size 104857600 --json
diskravel cleanup ~/Projects --profile developer --delete --yes
diskravel cleanup ~/Projects --profile system-safe --older-than 30 --delete --permanent --yes
```

| Flag | Meaning |
|---|---|
| `--profile` | `developer` (default), `downloads`, `media`, `system-safe`, `all` |
| `--min-size BYTES` | ignore smaller candidates |
| `--older-than DAYS` | only entries not modified for N days |
| `--limit N` | rows in the human-readable preview |
| `--json` | print the cleanup report as JSON |
| `--delete` | move candidates to the trash after the preview |
| `--permanent` | requires `--delete`; permanent removal with the usual gates |
| `--yes`, `--confirm`, `--journal` | same semantics as `delete` |

Candidates protected by the system-path blocklist are shown but never deleted.

## Snapshots

```bash
diskravel snapshot save ~/Projects -o before.json
diskravel snapshot save ~/Projects -o after.json
diskravel snapshot diff before.json after.json
diskravel snapshot diff before.json after.json --json --min-delta 1048576
```

`save` prints JSON when `-o` is omitted. `--dirs-only` stores directories only.
`diff` lists added, removed, grown, shrunk and replaced entries, sorted by
absolute size delta. Added/removed directories are shown once; grown/shrunk
directories are hidden because their files explain the change.
