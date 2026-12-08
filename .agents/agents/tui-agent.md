# 📟 TUI Agent

**Краткий документ (~30 строк)** — Ratatui интерфейс в терминале.

---

## 📦 Ответственность

- **Терминал:** Ratatui + crossterm
- **Интерфейс:** Дерево, ASCII treemap, метаданные
- **Hotkeys:** j/k, Enter, Backspace, d, s, /, q

## 🔗 Основные ссылки

| Документ | Описание | Размер |
|----------|----------|--------|
| [INDEX.md](../INDEX.md) | Entry point проекта | ~20 строк |
| [overview.md](../overview.md) | Обзор продукта | ~80 строк |
| `process/workflow.md` | Маршрутизация запросов | ~50 строк |

## 📝 Основные требования

- Работа на Windows Terminal, macOS Terminal, Linux terminals
- SSH сессии (non-interactive режим)
- ASCII treemap fallback для Unicode-терминалов

**Подробнее:** См. [`TASKS/14-tui.json`](../../TASKS/14-tui.json) для задач TUI и [`skills/treemap.tsx`](../../skills/) для UI компонентов.

---

**Last updated:** 2026-12-02
