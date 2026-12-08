# Diskravel — точка входа для агента

Кроссплатформенный анализатор диска на Rust (GUI/TUI/CLI). Принцип: **анализ безопасен, удаление всегда подтверждается.**

## Правила работы

- **Этот файл — только индекс.** Не раздувай его. Детали — в модулях ниже, открывай по мере надобности.
- **Задачи** — в [`../TASKS/KANBAN.md`](../TASKS/KANBAN.md) (статусы) и `../TASKS/*.json` (детали). Перед работой проверь задачу, после — обнови KANBAN.
- **Definition of Done** — `quality/docting.md` (тесты, CI, ревью).
- **Удаление/системные пути** — обязательно сверяйся с `safety/gates.md`.
- **Контекст не бесконечен:** читай один-два релевантных модуля, а не всё подряд.

## Карта документации (`.agents/`)

| Нужно | Файл |
|-------|------|
| Полная навигация | [`INDEX.md`](./INDEX.md) |
| Продукт и цели | [`overview.md`](./overview.md) |
| Архитектура и агенты | [`architecture.md`](./architecture.md) |
| Маршрутизация запросов | [`process/workflow.md`](./process/workflow.md) |
| Git workflow | [`process/gitflow.md`](./process/gitflow.md) |
| PDLC | [`process/pdlc.md`](./process/pdlc.md) |
| Gates / безопасность | [`safety/gates.md`](./safety/gates.md) |
| DoD и CI | [`quality/docting.md`](./quality/docting.md) |
| Задачи MVP | [`tasks/kanban-links.md`](./tasks/kanban-links.md) |
| Требования (PRD) | [`../.docs/PRD.md`](../.docs/PRD.md) |

## Текущая фаза

**Etap 1 — Core Scanner.** Параллельный обход ФС (tokio), подсчёт размеров/файлов/глубины, отмена и прогресс, кроссплатформенные адаптеры. Задачи: 01, 02, 10, 11, 15.
