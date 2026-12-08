# 🤖 Diskravel Agent Architecture

**Entry Point** — начните здесь.

---

## 📚 Модульная навигация

Документация разделена по темам для минимизации контекста в промптах:

```
.agents/
├── AGENTS.md                   ← Минимальный entry point (в каждом промпте)
├── INDEX.md                    ← Вы находитесь здесь (полная навигация)
├── overview.md                 # Обзор продукта (~80 строк)
├── architecture.md             # Архитектура агентов (~57 строк)
└── agents/                     # Карточки агентов (~30 строк каждый)

# Процессы и интеграции:
.agents/process/
├── workflow.md       → Маршрутизация между агентами (~50 строк)
├── gitflow.md        → Ветки, merges, code review (~40 строк)
└── pdlc.md           → Цикл Delivery Lifecycle (~60 строк)

# Безопасность и качество:
.agents/safety/
└── gates.md          # Gates, blocklists, подтверждения (~80 строк)

.agents/quality/
├── docting.md        # Definition of Done, CI/CD (~60 строк)
└── performance.md    # Benchmarks (планируется)

# Задачи:
TASKS/KANBAN.md        # KANBAN board для задач MVP

# Skills (UI компоненты):
.skills/               # Core-scanner, visual-model, rules-engine
```

---

## 📋 Быстрый старт

**Текущая фаза:** Release 1.0 завершён (версия `1.0.0`): релизные артефакты с
SHA-256 и опциональной подписью, security review удаления, perf-smoke и
landing page. Следующий — пост-1.0 (автообновление, дубликаты, MFT).

**Что готово:** сканер, `diskravel` CLI, `diskravel-tui`, `diskravel-gui`
(Tauri + Canvas, RU/EN), отчёты, gates/trash/permanent delete с журналом,
профили cleanup, JSON-снапшоты и diff, CI на Ubuntu/macOS/Windows.

### Ключевые артефакты:
- [`PRD.md`](../.docs/PRD.md) — требования F-01..F-15
- [`TASKS/KANBAN.md`](../TASKS/KANBAN.md) — все задачи MVP

---

## 🧭 Модульная навигация

Выберите подраздел по вашей задаче:

| Что нужно | Файл (~строк) |
|-----------|---------------|
| **Обзор продукта** | [overview.md](./overview.md) (91) |
| **Архитектура агентов** | [architecture.md](./architecture.md) (57) |
| **Карточка агента** | [agents/](./agents/) (~30 каждый) |
| **Маршрутизация** | [process/workflow.md](./process/workflow.md) (49) |
| **Git workflow** | [process/gitflow.md](./process/gitflow.md) (78) |
| **PDLC** | [process/pdlc.md](./process/pdlc.md) (103) |
| **Gates & безопасность** | [safety/gates.md](./safety/gates.md) (131) |
| **Definition of Done** | [quality/docting.md](./quality/docting.md) (59) |
| **Задачи MVP** | [tasks/kanban-links.md](./tasks/kanban-links.md) (47) |

---

## ⚠️ Важное правило для агентов

**Не копируйте AGENTS.md полностью.** Используйте модульную навигацию:

- Для сканирования → см. задачи в `TASKS/`
- Для удаления → `safety/gates.md` (~80 строк, gates + blocklists)
- Задачи → [`TASKS/KANBAN.md`](../TASKS/KANBAN.md)
- Маршрутизация → `process/workflow.md` (~50 строк)

**Контекст не бесконечен!** Обращайтесь к поддокументам по мере необходимости.

**Last updated:** 2026-12-03
