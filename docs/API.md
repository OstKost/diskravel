# API и справочник Diskravel

Документ описывает три публичных контракта Diskravel:

1. Rust API библиотек (`diskravel-core`, `diskravel-scanner`, `diskravel-report`,
   `diskravel-delete`, `diskravel-cleanup`).
2. CLI и машинные форматы вывода (JSON), включая коды возврата.
3. Внутренний API desktop GUI (Tauri-команды) для разработчиков фронтенда.

Сгенерированная Rust-документация:

```bash
cargo doc --workspace --no-deps --open
```

Тот же шаг выполняется в CI. HTML-документация не публикуется на docs.rs, пока
проект не выпущен в crates.io; собирайте её локально.

## 1. Rust API

### 1.1. Карта крейтов

| Крейт | Назначение | Ключевые типы |
|---|---|---|
| `diskravel-core` | арена-индекс, размеры, сортировка, поиск | `Index`, `IndexBuilder`, `Entry`, `EntryId`, `SortKey`, `SearchOptions` |
| `diskravel-fs` | платформенные адаптеры ФС | `inspect`, `read_dir`, `metadata`, `FsEntryInfo` |
| `diskravel-scanner` | параллельный обход, прогресс, отмена | `ScanOptions`, `ScanSession`, `ScanResult`, `spawn_scan` |
| `diskravel-report` | модель отчёта и экспорт | `Report`, `ReportOptions`, `Format`, `export`, `human_bytes` |
| `diskravel-delete` | gates, trash/permanent, журнал | `DeletePlan`, `DeleteRequest`, `execute`, `protected_reason` |
| `diskravel-cleanup` | профили очистки и снапшоты | `CleanupReport`, `Profile`, `Snapshot`, `SnapshotDiff` |

### 1.2. Сканирование

```rust
use diskravel_scanner::{scan_path, ScanOptions};

# async fn example() {
let result = scan_path(
    "/home/me/Projects",
    ScanOptions {
        follow_symlinks: false,
        cross_filesystems: false,
        include_hidden: true,
        max_depth: None,
        workers: 0, // 0 = автоматически
        ..ScanOptions::default()
    },
)
.await;

println!(
    "{} files, {} bytes, cancelled={}",
    result.index.total_files(),
    result.index.total_size(),
    result.cancelled
);
# }
```

Для GUI и TUI используйте `spawn_scan`, чтобы получать прогресс и отменять
операцию:

```rust
use std::path::PathBuf;
use diskravel_scanner::{spawn_scan, ScanOptions};

# async fn example() {
let session = spawn_scan([PathBuf::from("/home/me")], ScanOptions::default());
let cancel = session.cancel_token();

// Прогресс можно опрашивать или ждать через watch-канал.
let snapshot = session.snapshot();
println!("{} files, {} bytes", snapshot.files_scanned, snapshot.bytes_scanned);

// Отмена возвращает частичный индекс.
cancel.cancel();
let result = session.wait().await;
# }
```

`ScanOptions::default()`:

| Поле | По умолчанию | Смысл |
|---|---|---|
| `follow_symlinks` | `false` | разыменовывать symlink/reparse points |
| `cross_filesystems` | `false` | заходить на другие ФС |
| `max_depth` | `None` | без ограничения; корень — глубина 0 |
| `include_hidden` | `true` | включать dotfiles |
| `workers` | auto | одновременно читаемых каталогов |
| `event_buffer` | 8192 | очередь событий воркеров |
| `max_issues` | 1000 | сколько сообщений проблем хранить |
| `progress_interval` | 50 мс | частота публикации прогресса |
| `total_bytes` | `None` | для доли и ETA |
| `dedupe_hard_links` | `true` | учитывать inode один раз |
| `dedupe_roots` | `true` | убирать вложенные корни |

`ScanResult` содержит `index`, `cancelled`, `elapsed` и финальный
`ProgressSnapshot`. `ScanSession` отменяет скан при `Drop`, если `wait()` не был
вызван.

### 1.3. Индекс

```rust
use diskravel_core::{EntryKind, EntryMeta, IndexBuilder};
use std::path::{Path, PathBuf};

let root = PathBuf::from("/tmp/demo");
let mut builder = IndexBuilder::new();
builder.add_root(root.clone(), EntryMeta::new(EntryKind::Directory));
builder
    .add_entry(
        &root,
        Path::new("/tmp/demo/file.bin"),
        EntryMeta::new(EntryKind::File).with_size(4096),
    )
    .unwrap();
let index = builder.finish();

assert_eq!(index.total_size(), 4096);
assert_eq!(index.total_files(), 1);
```

Основные методы `Index`:

| Метод | Возвращает |
|---|---|
| `roots()` | идентификаторы корней |
| `entry(id)` / `children(id)` | узел и его прямые дети |
| `path_of(id)` | абсолютный `PathBuf` |
| `iter()` | обход всех записей |
| `total_size()` / `total_apparent_size()` | байты на диске / логические байты |
| `total_files()` / `total_dirs()` / `max_depth()` | агрегаты |
| `issue_count()` / `skipped_count()` | проблемы и остановленный обход |

`Entry::size` считает жёсткие ссылки один раз; `Entry::apparent_size` — каждую
ссылочную запись. Symlink по умолчанию имеет размер 0 и не разыменовывается.

### 1.4. Отчёты

```rust
use std::time::Duration;
use diskravel_report::{export, Format, Report, ReportOptions};

# fn example(index: &diskravel_core::Index) -> anyhow::Result<()> {
let report = Report::from_index(
    index,
    ReportOptions {
        source_paths: vec!["/home/me".into()],
        elapsed: Duration::from_secs(2),
        cancelled: false,
        top_files: 20,
    },
);
let json = export(&report, Format::Json)?;
let html = export(&report, Format::Html)?;
# let _ = (json, html);
# Ok(())
# }
```

`Format::{Json, Csv, Markdown, Html}`; `Format::from_path` угадывает формат по
расширению, `Format::extension` возвращает рекомендуемое расширение.
`Report::walk()` обходит дерево, `Report::treemap_items()` возвращает
`(label, bytes)` для character-cell treemap.

### 1.5. Безопасное удаление

```rust
use diskravel_delete::{execute, DeleteMode, DeletePlan, DeleteRequest};

# fn example() -> anyhow::Result<()> {
let plan = DeletePlan::build(["/home/me/Downloads/old.iso"], DeleteMode::Trash);
println!(
    "{} targets, {} bytes, blocked={}",
    plan.targets.len(),
    plan.total_size,
    plan.blocked
);

let outcome = execute(
    &plan,
    &DeleteRequest {
        dry_run: true, // ничего не меняет
        confirmation: None,
        journal: None,
    },
)?;
# let _ = outcome;
# Ok(())
# }
```

Gates:

| Gate | Поведение |
|---|---|
| path validation | блокирует `/`, `/usr`, `/etc`, `/System`, `C:\Windows`, `C:\Program Files`, домашний каталог целиком и др. |
| confirmation | `plan.requires_confirmation`; интерактивный вызов обязан подтвердить |
| phrase gate | permanent ≥ 10 GiB требует `delete permanently` |
| dry run | `DeleteRequest { dry_run: true, .. }` не трогает ФС |

`execute` пишет JSONL-журнал для не-dry-run операций. Путь по умолчанию:
`dirs::data_local_dir()/diskravel/delete-journal.jsonl`; переопределяется через
`DeleteRequest::journal` или `--journal`.

Публичные помощники: `protected_reason(path)`, `DeletePlan::phrase_for`,
`DeletePlan::validate_confirmation`, `DeleteOutcome::{deleted, failures,
freed_bytes}`.

### 1.6. Профили очистки

```rust
use diskravel_cleanup::{CleanupOptions, CleanupReport, Profile};

# fn example(index: &diskravel_core::Index) {
let report = CleanupReport::from_index(
    index,
    ["/home/me/Projects"],
    CleanupOptions {
        profiles: Some(vec![Profile::Developer]),
        min_size: 100 * 1024 * 1024,
        older_than_days: Some(30),
        include_protected: true,
    },
);

for candidate in &report.candidates {
    println!(
        "{}  {}  {}",
        candidate.size,
        candidate.rule_id,
        candidate.path
    );
}
let deletable = report.deletable_paths();
# let _ = deletable;
# }
```

`Profile`:

| Значение | Что ищет |
|---|---|
| `Developer` | `node_modules`, `target`, `.next`, `.nuxt`, `__pycache__`, `.venv`, `dist`, `build`, `Pods`, … |
| `Downloads` | архивы, установщики, ISO/IMG, недокачанные файлы |
| `Media` | крупные видео, аудио, PSD и camera raw |
| `SystemSafe` | кэши приложений, логи, crash reports, temp/trash |

`CleanupReport::deletable_paths()` исключает кандидатов, заблокированных
`diskravel_delete::protected_reason`. `CleanupReport::totals.cleanable_size`
не включает защищённые пути.

Правила — публичная константа `diskravel_cleanup::RULES`; порядок стабилен,
первое совпадение выигрывает. Совпадение по каталогу прекращает спуск, чтобы
вложенные `target`/`node_modules` не дублировали те же байты.

### 1.7. Снапшоты

```rust
use diskravel_cleanup::{Snapshot, SnapshotOptions};

# fn example(before_index: &diskravel_core::Index, after_index: &diskravel_core::Index) {
let before = Snapshot::from_index(before_index, ["/home/me"], SnapshotOptions::default());
let after = Snapshot::from_index(after_index, ["/home/me"], SnapshotOptions::default());
let diff = before.diff(&after);

for entry in &diff.entries {
    println!("{:?} {:?} {}", entry.change, entry.delta_size, entry.path);
}
# }
```

Снапшот — JSON с полями `tool`, `version`, `created_at_unix`, `source_paths`,
`options`, `totals` и `roots[].nodes[]`. Пути внутри корня относительные и
разделены `/`. `SnapshotOptions { include_files: false }` сохраняет только
каталоги (меньше файл, нет diff по отдельным файлам).

`SnapshotDiff`:

| Поле | Смысл |
|---|---|
| `before` / `after` | итоговые `SnapshotTotals` |
| `delta_size`, `delta_files` | изменение общих счётчиков |
| `added`, `removed`, `grew`, `shrunk`, `replaced` | число изменений |
| `added_size`, `removed_size`, `growth`, `shrink` | байты по категориям |
| `entries[]` | изменения, отсортированные по модулю `delta_size` |

Правила дедупликации diff:

- добавленный/удалённый каталог показывается один раз, без дочерних файлов;
- каталоги, которые только выросли/уменьшились из-за файлов, скрываются;
- при смене типа узла используется `replaced`.

## 2. CLI

Общий вид:

```text
diskravel <COMMAND> [OPTIONS]

Commands:
  scan       просканировать пути и вывести сводку
  top        показать крупнейшие файлы
  export     экспортировать отчёт (JSON/CSV/Markdown/HTML)
  delete     удалить пути через корзину или безвозвратно
  cleanup    найти артефакты разработчика, загрузки, медиа и кэши
  snapshot   сохранить снапшот или сравнить два снапшота
```

Общие флаги сканирования (`scan`, `top`, `export`, `cleanup`, `snapshot save`):

| Флаг | Значение |
|---|---|
| `--follow` | разыменовывать symlink/reparse points |
| `--cross-fs` | заходить на другие файловые системы |
| `--no-hidden` | пропускать скрытые файлы |
| `--max-depth N` | ограничить глубину (корень = 0) |
| `--workers N` | параллельных чтений каталогов (0 = auto) |
| `--total-bytes N` | известный объём для ETA |
| `--quiet` | без живого прогресса в stderr |

### 2.1. `scan`

```bash
diskravel scan <PATH>... [-n N] [--format json|csv|markdown|html]
```

`-n/--top` — сколько крупнейших файлов показать (по умолчанию 20).
`--format` печатает полный отчёт вместо человекочитаемой сводки.

### 2.2. `top`

```bash
diskravel top <PATH>... [-n N] [--json]
```

### 2.3. `export`

```bash
diskravel export <PATH>... [-f FMT] [-o FILE] [-n N] [--dry-run]
```

Формат определяется по расширению `-o`, иначе `--format`, иначе JSON.
`--dry-run` рендерит отчёт и печатает размер, но не пишет файл.

### 2.4. `delete`

```bash
diskravel delete <PATH>... [--dry-run] [--permanent] [--yes]
                             [--confirm PHRASE] [--journal FILE] [--json]
```

| Флаг | Значение |
|---|---|
| `--dry-run` | показать план, ничего не менять |
| `--permanent` | удалить безвозвратно вместо корзины |
| `--yes` | пропустить интерактивный `y/N` |
| `--confirm PHRASE` | фраза для permanent ≥ 10 GiB (`delete permanently`) |
| `--journal FILE` | свой JSONL-журнал |
| `--json` | план/результат в JSON |

### 2.5. `cleanup`

```bash
diskravel cleanup <PATH>... [--profile PROFILE] [--min-size BYTES]
                            [--older-than DAYS] [--limit N] [--json]
                            [--delete] [--permanent] [--yes]
                            [--confirm PHRASE] [--journal FILE]
```

| Флаг | Значение |
|---|---|
| `--profile` | `developer` (по умолчанию), `downloads`, `media`, `system-safe`, `all` |
| `--min-size BYTES` | игнорировать кандидатов меньше N байт |
| `--older-than DAYS` | только не изменявшиеся N дней |
| `--limit N` | строк в человекочитаемом preview (по умолчанию 50) |
| `--json` | отчёт в JSON |
| `--delete` | после preview отправить кандидатов в корзину |
| `--permanent` | требуется вместе с `--delete`; безвозвратное удаление |
| `--yes`, `--confirm`, `--journal` | как у `delete` |

Без `--delete` команда только показывает кандидатов. JSON-отчёт всегда
содержит защищённые пути; `deletable_paths()` и `--delete` их не трогают.

### 2.6. `snapshot`

```bash
diskravel snapshot save <PATH>... [-o FILE] [--dirs-only]
diskravel snapshot diff <BEFORE> <AFTER> [--json] [--limit N] [--min-delta BYTES]
```

`save` без `-o` печатает JSON в stdout. `--dirs-only` не сохраняет файлы и
symlink. `diff` в человекочитаемом режиме показывает top-N изменений по модулю
`delta_size`; `--min-delta` скрывает мелкие изменения, `--json` печатает полный
`SnapshotDiff`.

### 2.7. Коды возврата

| Код | Значение |
|---|---|
| `0` | успех |
| `1` | ошибка выполнения, отказ safety-gate, частичный сбой удаления |
| `2` | ошибка использования CLI (clap): неизвестная команда/флаг/формат |

Прогресс и предупреждения пишутся в `stderr`, машинный вывод — в `stdout`.

## 3. Машинные форматы

### 3.1. Отчёт (`export --format json`, `scan --format json`)

```json
{
  "tool": "diskravel",
  "version": "1.0.0",
  "generated_at_unix": 1790000000,
  "source_paths": ["/home/me/Projects"],
  "elapsed_ms": 840,
  "cancelled": false,
  "totals": {
    "size": 15235809280,
    "apparent_size": 15679625216,
    "files": 412338,
    "dirs": 28714,
    "max_depth": 14,
    "issues": 3,
    "skipped": 1
  },
  "issues": [
    { "path": "/home/me/Projects/secret", "kind": "permission_denied", "message": "..." }
  ],
  "top_files": [
    { "path": "/home/me/Projects/game/pack.bin", "size": 2576980377, "apparent_size": 2576980377, "modified_unix": 1780000000 }
  ],
  "roots": [
    {
      "name": "Projects",
      "path": "/home/me/Projects",
      "kind": "directory",
      "size": 15235809280,
      "apparent_size": 15679625216,
      "files": 412338,
      "dirs": 28714,
      "depth": 0,
      "modified_unix": 1780000000,
      "hidden": false,
      "symlink": false,
      "skipped": false,
      "hard_link_duplicate": false,
      "children": []
    }
  ]
}
```

`kind` в дереве: `file`, `directory`, `symlink`, `other`. `totals.size` — байты
на диске с дедупликацией жёстких ссылок; `apparent_size` — логическая сумма.

### 3.2. План и результат удаления

```json
{
  "mode": "trash",
  "targets": [
    {
      "path": "/home/me/Downloads/old.iso",
      "kind": "file",
      "size": 4294967296,
      "files": 1,
      "dirs": 0,
      "risk": "low",
      "blocked": null,
      "warnings": []
    }
  ],
  "total_size": 4294967296,
  "total_files": 1,
  "total_dirs": 0,
  "executable": true,
  "requires_confirmation": true,
  "requires_phrase": false,
  "phrase": null,
  "blocked": 0
}
```

Результат (`--json` у `delete`/`cleanup --delete`):

```json
{
  "mode": "trash",
  "dry_run": false,
  "total_size": 4294967296,
  "results": [
    {
      "path": "/home/me/Downloads/old.iso",
      "status": "trashed",
      "size": 4294967296,
      "message": null
    }
  ],
  "journal_path": "/home/me/.local/share/diskravel/delete-journal.jsonl",
  "journal_error": null
}
```

`status`: `trashed`, `deleted`, `would_delete`, `blocked`, `failed`.
`risk`: `low`, `medium`, `high`, `critical`.

### 3.3. Отчёт очистки

```json
{
  "tool": "diskravel",
  "version": "1.0.0",
  "generated_at_unix": 1790000000,
  "source_paths": ["/home/me/Projects"],
  "profiles": ["developer"],
  "min_size": 0,
  "older_than_days": null,
  "totals": {
    "candidates": 2,
    "size": 782336,
    "cleanable_size": 782336,
    "files": 2,
    "dirs": 2,
    "protected": 0,
    "protected_size": 0
  },
  "candidates": [
    {
      "path": "/home/me/Projects/target",
      "name": "target",
      "kind": "directory",
      "rule_id": "rust-target",
      "rule_label": "Rust build directory",
      "description": "Rebuild with cargo build; target/ is fully regenerable",
      "profiles": ["developer"],
      "risk": "low",
      "size": 512000,
      "files": 1,
      "dirs": 1,
      "modified_unix": 1790000000,
      "protected": null
    }
  ]
}
```

`profiles` в отчёте — выбранные профили; `candidates[].profiles` — профили
конкретного правила. `protected` содержит причину блокировки от
`diskravel_delete`, если путь входит в системный blocklist.

### 3.4. Снапшот и diff

```json
{
  "tool": "diskravel",
  "version": "1.0.0",
  "created_at_unix": 1790000000,
  "source_paths": ["/home/me"],
  "options": { "include_files": true },
  "totals": {
    "size": 1048576,
    "apparent_size": 1048576,
    "files": 10,
    "dirs": 3,
    "max_depth": 2,
    "nodes": 14
  },
  "roots": [
    {
      "path": "/home/me",
      "nodes": [
        { "relative": "", "kind": "directory", "size": 1048576, "files": 10, "dirs": 3, "modified_unix": 1790000000 },
        { "relative": "Projects", "kind": "directory", "size": 1048576, "files": 10, "dirs": 2, "modified_unix": 1790000000 }
      ]
    }
  ]
}
```

`SnapshotDiff`:

```json
{
  "before_created_at_unix": 1790000000,
  "after_created_at_unix": 1790003600,
  "before": { "size": 1048576, "files": 10, "dirs": 3, "max_depth": 2, "apparent_size": 1048576, "nodes": 14 },
  "after": { "size": 1363148, "files": 11, "dirs": 3, "max_depth": 2, "apparent_size": 1363148, "nodes": 15 },
  "delta_size": 314572,
  "delta_files": 1,
  "added": 1,
  "removed": 0,
  "grew": 0,
  "shrunk": 0,
  "replaced": 0,
  "added_size": 314572,
  "removed_size": 0,
  "growth": 0,
  "shrink": 0,
  "entries": [
    {
      "path": "/home/me/Projects/new.bin",
      "relative": "Projects/new.bin",
      "change": "added",
      "before_kind": null,
      "after_kind": "file",
      "before_size": 0,
      "after_size": 314572,
      "delta_size": 314572,
      "before_files": 0,
      "after_files": 1,
      "delta_files": 1,
      "modified_unix": 1790003600
    }
  ]
}
```

`change`: `added`, `removed`, `grew`, `shrunk`, `replaced`.

## 4. GUI: Tauri-команды

Фронтенд вызывает команды через `window.__TAURI__.core.invoke`. Это внутренний
контракт GUI; он может меняться без мажорного релиза.

| Команда | Аргументы | Результат |
|---|---|---|
| `scan` | `path`, `options` (`camelCase`) | полный `Report` JSON; события `scan-progress` |
| `cancel_scan` | — | `bool` |
| `preview_delete` | `paths`, `permanent` | `DeletePlan` |
| `delete` | `paths`, `permanent`, `dryRun`, `confirmation`, `journal` | `DeleteOutcome` |
| `export_report` | `format` | строка отчёта |
| `save_report` | `format`, `path` | число записанных байт |
| `initial_state` | — | `home`, `cwd`, `quickPaths`, `journal` |

Событие `scan-progress` содержит `filesScanned`, `dirsScanned`,
`bytesScanned`, `errors`, `currentPath`, `elapsedMs`, `filesPerSecond`,
`cancelled`, `finished`.

Локализация GUI: `apps/gui/dist/locales/en.json` и `ru.json`, переключение
кнопкой **RU/EN**, выбор сохраняется в `localStorage` (`diskravel-lang`).
Тест `apps/gui/tests/locales.rs` проверяет совпадение ключей и все
`data-i18n*`-атрибуты разметки.

## 5. Совместимость

- Версия workspace — `1.0.0`; публичный API следует SemVer. Обратнонесовместимые изменения — только в мажорной версии.
- JSON-поля используют `snake_case`; новые поля могут добавляться без
  изменения существующих.
- `serde`-структуры отчётов и снапшотов не помечены `deny_unknown_fields`,
  поэтому старые клиенты переносят добавление полей.
- Формат снапшота содержит `version`; при несовместимом изменении схема
  снапшота версионируется вместе с крейтом.
