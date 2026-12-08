# diskravel-tui

Terminal interface on ratatui + crossterm (task 14).

```bash
diskravel-tui <PATH>
diskravel-tui <PATH> --plain --top 20   # CI / SSH / redirected stdout
```

## Layout

* **Left** — directory listing with size, kind and marks.
* **Center** — live size map (Unicode treemap, `--ascii` fallback).
* **Right** — metadata for the selected entry: size, apparent size, counts,
  depth, modification time, flags and issues.
* **Header/footer** — path, totals, sort/filter state and key hints.

## Hotkeys

| Key | Action |
|---|---|
| `j` / `↓`, `k` / `↑` | move |
| `g` / `G` | first / last |
| `Enter`, `→`, `l` | open directory |
| `Backspace`, `←`, `h` | parent directory |
| `s` | cycle sort: size, name, modified |
| `/` | filter the current directory (case-insensitive) |
| `Space` | mark an entry |
| `d` | move the selection or marks to the OS trash |
| `D` | delete permanently (extra confirmation) |
| `?` | help |
| `Esc` | cancel search / scan / delete |
| `q`, `Ctrl+C` | quit |

Deletion opens a plan overlay with the full path, size, file count, risk and
blocked targets. Press `y` to confirm, `x` for a dry run and `n`/`Esc` to
cancel. Permanent deletions over 10 GiB ask for the phrase
`delete permanently`. After a successful delete the TUI rescans the current
root automatically. Symlinks are removed without following them, and system
paths are refused.

## Non-interactive mode

`--plain` (also used automatically when stdout is not a terminal) scans, prints
totals and the top-N files, then exits. This keeps the TUI usable over SSH and in
CI without a TTY.

## Verification

```bash
cargo test -p diskravel-tui
cargo clippy -p diskravel-tui --all-targets -- -D warnings
```
