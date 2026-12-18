# Diskravel KANBAN Board 🎯

## Легенда статусов:

- ✅ **Done** — задача выполнена, готова к merge/review
- 🔨 **In Progress** — активная разработка
- ⏳ **Todo** — в очереди на реализацию
- 💡 **Backlog** — идеи и фичи на будущее

---

## 📋 Backlog (Идеи, улучшения)

| ID | Задача | Описание | Приоритет | Оценка часов |
|----|--------|----------|-----------|--------------|

<!-- Backlog items will be added here -->

---

## ⏳ Todo (Список задач MVP)

| ID | Задача | Описание | Приоритет | Оценка часов |
|----|--------|----------|-----------|--------------|
| 28 | notifications-redesign.json | GUI: редизайн уведомлений — стек toast-карточек (progress/success/error), ambient-glow, иконки, действия | P1 | 20ч |

---

## 🔨 In Progress (В работе)

| ID | Задача | Описание | Приоритет | Оценка часов |
|----|--------|----------|-----------|--------------|
| 29 | [live-scan-stability.json](29-live-scan-stability.json) | Реализация и локальная приёмка завершены. Ожидается прогон релизной матрицы GitHub Actions | P0 | — |

---

## ✅ Done (Завершено)

| ID | Задача | Описание | Приоритет | Оценка часов |
|----|--------|----------|-----------|--------------|
| 01 | scan.json | Сканирование диска, каталога или нескольких путей | P0 | 24ч |
| 02 | index.json | Расчёт размера файлов, папок, числа файлов и глубины вложенности | P0 | 16ч |
| 03 | treemap.json | Treemap-визуализация занятого пространства | P0 | 32ч |
| 04 | nav.json | Навигация по иерархии: вход в каталог, возврат, breadcrumb | P0 | 12ч |
| 05 | sort.json | Сортировка объектов по размеру, имени, дате изменения, числу файлов | P0 | 8ч |
| 06 | search.json | Поиск по имени файла или папки (case-sensitive, regex опционально) | P0 | 12ч |
| 07 | filters.json | Фильтры поиска: размер, расширение, дата, тип, symlink, скрытые файлы | P1 | 16ч |
| 08 | delete.json | Безопасное удаление в корзину с подтверждением | P0 | 24ч |
| 09 | perm-delete.json | Безвозвратное удаление с отдельным подтверждением | P1 | 12ч |
| 10 | cancel.json | Отмена активного сканирования | P0 | 8ч |
| 11 | progress.json | Прогресс: обработанные файлы, путь, скорость, ETA | P0 | 10ч |
| 12 | export.json | Экспорт отчётов в JSON/CSV/Markdown/HTML | P1 | 12ч |
| 13 | cli.json | CLI команды: scan, top, export (clap) | P0 | 16ч |
| 14 | tui.json | TUI режим на Ratatui + crossterm | P0 | 32ч |
| 15 | cross-platform.json | Кроссплатформенное ядро для Windows/macOS/Linux | P0 | 24ч |
| 16 | ci.json | CI/CD pipeline + builds + tests | P0 | 16ч |
| 17 | monorepo-setup.json | Monorepo skeleton + workspace setup | P0 | 8ч |
| 18 | docs.json | Documentation: README, INSTALLATION, API docs, FAQ | P1 | 12ч |
| 19 | ui-design.json | UI Design System + тёмная/светлая темы + локализация RU/EN | P1 | 24ч |
| 20 | cleanup.json | Профили developer/downloads/media/system-safe и `diskravel cleanup` | P1 | 16ч |
| 21 | snapshots.json | JSON-снапшоты диска и сравнение `snapshot diff` | P1 | 16ч |
| 22 | release-1.0.json | Release 1.0: версия, подписанные сборки, SHA-256, landing page, бета | P0 | 16ч |
| 23 | security-review.json | Security review удаления: symlink-родитель, журнал, регрессии | P0 | 8ч |
| 24 | perf-stability.json | `scripts/perf-smoke.sh` и пороги производительности/стабильности | P1 | 8ч |
| 25 | gui-redesign.json | Редизайн GUI: glassmorphism + neumorphism, тёмная/светлая темы, pill-компоненты, glow-акценты | P1 | 40ч |
| 26 | radial-view.json | GUI: радиальный режим — sunburst/кольца глубины, dot-matrix, переключение Treemap/Radial/Dots | P1 | 32ч |
| 27 | folder-grid-view.json | GUI: карточный (плиточный) режим папок — переключение List/Grid, folder-карточки с «язычком», glass-сайдбар, hover-glow | P1 | 24ч |

---

## 📊 Метрики прогресса MVP

| Критерий | Цель | Текущее значение |
|----------|------|------------------|
| Задач MVP выполнено | 28 | 27 |
| Unit/Integration тестов | — | 135 (16 core + 12 fs + 22 scanner + 16 report + 14 delete + 12 cleanup + 17 CLI + 13 TUI + 13 GUI) |
| Clippy warnings | 0 | 0 (workspace, all targets, macOS/Linux/Windows CI) |
| Скорость обхода (39 740 файлов) | — | ~0.11 с, 680 MiB (`cargo run --example scan`) |
| Задержка отмены | <100 мс | ~2 мс на 8 881 файлах (`cargo run --example cancel`) |
| Экспорт отчёта | JSON/CSV/MD/HTML | 4 формата + ASCII treemap (`diskravel export`) |
| Неинтерактивный режим TUI | CI/SSH | `diskravel-tui --plain` |
| Desktop GUI | Tauri + Canvas | Treemap / Radial / Dots, List / Grid, zoom/pan, breadcrumbs, поиск, фильтры, темы, RU/EN |
| Безопасное удаление | gates + журнал | Trash/permanent, dry-run, blocklist, фраза >10 GiB, JSONL |
| Developer cleanup | 4 профиля | `developer`, `downloads`, `media`, `system-safe`; preview + `--delete` |
| Снапшоты | save/diff | JSON, `--dirs-only`, `--min-delta`, top-N изменений |
| Релизные артефакты | три ОС | Архивы, `SHA256SUMS`, опциональные codesign/signtool |
| Perf/stability | пороги | `scripts/perf-smoke.sh`: scan/top/export/snapshot/cleanup |

---

## 🔄 Процесс перемещения задач

1. **Todo → In Progress**: Задача взята в работу (одна задача в статусе одновременно)
2. **In Progress → Todo/Backlog**: Если задача уперлась в блок, возвращается для доработки архитектуры
3. **In Progress → Done**: Критерии выполнения достигнуты, код протестирован и документирован

---

## 🎯 Definition of Done (DoD)

Задача считается завершенной, когда:
- [ ] Код написан и соответствует стилю проекта
- [ ] Unit-тесты проходят
- [ ] Integration-тесты проходят
- [ ] Документация актуализирована
- [ ] KANBAN статус обновлен
- [ ] PR создан и ревью пройдено

---

## 📅 Roadmap (поэтапный план)

### Этап 0: Discovery & Архитектура
- ✅ Monorepo skeleton setup
- ✅ CI/CD pipeline setup
- ✅ UI Design System + базовые макеты (тёмная/светлая темы, RU/EN)

### Этап 1: Core Scanner — 2–3 недели
- ✅ Параллельный обход каталогов
- ✅ Подсчёт размеров, количества файлов и глубины
- ✅ Обработка permissions, symlink, hard links
- ✅ Отмена сканирования и прогресс

### Этап 2: TUI и CLI — 2 недели
- ✅ TUI на Ratatui
- ✅ Команды `scan`, `top`, `export`
- ✅ Hotkeys, прогресс, отмена
- ✅ JSON/CSV/Markdown/HTML отчёты + ASCII treemap

### Этап 3: Desktop GUI — 3–4 недели
- ✅ Стартовый экран + выбор цели
- ✅ Treemap, навигация, breadcrumbs
- ✅ Список Top-N, поиск, сортировку и фильтры
- ✅ Тёмная/светлая темы

### Этап 4: Безопасная очистка — 2 недели
- ✅ Удаление в корзину для трёх ОС
- ✅ Dry-run, подтверждения, risk scoring
- ✅ Блок-листы системных путей
- ✅ Журнал операций удаления

### Этап 5: Developer cleanup и снапшоты — 2 недели
- ✅ Правила для `node_modules`, `.next`, `target`, `.gradle`, etc.
- ✅ Профили: Developer, Downloads, Media, System-safe
- ✅ Сравнение снапшотов, diff

### Этап 6: Release 1.0 — 2 недели
- ✅ Версия 1.0.0, CHANGELOG и release notes
- ✅ Собрать и подписать релизы (codesign/signtool через secrets), SHA-256
- ✅ Performance/stability testing (`scripts/perf-smoke.sh`)
- ✅ Security review операций удаления (`docs/SECURITY-REVIEW.md`)
- ✅ Documentation + landing page (`docs/index.html`, GitHub Pages)
- ✅ Closed beta: план и критерии выхода (`docs/RELEASE.md`)

---

## 🎉 Командная комната

### Кто работает над чем:
| Задача | Разработчик | Комментарий |
|--------|-------------|--------------|

### Технические долги:
| Долг | Приоритет | Оценка устранения |
|------|-----------|-------------------|
| `TASKS/scripts/regenerate-kban.sh` не учитывает `status`/`description` и часы; перевести на JSON-парсер | P2 | 2ч |
| Покрытие CI (`coverage >80%`) пока не измеряется; добавить tarpaulin/llvm-cov по желанию | P2 | 4ч |
