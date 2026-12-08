# Changelog

Все заметные изменения проекта документируются в этом файле.

Формат основан на [Keep a Changelog](https://keepachangelog.com/ru/1.1.0/),
версии следуют [Semantic Versioning](https://semver.org/lang/ru/).

## [Unreleased]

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
- CI на Ubuntu, macOS и Windows: fmt, clippy, тесты, docs; release-сборки по
  тегам `v*`; Linux-зависимости WebKitGTK для Tauri.
- Документация: README, CONTRIBUTING, SECURITY, PRD, архитектура, канбан и
  README для новых крейтов/приложений.

### Notes

- Это alpha-версия: анализ и preview ничего не меняют, а удаление всегда
  требует явного подтверждения. Symlink не разыменовываются.
