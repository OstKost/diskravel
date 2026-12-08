# 🏗️ Diskravel — Архитектура агентов

**Краткий документ (~70 строк)** — общая картина без деталей.

---

## 🎯 Обзор архитектуры

Diskravel использует **модульный Rust моно-репо** с несколькими агентами вокруг общего ядра:

```
┌─────────────────────────────────────────────────────────────┐
│                     CORE LIBRARY (Rust)                      │
├─────────────────────────────────────────────────────────────┤
│  scanner (parallel) │ index (snapshot) │ visual (treemap)   │
│  delete (safety)    │ report (JSON/CSV) │ config             │
└─────────────────────────────────────────────────────────────┘
          ▲                    ▲                    ▲
          │ GUI Agent          │ TUI Agent          │ CLI Agent
          │ (Tauri + React)    │ (Ratatui)          │ (clap)
```

---

## 🤖 Агенты (краткие карточки)

| Агент | Ответственность | Файл |
|-------|-----------------|------|
| **scanner-agent** | Параллельное сканирование FS | [agents/scanner-agent.md](./agents/scanner-agent.md) |
| **index-agent** | In-memory + on-disk индекс | [agents/index-agent.md](./agents/index-agent.md) |
| **visual-agent** | Treemap/sunburst данные | [agents/visual-agent.md](./agents/visual-agent.md) |
| **delete-agent** | Безопасное удаление с gates | [agents/delete-agent.md](./agents/delete-agent.md) |
| **report-agent** | JSON/CSV/MHTML отчёты | [agents/report-agent.md](./agents/report-agent.md) |
| **gui-agent** | Tauri frontend | [agents/gui-agent.md](./agents/gui-agent.md) |
| **tui-agent** | Ratatui терминал | [agents/tui-agent.md](./agents/tui-agent.md) |
| **cli-agent** | Командная строка | [agents/cli-agent.md](./agents/cli-agent.md) |

---

## 🔗 Маршрутизация и gates

- **Маршрутизация запросов:** [`process/workflow.md`](./process/workflow.md) (~50 строк)
- **Gates и безопасность:** [`safety/gates.md`](./safety/gates.md) (~80 строк)
- **Git workflow:** [`process/gitflow.md`](./process/gitflow.md) (~40 строк)
- **DoD и CI:** [`quality/docting.md`](./quality/docting.md) (~60 строк)

---

## 📋 Задачи MVP

Все 21 задача и текущий статус — в [`TASKS/KANBAN.md`](../TASKS/KANBAN.md).

**Текущая фаза:** Etap 3–5 завершены — GUI на Tauri (03–07), безопасное
удаление (08–09), cleanup и снапшоты (20–21), документация и локализация
(18–19). Также готовы сканер, CLI, TUI и отчёты (01, 02, 10–17).

---

**Last updated:** 2026-12-08
