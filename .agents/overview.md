# 🎯 Diskravel — Обзор продукта

**Модульный документ** — читайте только если вам нужна общая информация о продукте.

---

## 📖 Что такое Diskravel?

Кроссплатформенный анализатор занятого дискового пространства на **Rust** для:
- Windows 10/11
- macOS 12+
- Linux (Ubuntu, Fedora, и др.)

**Слоган:** _"See the structure behind your storage"_

---

## 📋 Продукт объединяет:

| Формат | Технологии | Назначение |
|--------|------------|------------|
| Desktop GUI | Tauri + React | Визуальный анализ, treemap, удаление |
| TUI | Ratatui + crossterm | Терминальный интерфейс для SSH/локальных машин |
| CLI | clap | Скрипты, CI/CD, JSON/CSV отчёты |

---

## 🎯 Цель продукта

**Не «cleaner» и не антивирус.** Diskravel — инструмент осознанной диагностики:
- Показывает реальную структуру занятого пространства
- Объясняет, что найдено (категории файлов)
- Позволяет пользователю **самому решить**, что удалять

**Главный принцип:** _"Анализ всегда безопасен. Удаление всегда явно подтверждается."_

---

## 📦 Ключевые артефакты проекта

### Основная документация:
- [`PRD.md`](../.docs/PRD.md) — Product Requirements Document
- [`TASKS/KANBAN.md`](../TASKS/KANBAN.md) — KANBAN board со статусами
- [`INDEX.md`](./INDEX.md) — entry point модульной навигации

### Агенты:
- [`.agents/`](.agents/) — архитектура и правила
- `skills/` — UI компоненты (treemap, nav, filters)

### Код:
- `crates/` — Rust библиотеки (`core`, `fs`, `scanner`, `report`, `delete`, `cleanup`)
- `apps/` — CLI (`diskravel`), TUI (`diskravel-tui`) и GUI (`diskravel-gui`)

---

## 📊 Текущая фаза

**Etap 3–5 завершены:** Desktop GUI, безопасное удаление, cleanup и снапшоты

### Что готово:
1. Параллельный обход каталогов (tokio), размеры, count, depth
2. Обработка permissions, symlink, hard links; отмена и прогресс
3. CLI `scan`, `top`, `export`, `delete`, `cleanup`, `snapshot` с прогрессом
4. TUI на Ratatui: дерево, treemap, метаданные, поиск, сортировка, удаление
5. GUI на Tauri + Canvas: treemap, breadcrumbs, поиск, фильтры, темы, RU/EN
6. Отчёты JSON/CSV/Markdown/HTML с ASCII-treemap
7. Gates: blocklist, dry-run, trash по умолчанию, фраза >10 GiB, JSONL-журнал
8. Профили cleanup (`developer`, `downloads`, `media`, `system-safe`) и
   безопасный `--delete`
9. JSON-снапшоты и `snapshot diff` с добавленными/удалёнными/изменёнными путями
10. CI на Ubuntu/macOS/Windows, релизные артефакты по тегам

**Результат:** `diskravel scan <path>`, `diskravel delete <path>`,
`diskravel cleanup <path>`, `diskravel snapshot save <path>`,
`diskravel-tui <path>`, `cargo run -p diskravel-gui`

---

## 📍 Модульная навигация

Если вам нужна детальная информация по темам:

| Тема | Файл |
|------|------|
| **Архитектура агентов** | [architecture.md](./architecture.md) |
| **Маршрутизация и gates** | `process/workflow.md`, `safety/gates.md` |
| **Git workflow** | `process/gitflow.md` |
| **PDLC** | `process/pdlc.md` |
| **Quality & CI/CD** | `quality/docting.md` |

---

## ⚠️ Для кого этот документ

- ✅ Newcomers: общее понимание продукта
- ❌ Старые разработчики: переходите к модульной навигации (не читайте целиком)

---

**Last updated:** 2026-12-02
