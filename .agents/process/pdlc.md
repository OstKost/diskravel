# 🔄 PDLC — Product Delivery Lifecycle Cycle

## Фазы разработки

```
DISCOVERY → DESIGN → BUILD MVP → BETA TEST → RELEASE → MONITOR
     │            │         │          │        │       │
  Kanban       Wireframes   CI/CD    Perf      Docs    Feedback Loop
                + Mockups    → Build   Tests    Review  → Next Cycle
              prototypes  → Test     → Deploy   Audit
```

---

## Этапы и deliverables

| Этап | Длительность | Deliverables | Gates |
|------|--------------|---------------|-------|
| **Discovery** | 1 неделя | PRD, user flows, tech risks | Stakeholder approval |
| **Design** | 1 неделя | UI mockups, API contracts | UX review |
| **Build MVP** | 8–10 недель | Core scanner, TUI, CLI | All tests pass |
| **Beta test** | 2 недели | Feature complete, perf OK | Crash-free > 99% |
| **Release** | Continuous | App stores, docs | Security audit |

---

## Discovery → Kanban

**Действия:**
1. Сбор requirements из PRD.md
2. User stories и acceptance criteria
3. Technical risk assessment
4. Create tasks в папке `TASKS/`

**Exit gate:** Approved PRD + Feature list

---

## Design → Wireframes + Mockups

**Действия:**
1. UI mockups (Figma) — treemap view, delete dialog
2. API contract для GUI ↔ Core Library
3. Тест-кейсы для key flows

**Exit gate:** UX review signed off

---

## Build MVP → CI/CD

**Что build:**
- `crates/diskravel-scanner` — параллельное сканирование
- `apps/tui` — Ratatui интерфейс
- `crates/cli` — CLI утилита

**CI pipeline:**
```yaml
test:          # Run unit tests
lint:          # Rustfmt, clippy checks  
security-scan: # Audit remove operations
perf-bench:    # 1M files in < 15 sec
```

**Exit gate:** All CI green + security audit

---

## Beta Test → Feedback Loop

**Что тестить:**
- Cross-platform (Windows, macOS, Linux)
- Performance с реальными данными
- Edge cases (symlink, permissions)
- Error handling и recovery

**Exit gate:** Crash-free > 99%

---

## Release → App Stores + Docs

**Pre-release checklist:**
- [ ] Security audit complete
- [ ] Changelog updated
- [ ] Docs on GitHub Pages
- [ ] Release notes ready

**Post-release monitoring:**
- Crash reporting
- Performance metrics
- User feedback collection

---

## Источники

- [architecture.md](../architecture.md) — архитектура агентов  
- [workflow.md](./workflow.md) — маршрутизация между агентами  
- [gates.md](../safety/gates.md) — качество-гейты  
- [gitflow.md](./gitflow.md) — ветки и merges

**Status**: `Draft` | **Last updated**: 2026-12-03
