# diskravel-gui

Desktop interface for Diskravel (tasks 03–07), built with Tauri 2 and a plain
HTML/CSS/Canvas frontend.

```bash
cargo run -p diskravel-gui
```

The webview assets live in `dist/`; there is no Node bundler to install. All
filesystem work happens in Rust commands, the frontend only renders the scanned
tree.

## Screens

* **Start** — path input, quick targets (Home, Downloads, Documents, Desktop,
  Projects, Library caches), recent scans from `localStorage`, scan options
  (follow symlinks, cross-fs, hidden files, max depth, workers).
* **Scanning** — live progress events from the scanner, current path, files,
  bytes, speed, issues and a cancel button.
* **Browser** — three panes:
  * left: search, filters and the directory listing;
  * center: Canvas treemap with squarified proportions, zoom (wheel), pan
    (drag), fit, tooltips and double-click navigation;
  * right: metadata for the selected entry, delete actions and report export.

## Task mapping

| Task | Where |
|---|---|
| 03 treemap | `dist/main.js` (`partition`, `drawTreemap`), zoom/pan, tooltip, colors |
| 04 navigation | breadcrumb, up button, `Enter`/`Backspace`, path history |
| 05 sorting | sort selector (size/name/modified/files/depth) and direction toggle |
| 06 search | live name filter + whole-tree search with case sensitivity |
| 07 filters | kind, min size, extension, hidden and symlink filters |
| themes | CSS variables + `Theme` button, persisted in `localStorage` |
| 19 localization | `dist/locales/{en,ru}.json`, RU/EN button, `localStorage` key `diskravel-lang` |

The UI is fully localized in English and Russian. Static strings use
`data-i18n*` attributes; dynamically created text goes through `t(key, vars)`.
`setLanguage` loads both files, updates `<html lang>`, the document title
attributes and re-renders the current screen. The language defaults to the
system locale and can be switched with the **RU/EN** button.

Deletion uses `diskravel-delete`: the modal shows the plan, risk, blocked
targets, dry-run result and the typed phrase when a large permanent deletion
requires it. Reports can be exported as JSON, CSV, Markdown or HTML.

## Keyboard

`j`/`k` or arrows move, `Enter` opens, `Backspace` goes up, `s`/`S` sort,
`/` focuses search, `Space` marks, `d` trashes, `D` deletes permanently,
`x` dry-runs in the modal, `e` exports JSON, `t` toggles the theme, `0` resets
zoom and `?` shows all shortcuts.

## Backend commands

| Command | Purpose |
|---|---|
| `scan` | scan a path, emit `scan-progress`, return a full JSON report |
| `cancel_scan` | cancel the running scan |
| `preview_delete` | build a `DeletePlan` without touching the filesystem |
| `delete` | execute or dry-run a deletion |
| `export_report` / `save_report` | render or write JSON/CSV/Markdown/HTML |
| `initial_state` | home, cwd, quick paths and journal location |

## Linux build dependencies

Tauri needs WebKitGTK:

```bash
sudo apt-get install libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf
```

## Verification

```bash
cargo build -p diskravel-gui
cargo clippy -p diskravel-gui --all-targets -- -D warnings
node --check dist/main.js
```
