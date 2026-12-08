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

**Etap 3 — Desktop GUI завершён.** Tauri 2 + Canvas: стартовый экран, treemap с
зумом/pan и tooltip, breadcrumbs, навигация, сортировка, поиск, фильтры, темы и
экспорт отчётов. Задачи: 03, 04, 05, 06, 07.

**Etap 4 — безопасная очистка завершён.** Крейт `diskravel-delete`: корзина ОС
по умолчанию, permanent delete, dry-run, blocklist системных путей, фраза для
>10 GiB и JSONL-журнал; интеграция в CLI, TUI и GUI. Задачи: 08, 09.

**Etap 5 — cleanup и снапшоты завершён.** Крейт `diskravel-cleanup`: профили
`developer`, `downloads`, `media`, `system-safe`, CLI `diskravel cleanup` с
preview и безопасным `--delete`; JSON-снапшоты и `snapshot diff`. Задачи: 20, 21.

**Документация и локализация завершены.** `docs/INSTALLATION.md`,
`docs/API.md`, `docs/FAQ.md`, `docs/README.md`; GUI полностью локализован
RU/EN (`apps/gui/dist/locales/*.json`, переключатель RU/EN). Задачи: 18, 19.

**Etap 6 — Release 1.0 завершён.** Версия workspace `1.0.0`; release job
собирает архивы с SHA-256 и опциональным codesign/signtool, добавлены
`docs/RELEASE.md`, `docs/SECURITY-REVIEW.md`, `scripts/perf-smoke.sh` и landing
page `docs/index.html`. Задачи: 22, 23, 24.

**Следующий этап:** пост-1.0 — автообновление, NTFS MFT, поиск дубликатов по
хешу, расширение покрытия и мониторинг обратной связи.
