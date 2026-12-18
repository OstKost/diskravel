# diskravel-gui

Desktop interface for Diskravel (tasks 03–07 and 25–27), built with Tauri 2 and
a plain HTML/CSS/Canvas frontend.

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
  * left: search, filters, a `Folders` pill strip and the directory listing in
    **List** or **Grid** mode. Grid renders folder cards with a tab silhouette,
    per-category gradients and hover glow, file cards with an extension icon,
    size and date, plus mark badges; rendering is lazy in batches of 120 and
    scrolls smoothly for 1000+ entries;
  * center: **Mosaic / Folders / Radial / Dots** switch (`v`). **Mosaic** is the
    glass-treemap with 3 px gaps, rounded tinted tiles, pill labels, hover glow,
    zoom (wheel), pan (drag) and fit. **Folders** is a hybrid view: large folder
    cards with a tab, a proportional mini-treemap of their children and size /
    files / date metadata. **Radial** draws a sunburst whose wedges follow size
    and whose rings follow folder depth. **Dots** renders the same entries as a
    glowing dot-matrix filled ring by ring. All modes share selection, marks,
    double-click drill-down and breadcrumbs;
  * right: metadata for the selected entry, delete actions and report export.

## Design system

The whole UI is driven by CSS custom properties in `dist/style.css`:

* **Dark theme** — `glassmorphism`: translucent blurred cards, neon mint/cyan
  accents, ambient background orbs, gradient progress and glow shadows.
* **Light theme** — `neumorphism`: raised/inset panels, dark pill tabs with a
  coloured underglow, soft double shadows and a dark search field.
* **Components** — pill buttons, `role="group"` segmented tabs, round icon
  buttons, inset controls, stat cards and glass panels. Every colour, radius,
  shadow and glow is declared as `--token` in `:root` /
  `html[data-theme="light"]`; components never contain literals.
* **Canvas** — the Mosaic palette, tile surfaces, selected/marked strokes and
  radial grid are read from `--chart-*` / `--tile-*` / `--radial-*` tokens, so
  switching themes repaints without a reload.
* **Accessibility** — visible `:focus-visible` rings, 44 px minimum hit area on
  toolbar controls, WCAG AA body text in both themes and
  `prefers-reduced-motion` support.

`tests/design.rs` guards the token contract, forbids inline colour literals and
checks that the theme/language switches stay segmented buttons with
`aria-pressed`.

## Task mapping

| Task | Where |
|---|---|
| 03 treemap | `dist/main.js` (`partition`, `drawTreemap`), zoom/pan, tooltip, colors |
| 25 redesign | `dist/style.css` design tokens, glass/neumorphic surfaces, segmented tabs, `tests/design.rs` |
| 26 radial view | `dist/radial.js` (sunburst + dot-matrix math), `drawRadial`/`drawDots`, `v` shortcut, `tests/radial-layout.test.cjs` |
| 27 folder grid | `renderList`/`createCard`, `setLayout`, `.file-list.grid` tokens, lazy `appendGridBatch`, `tests/grid_view.rs` |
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
`/` focuses search, `Space` marks, `v` cycles Mosaic / Folders / Radial / Dots, `m`
switches List / Grid, `d` trashes, `D` deletes permanently, `x` dry-runs in the modal, `e` exports
JSON, `t` toggles the theme, `0` resets treemap zoom and `?` shows all
shortcuts.

## Backend commands

| Command | Purpose |
|---|---|
| `scan` | stream `scan-progress` and `scan-entries` for a scan ID, then return totals and stream status |
| `cancel_scan` | cancel the running scan |
| `list_scan_entries` | read a page of entries from the final index after an interrupted stream |
| `preview_delete` | preview deletion using entry IDs from the finished scan |
| `delete` | execute or dry-run deletion after resolving entry IDs to native filesystem paths |
| `export_report` / `save_report` | render or write JSON/CSV/Markdown/HTML |
| `initial_state` | home, cwd, quick paths and journal location |

## Linux build dependencies

Tauri needs WebKitGTK:

```bash
sudo apt-get install libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf
```

## Verification

```bash
cargo build --locked -p diskravel-gui
cargo clippy --locked -p diskravel-gui --all-targets -- -D warnings
cargo test --locked -p diskravel-gui
node --test apps/gui/tests/*.test.cjs
```
