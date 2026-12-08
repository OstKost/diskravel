# Changelog

Все заметные изменения проекта документируются в этом файле.

Формат основан на [Keep a Changelog](https://keepachangelog.com/ru/1.1.0/),
версии следуют [Semantic Versioning](https://semver.org/lang/ru/).

## [1.0.0] — 2026-12-08

Первый стабильный релиз: ядро, CLI, TUI, GUI, безопасное удаление, cleanup и
снапшоты готовы к повседневному использованию.

### Added

- Параллельный, отменяемый сканер файловой системы с сохранением частичных
  результатов.
- Арена-индекс с размерами на диске и логическими размерами, счётчиками
  файлов/каталогов, глубиной и дедупликацией жёстких ссылок.
- Обработка symlink/reparse points, циклов, недоступных каталогов, битых
  ссылок и исчезающих файлов без падения скана.
- Живой прогресс: число файлов и каталогов, скорость, текущий путь, ETA.
- CLI `diskravel` с командами `scan`, `top` и `export`.
- TUI `diskravel-tui`: навигация по дереву, сортировка по размеру/имени/дате,
  поиск, отметки, Unicode/ASCII treemap, неинтерактивный режим `--plain`.
- Отчёты в JSON, CSV, Markdown и HTML; вывод в stdout или файл, dry-run.
- Desktop GUI `diskravel-gui` на Tauri 2 + Canvas: стартовый экран, treemap с
  зумом/pan и tooltip, breadcrumbs, навигация, сортировка, поиск, фильтры,
  тёмная/светлая темы и экспорт отчётов.
- Сортировка по размеру, имени, дате, числу файлов и глубине; поиск по имени
  с опцией case-sensitive (`diskravel-core::sort`, `diskravel-core::search`).
- `diskravel-delete`: безопасное удаление с корзиной ОС по умолчанию,
  permanent delete, dry-run, blocklist системных путей, risk scoring, фраза
  `delete permanently` для >10 GiB и JSONL-журнал операций.
- Команда `diskravel delete` и интерактивное удаление в TUI (`d`/`D`/`x`) и GUI.
- Профили очистки `diskravel-cleanup`: `developer`, `downloads`, `media`,
  `system-safe`; поиск `node_modules`, `target`, `.next`, `.gradle`, `.m2`,
  `__pycache__`, `.venv`, кэшей, архивов, установщиков и крупных медиа.
- CLI-команда `diskravel cleanup` с preview, `--json`, `--min-size`,
  `--older-than` и безопасным `--delete` через общие gates.
- Снапшоты диска: `diskravel snapshot save`, `diskravel snapshot diff`,
  JSON-формат с относительными путями, `--dirs-only` и top-N изменений.
- Полная локализация GUI RU/EN (`dist/locales/*.json`, переключатель RU/EN,
  сохранение выбора в `localStorage`) и тест паритета ключей.
- Документация: `docs/INSTALLATION.md`, `docs/API.md`, `docs/FAQ.md`,
  `docs/README.md`, README крейта `diskravel-cleanup`; обновлены README,
  CLI/GUI README и KANBAN.
- CI на Ubuntu, macOS и Windows: fmt, clippy, тесты, docs; release-сборки по
  тегам `v*`; Linux-зависимости WebKitGTK для Tauri.
- Релизные артефакты: архивы с README, CHANGELOG и лицензиями, внутренний и
  внешний `SHA256SUMS`, опциональное подписание macOS (codesign) и Windows
  (signtool) через secrets.
- `docs/RELEASE.md` — чек-лист релиза, настройка подписания, проверка
  контрольных сумм, методика performance/stability и план закрытой беты.
- `scripts/perf-smoke.sh` — воспроизводимый smoke-тест scan/top/export/
  snapshot/cleanup с порогами по времени и валидацией JSON.
- Landing page `docs/index.html` и workflow GitHub Pages.
- `docs/SECURITY-REVIEW.md` — модель угроз и результаты аудита удаления.

### Fixed

- Blocklist удаления обходился через symlink в родительском каталоге:
  `~/sys -> /usr` делал `~/sys/bin` удаляемым. `protected_reason()` теперь
  канонизирует родителя и повторяет проверку; сам symlink по-прежнему
  удаляется без разыменования.
- Windows: `\\?\`-префикс канонизированных путей нормализуется перед
  сравнением с blocklist.

### Security

- Журнал удаления на Unix создаётся с правами `0600` (содержит полные пути).
- Регрессионные тесты на symlink-родителя, `..`, права журнала и блокировку
  системных путей.

### Notes

- Анализ и preview ничего не меняют, а удаление всегда требует явного
  подтверждения. Symlink не разыменовываются.
- Подписанные сборки публикуются, если в репозитории заданы
  `APPLE_CERTIFICATE_P12` / `WINDOWS_CERTIFICATE_PFX`; иначе артефакты
  сопровождаются SHA-256.
- Автообновление запланировано после 1.0.
