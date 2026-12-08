# Diskravel

> **See the structure behind your storage.**

[![CI](https://github.com/OstKost/diskravel/actions/workflows/ci.yml/badge.svg)](https://github.com/OstKost/diskravel/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#лицензия)
[![Rust](https://img.shields.io/badge/rust-1.85%2B-orange.svg)](https://www.rust-lang.org/)
[![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey.svg)](#платформы)

**Diskravel** — кроссплатформенный анализатор занятого дискового пространства
на Rust. Он показывает, чем на самом деле занят диск: от общего объёма до
конкретного кэша, лога или забытого артефакта сборки.

Это не «клинер» и не антивирус. Diskravel — инструмент осознанной диагностики:

> **Анализ всегда безопасен. Удаление всегда явно подтверждается.**

![Diskravel GUI: стартовый экран с выбором цели и языком RU/EN](docs/images/gui-start.png)

## Содержание

- [Возможности](#возможности)
- [Скриншоты](#скриншоты)
- [Быстрый старт](#быстрый-старт)
- [Использование](#использование)
- [Как это работает](#как-это-работает)
- [Архитектура](#архитектура)
- [Разработка](#разработка)
- [Статус и роадмап](#статус-и-роадмап)
- [Безопасность](#безопасность)
- [Документация](#документация)
- [Лицензия](#лицензия)

## Возможности

### Уже работает

| Модуль | Что умеет |
|---|---|
| **Параллельный сканер** | Обход ФС с настраиваемым числом воркеров, отмена с сохранением частичных результатов, живой прогресс (файлы, путь, скорость, ETA) |
| **Корректный подсчёт** | Размер на диске и логический размер, число файлов и каталогов, глубина, дедупликация жёстких ссылок |
| **Безопасный обход** | Symlink/reparse point loops, недоступные каталоги, битые ссылки и исчезающие файлы не роняют скан |
| **CLI** | `scan`, `top`, `export`, `delete`, `cleanup`, `snapshot`; человекочитаемый вывод и машинные форматы |
| **TUI** | Навигация по дереву, сортировка, поиск, отметки, Unicode/ASCII treemap, отмена сканирования, удаление с подтверждением |
| **Desktop GUI** | Tauri + Canvas: Mosaic (glass-treemap), Folders (мини-treemap в карточках), радиальный sunburst и dot-matrix, список/карточки папок, зум/pan, breadcrumbs, поиск, фильтры, темы, RU/EN, экспорт |
| **Отчёты** | JSON, CSV, Markdown и HTML (с встроенной character-cell treemap) |
| **Безопасное удаление** | Корзина ОС по умолчанию, permanent delete, dry-run, блок-лист системных путей, фраза для >10 GiB, JSONL-журнал |
| **Developer cleanup** | Профили `developer`, `downloads`, `media`, `system-safe`: `node_modules`, `target`, `.next`, `.gradle`, `__pycache__`, кэши, архивы, крупные медиа |
| **Снапшоты и diff** | JSON-снапшоты диска, сравнение до/после с добавленными, удалёнными, выросшими и уменьшившимися путями |
| **Кроссплатформенность** | Windows, macOS и Linux; учёт особенностей путей, прав и reparse points |
| **Релизы 1.1** | Архивы для трёх ОС с `SHA256SUMS`, опциональная подпись macOS/Windows, воспроизводимая сборка `--locked` |

### В разработке

- Автообновление, быстрый режим NTFS MFT, дубликаты по хешу, HTML-дашборды.

Текущая версия — **1.1.0**. Сканер, CLI, TUI, GUI, безопасное удаление,
cleanup и снапшоты готовы к повседневному использованию; анализ и preview не
изменяют файловую систему, а удаление всегда требует подтверждения.

## Скриншоты

Карта занятого пространства и подтверждение удаления в GUI (данные — демо-дерево):

<p align="center">
  <img src="docs/images/gui-treemap.png" alt="Diskravel GUI: режим Mosaic с glass-плитками, списком объектов и карточкой каталога" width="49%">
  <img src="docs/images/gui-delete.png" alt="Diskravel GUI: подтверждение безвозвратного удаления с размером и риском" width="49%">
</p>

Тёмная glass-тема и светлая neumorphic-тема используют одни design tokens:

<p align="center">
  <img src="docs/images/gui-start.png" alt="Diskravel GUI: тёмная glass-тема стартового экрана" width="49%">
  <img src="docs/images/gui-start-light.png" alt="Diskravel GUI: светлая neumorphic-тема стартового экрана" width="49%">
</p>
<p align="center">
  <img src="docs/images/gui-treemap-light.png" alt="Diskravel GUI: режим Mosaic в светлой неоморфной теме" width="80%">
</p>

Четыре режима центральной сцены: **Mosaic**, **Folders**, **Radial** и **Dots**.
Переключение (`v`) сохраняет каталог, выделение, отметки, поиск и фильтры:

<p align="center">
  <img src="docs/images/gui-folders.png" alt="Diskravel GUI: режим Folders — крупные карточки папок с мини-treemap внутри" width="49%">
  <img src="docs/images/gui-folders-light.png" alt="Diskravel GUI: режим Folders в светлой neumorphic-теме" width="49%">
</p>
<p align="center">
  <img src="docs/images/gui-radial.png" alt="Diskravel GUI: радиальный sunburst с кольцами-сеткой и подписями секторов" width="49%">
  <img src="docs/images/gui-dots.png" alt="Diskravel GUI: точечная матрица занятого пространства со свечением" width="49%">
</p>

Список и карточная сетка папок с «язычком», hover-glow и glass-сайдбаром;
режим (`List / Grid` или `m`) и выделение сохраняются:

<p align="center">
  <img src="docs/images/gui-grid.png" alt="Diskravel GUI: карточная сетка папок с язычками и pill-навигацией в сайдбаре" width="49%">
  <img src="docs/images/gui-grid-light.png" alt="Diskravel GUI: карточная сетка папок в светлой neumorphic-теме" width="49%">
</p>
<p align="center">
  <img src="docs/images/gui-radial-light.png" alt="Diskravel GUI: радиальный режим в светлой neumorphic-теме" width="80%">
</p>

TUI и CLI на том же движке:

<p align="center">
  <img src="docs/images/tui.png" alt="Diskravel TUI: дерево, treemap, метаданные и горячие клавиши" width="62%">
</p>
<p align="center">
  <img src="docs/images/cli.png" alt="Diskravel CLI: сводка сканирования и крупнейшие файлы" width="52%">
</p>

> Скриншоты сняты с release-сборки 1.1.0: GUI — на демонстрационном дереве,
> TUI и CLI — на исходниках проекта.

## Быстрый старт

### Требования

- Rust **1.85+** (edition 2021).
- Windows 10/11, macOS 12+ или Linux.
- Терминал с UTF-8 для Unicode-интерфейса TUI.
- Для GUI на Linux — WebKitGTK: `libwebkit2gtk-4.1-dev libappindicator3-dev
  librsvg2-dev patchelf`.

### Сборка из исходников

```bash
git clone git@github.com:OstKost/diskravel.git
cd diskravel

cargo build --release

./target/release/diskravel --help
./target/release/diskravel-tui --help

# Desktop GUI (Tauri 2, webview)
cargo run -p diskravel-gui
```

Готовые бинарники для трёх ОС публикуются в
[Releases](https://github.com/OstKost/diskravel/releases) при push тега `v*`.
Каждый архив сопровождается `SHA256SUMS`; подпись macOS/Windows включается при
наличии сертификатов в CI ([docs/RELEASE.md](docs/RELEASE.md)).

### Первый запуск

```bash
# Сканировать каталог и показать 10 крупнейших файлов
diskravel scan ~/Projects -n 10

# Открыть интерактивный TUI
diskravel-tui ~/Projects

# Сохранить JSON-отчёт
diskravel export ~/Projects -f json -o report.json

# Найти артефакты сборки, которые можно пересоздать
diskravel cleanup ~/Projects --profile developer
```

Пример вывода `diskravel scan`:

```text
$ diskravel scan ~/Projects -n 3

Scanned in 0.842s
Size: 14.2 GiB on disk (14.6 GiB apparent)
Files: 412338  Dirs: 28714  Max depth: 14

/home/you/Projects  14.2 GiB  (412338 files)
     5.8 GiB    1093 f  target/
     3.1 GiB    8814 f  node_modules/
     1.4 GiB     221 f  .cache/

Top 3 files:
     1      2.4 GiB  /home/you/Projects/game/assets/pack.bin
     2      1.1 GiB  /home/you/Projects/api/target/debug/app
     3    980.2 MiB  /home/you/Projects/web/node_modules/.cache/tmp
```

## Использование

### CLI

```text
diskravel scan   <PATH>... [OPTIONS]
diskravel top    <PATH>... [OPTIONS]
diskravel export <PATH>... [OPTIONS]
diskravel delete <PATH>... [OPTIONS]
diskravel cleanup <PATH>... [OPTIONS]
diskravel snapshot save <PATH>... [OPTIONS]
diskravel snapshot diff <BEFORE> <AFTER> [OPTIONS]
```

Общие опции источников:

| Опция | Назначение |
|---|---|
| `--follow` | Переходить по symlink и Windows reparse points |
| `--cross-fs` | Заходить в монтирования на других файловых системах |
| `--no-hidden` | Пропускать dotfiles и скрытые элементы Windows |
| `--max-depth N` | Ограничить глубину обхода (корень — уровень 0) |
| `--workers N` | Число одновременных чтений каталогов (0 — автоматически) |
| `--total-bytes N` | Известный общий размер для расчёта ETA |
| `--quiet` | Не печатать живой прогресс в stderr |

Примеры:

```bash
# Только крупнейшие файлы, JSON в stdout
diskravel top ~/Downloads -n 50 --json

# Быстрый отчёт по нескольким путям
diskravel export /var/log ~/Projects -f markdown -o disk-report.md

# Формат определяется по расширению файла
diskravel export ~/Projects -o report.html

# Проверить, что будет записано, ничего не создавая
diskravel export ~/Projects -f json -o report.json --dry-run

# Показать план удаления, ничего не трогая
diskravel delete ~/Downloads/old.iso --dry-run

# В корзину после подтверждения
diskravel delete ~/Downloads/old.iso

# Безвозвратно (для >10 GiB нужна фраза --confirm)
diskravel delete ~/Downloads/old.iso --permanent --yes

# Очистка: только предпросмотр, затем действие
diskravel cleanup ~/Projects --profile developer --min-size 104857600
diskravel cleanup ~/Projects --profile downloads --older-than 30 --json
diskravel cleanup ~/Projects --profile developer --delete --yes

# Снапшоты: снять состояние до и после изменений, затем сравнить
diskravel snapshot save ~/Projects -o before.json
diskravel snapshot save ~/Projects -o after.json
diskravel snapshot diff before.json after.json --min-delta 1048576
```

Форматы отчётов: `json` (полное дерево), `csv` (плоский список для таблиц),
`markdown` и `html` (сводка + top-N + treemap). `--format` можно не указывать,
если есть `--output` с известным расширением.

### Developer cleanup

`cleanup` находит пути, которые можно пересоздать, и ничего не удаляет без
`--delete`:

| Профиль | Что находит |
|---|---|
| `developer` | `node_modules`, `target`, `.next`, `.nuxt`, `.gradle`, `.m2`, `__pycache__`, `.venv`, `dist`, `build`, `Pods`, … |
| `downloads` | архивы, установщики, ISO/IMG, недокачанные файлы |
| `media` | крупные видео, аудио, PSD и camera raw |
| `system-safe` | кэши приложений, логи, crash reports, temp/trash |

Кандидаты, попадающие под blocklist удаления, показываются как `protected` и
никогда не удаляются. Вложенные артефакты не дублируются: найденный
`node_modules` показывается одной строкой со всем содержимым.

```text
$ diskravel cleanup ~/Projects --profile developer

Cleanup preview · developer · 2 candidate(s)
Cleanable: 700.0 KiB · 2 files · 2 dirs

   500.0 KiB  low         Rust build directory          /home/me/Projects/target
   200.0 KiB  low         Node.js dependencies          /home/me/Projects/node_modules
preview only: re-run with --delete to move 2 candidate(s) to the trash
```

### Снапшоты и diff

Снапшот — JSON-слепок дерева с относительными путями. Сравнение показывает,
что появилось, исчезло, выросло или уменьшилось:

```text
$ diskravel snapshot diff before.json after.json

Snapshot diff
Before: 764.0 KiB on disk · 3 files · 5 dirs
After:  1.0 MiB on disk · 4 files · 5 dirs
Delta:  +300.0 KiB · +1 files
Changes: 1 added (300.0 KiB) · 0 removed (0 B) · 0 grew (0 B) · 0 shrunk (0 B) · 0 replaced

    +300.0 KiB  added      /home/me/Projects/node_modules/pkg/b.js
```

`snapshot save --dirs-only` хранит только каталоги и даёт компактный diff без
отдельных файлов.

### TUI

```bash
diskravel-tui ~/Projects
diskravel-tui / --no-hidden --max-depth 4
```

Горячие клавиши:

| Клавиша | Действие |
|---|---|
| `j` / `k`, `↓` / `↑` | Перемещение по списку |
| `g` / `G`, `Home` / `End` | В начало / в конец |
| `Enter`, `l`, `→` | Войти в каталог |
| `Backspace`, `h`, `←` | Вернуться к родителю |
| `s` | Сменить сортировку (размер → имя → дата → файлы → глубина) |
| `/` | Поиск по имени |
| `Space` | Пометить элемент |
| `d` | Удалить отмеченное (или выбранное) в корзину |
| `D` | Безвозвратное удаление с дополнительным подтверждением |
| `Esc` | Сбросить фильтр / отменить скан / закрыть диалог |
| `?` | Справка |
| `q` | Выход |

Для CI, SSH и логов есть неинтерактивный режим:

```bash
diskravel-tui ~/Projects --plain --top 20
```

Если stdout не является терминалом, TUI автоматически переключается на
`--plain`. Флаг `--ascii` заменяет Unicode-псевдографику на ASCII.

## Как это работает

- **Параллельность.** Каталоги читаются через `spawn_blocking`; одновременно
  выполняется ограниченное число обходов. Узкое место — метаданные ФС, а не
  накладные расходы рантайма.
- **Жёсткие ссылки.** В `size` каждый inode учитывается один раз; в
  `apparent_size` — столько раз, сколько ссылок видит пользователь.
- **Symlink и reparse points.** По умолчанию не разыменовываются и имеют
  размер `0`. С `--follow` циклы отслеживаются и помечаются как
  `LoopDetected`.
- **Ошибки не фатальны.** `EACCES`, битые ссылки и исчезнувшие файлы
  прикрепляются к затронутой записи и учитываются в статистике; скан
  продолжается.
- **Отмена.** Проверяется на каждой записи каталога и возвращает частичный
  индекс в пределах одной записи после запроса.
- **Прогресс.** Публикуется каждые 50–100 мс через `watch`-канал; ETA и доля
  доступны, если известен общий размер.
- **Приватность.** Нет телеметрии, сетевых запросов и загрузки путей на
  сервер. Всё считается локально.

## Архитектура

```text
┌─────────────────────────────────────────────────────────────┐
│                       apps / frontends                      │
│   diskravel (CLI)   diskravel-tui   diskravel-gui (Tauri)   │
└──────────────────────────────┬──────────────────────────────┘
                               │
┌──────────────────────────────▼──────────────────────────────┐
│                       crates / core                         │
│  diskravel-core     arena-backed index, sort and search     │
│  diskravel-scanner  parallel, cancellable traversal         │
│  diskravel-fs       OS adapters (paths, xattrs, reparse)    │
│  diskravel-report   JSON, CSV, Markdown, HTML, treemap      │
│  diskravel-delete   gates, trash, permanent delete, journal │
│  diskravel-cleanup  cleanup profiles, snapshots and diff    │
└─────────────────────────────────────────────────────────────┘
```

```text
crates/
  diskravel-core       индекс в арене: размеры, счётчики, глубина, issues
  diskravel-fs         платформенные адаптеры файловой системы
  diskravel-scanner    параллельный обход, отмена, прогресс
  diskravel-report     модель отчёта и экспортёры
  diskravel-delete     безопасное удаление, gates и журнал
  diskravel-cleanup    профили очистки, снапшоты и diff
apps/
  cli                  бинарник `diskravel`
  tui                  бинарник `diskravel-tui`
  gui                  бинарник `diskravel-gui` (Tauri + Canvas)
```

## Разработка

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo doc --workspace --no-deps
```

- CI прогоняет эти проверки на Ubuntu, macOS и Windows.
- В репозитории **128 тестов**: unit-, integration- и doc-тесты, включая
  профили очистки, снапшоты, паритет RU/EN-локалей и security-регрессии
  удаления.
- Release-проверка: `scripts/perf-smoke.sh` (scan/top/export/snapshot/cleanup
  с порогами по времени и валидацией JSON).
- Демо сканера и отмены:

```bash
cargo run -p diskravel-scanner --example scan -- ~/Projects
cargo run -p diskravel-scanner --example cancel -- ~/Projects --delay-ms 100
```

Перед PR прочитайте [CONTRIBUTING.md](CONTRIBUTING.md). Правила для
контрибьюторов, агентов и процесс разработки также описаны в
[`.agents/`](.agents/) и [`skills/`](skills/).

## Статус и роадмап

| Этап | Содержание | Статус |
|---|---|---|
| 0 | Workspace, CI, базовые документы | ✅ |
| 1 | Параллельный сканер, индекс, отмена, прогресс | ✅ |
| 2 | CLI, TUI, JSON/CSV/Markdown/HTML-отчёты | ✅ |
| 3 | Desktop GUI (Tauri): treemap, навигация, поиск, фильтры, темы | ✅ |
| 4 | Безопасное удаление: корзина, gates, журнал | ✅ |
| 5 | Developer cleanup, снапшоты и diff | ✅ |
| 6 | Release 1.0: подписанные сборки, контрольные суммы, landing page, бета | ✅ |

Подробный план продукта — в [`.docs/PRD.md`](.docs/PRD.md), текущий канбан —
в [`TASKS/KANBAN.md`](TASKS/KANBAN.md).

## Безопасность

Удаление реализовано по принципу **показать, объяснить, подтвердить,
выполнить**:

- по умолчанию используется корзина ОС; permanent delete — отдельный режим;
- каждый план показывает полный путь, размер, число файлов и категорию риска;
- системные каталоги (`/`, `/usr`, `/etc`, `/System`, `C:\Windows`,
  `C:\Program Files`, …) блокируются, как и домашний каталог целиком;
- удаление >10 GiB в permanent-режиме требует ввести фразу
  `delete permanently`;
- symlink не разыменовываются — удаляется только ссылка;
- каждая операция пишется в JSONL-журнал (`delete-journal.jsonl` в каталоге
  данных приложения);
- `--dry-run` / `x` в TUI / «Dry run» в GUI ничего не меняют.

Если вы нашли проблему безопасности (обход путей, обработка symlink,
инъекции в отчётах и т. п.), пожалуйста, не создавайте публичный issue —
используйте [private security advisory](https://github.com/OstKost/diskravel/security/advisories/new).
Подробнее: [SECURITY.md](SECURITY.md).

## Документация

| Документ | Содержание |
|---|---|
| [`docs/README.md`](docs/README.md) | Индекс документации |
| [`docs/index.html`](docs/index.html) | Landing page (GitHub Pages) |
| [`docs/INSTALLATION.md`](docs/INSTALLATION.md) | Установка на Windows/macOS/Linux, сборка, обновление |
| [`docs/API.md`](docs/API.md) | Rust API, CLI, JSON-схемы, Tauri-команды |
| [`docs/FAQ.md`](docs/FAQ.md) | FAQ и troubleshooting |
| [`docs/RELEASE.md`](docs/RELEASE.md) | Чек-лист релиза, подписание, perf-методика, бета |
| [`docs/SECURITY-REVIEW.md`](docs/SECURITY-REVIEW.md) | Аудит операций удаления и остаточные риски |
| [`.docs/PRD.md`](.docs/PRD.md) | Product Requirements Document |
| [`.agents/overview.md`](.agents/overview.md) | Обзор продукта |
| [`.agents/architecture.md`](.agents/architecture.md) | Архитектура и агенты |
| [`.agents/safety/gates.md`](.agents/safety/gates.md) | Правила безопасного удаления |
| [`crates/diskravel-scanner/README.md`](crates/diskravel-scanner/README.md) | Детали сканера и его семантика |
| [`crates/diskravel-report/README.md`](crates/diskravel-report/README.md) | Форматы отчётов и treemap |
| [`crates/diskravel-delete/README.md`](crates/diskravel-delete/README.md) | Gates, trash/permanent delete и журнал |
| [`crates/diskravel-cleanup/README.md`](crates/diskravel-cleanup/README.md) | Профили очистки, снапшоты и diff |
| [`apps/cli/README.md`](apps/cli/README.md) | Справочник по CLI |
| [`apps/tui/README.md`](apps/tui/README.md) | Интерфейс и горячие клавиши TUI |
| [`apps/gui/README.md`](apps/gui/README.md) | Desktop GUI: экраны, Canvas-treemap, команды |
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | Как контрибьютить |
| [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) | Правила поведения в сообществе |
| [`CHANGELOG.md`](CHANGELOG.md) | История изменений |
| [`TASKS/KANBAN.md`](TASKS/KANBAN.md) | Задачи и прогресс MVP |

## Платформы

| Платформа | Статус |
|---|---|
| Linux (x86_64, aarch64) | ✅ |
| macOS 12+ (Intel, Apple Silicon) | ✅ |
| Windows 10/11 | ✅ |

## Лицензия

Проект распространяется по двойной лицензии
**[MIT](LICENSE-MIT) OR [Apache-2.0](LICENSE-APACHE)**. Вы можете использовать
его на условиях любой из них.

Если вы используете Diskravel в продукте или хотите поддержать проект,
поставьте ⭐ репозиторию — это помогает проекту найти новых пользователей.
