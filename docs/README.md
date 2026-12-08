# Документация Diskravel

Навигация по документации проекта. Основная точка входа — [README](../README.md).

| Документ | Для кого | Содержание |
|---|---|---|
| [INSTALLATION.md](INSTALLATION.md) | пользователи и разработчики | установка на Windows/macOS/Linux, сборка, GUI-зависимости, обновление и удаление |
| [API.md](API.md) | разработчики интеграций | Rust API, CLI, JSON-схемы отчётов/удаления/очистки/снапшотов, Tauri-команды |
| [FAQ.md](FAQ.md) | все | troubleshooting: права, WebKit, TUI, удаление, cleanup, снапшоты |
| [RELEASE.md](RELEASE.md) | мейнтейнеры | чек-лист релиза, подписание, perf-методика, закрытая бета |
| [SECURITY-REVIEW.md](SECURITY-REVIEW.md) | безопасность | модель угроз и аудит операций удаления |
| [index.html](index.html) | все | landing page для GitHub Pages |
| [PRD](../.docs/PRD.md) | продукт | требования F-01..F-15 |
| [KANBAN](../TASKS/KANBAN.md) | команда | статусы задач и этапов |
| [CONTRIBUTING](../CONTRIBUTING.md) | контрибьюторы | процесс PR, стиль, тесты |
| [SECURITY](../SECURITY.md) | исследователи | политика раскрытия уязвимостей |
| [CHANGELOG](../CHANGELOG.md) | все | история изменений |

![Стартовый экран Diskravel](images/gui-start.png)

## Быстрые ссылки по крейтам

| Компонент | README |
|---|---|
| Сканер | [`crates/diskravel-scanner/README.md`](../crates/diskravel-scanner/README.md) |
| Отчёты | [`crates/diskravel-report/README.md`](../crates/diskravel-report/README.md) |
| Удаление | [`crates/diskravel-delete/README.md`](../crates/diskravel-delete/README.md) |
| Очистка и снапшоты | [`crates/diskravel-cleanup/README.md`](../crates/diskravel-cleanup/README.md) |
| CLI | [`apps/cli/README.md`](../apps/cli/README.md) |
| TUI | [`apps/tui/README.md`](../apps/tui/README.md) |
| GUI | [`apps/gui/README.md`](../apps/gui/README.md) |

## Что уже работает

```text
diskravel scan ~/Projects -n 10
diskravel top ~/Projects --json
diskravel export ~/Projects -o report.html
diskravel cleanup ~/Projects --profile developer --json
diskravel cleanup ~/Projects --profile downloads --min-size 104857600
diskravel snapshot save ~/Projects -o before.json
diskravel snapshot save ~/Projects -o after.json
diskravel snapshot diff before.json after.json
diskravel delete ~/Downloads/old.iso --dry-run
```

Пример вывода `cleanup`:

```text
Cleanup preview · developer · 2 candidate(s)
Cleanable: 700.0 KiB · 2 files · 2 dirs

   500.0 KiB  low         Rust build directory          /home/me/project/target
   200.0 KiB  low         Node.js dependencies          /home/me/project/node_modules
preview only: re-run with --delete to move 2 candidate(s) to the trash
```

Пример вывода `snapshot diff`:

```text
Snapshot diff
Before: 764.0 KiB on disk · 3 files · 5 dirs
After:  1.0 MiB on disk · 4 files · 5 dirs
Delta:  +300.0 KiB · +1 files
Changes: 1 added (300.0 KiB) · 0 removed (0 B) · 0 grew (0 B) · 0 shrunk (0 B) · 0 replaced

    +300.0 KiB  added      /home/me/project/node_modules/pkg/b.js
```

## Локализация

- GUI: RU/EN, JSON-файлы `apps/gui/dist/locales/{en,ru}.json`, переключатель
  **RU/EN** в верхней панели, выбор сохраняется в `localStorage`.
- CLI/TUI: вывод на английском; команды и флаги стабильны для скриптов.
- Документация: русский язык основной, API и примеры — с английскими
  идентификаторами полей/команд.

## Проверка документации

```bash
cargo doc --workspace --no-deps
node --check apps/gui/dist/main.js
cargo test -p diskravel-gui --test locales
```

CI собирает rustdoc на Ubuntu, macOS и Windows. Markdown-ссылки проверяются
вручную при ревью.
