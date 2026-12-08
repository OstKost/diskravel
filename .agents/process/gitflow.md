# 🌿 Gitflow Diskravel

## Структура веток

```
main          ← Stable releases (v1.0.x)
│
├── develop   ← Integration branch
│   ├── feature/scan-parallelism
│   ├── feature/treemap-performance
│   └── feature/delete-safety-improvements
│
├── hotfix/<issue-id>  ← Critical fixes
└── release/v1.0.x    ← Pre-release preparation
```

---

## Workflow веток

### feature → develop

**Кого требуется:** Tech Lead + 1 reviewer  
**Gate проверки:** CI green + security check

**Что проверять перед merge:**
- [ ] Все unit tests проходят
- [ ] Security gates на месте
- [ ] Performance impact < 10%
- [ ] Документация обновлена

### hotfix → main

**Кого требуется:** Maintainer approval  
**Gate проверки:** Security audit required

### release → stable

**Кого требуется:** Automated + maintainer  
**Gate проверки:** All tests pass, perf OK

---

## Code review checklist

- [ ] Логика удаления подтверждается (gates на месте)
- [ ] Тесты cover edge cases (symlink, hard link, denied access)
- [ ] Performance impact < 10% при масштабировании
- [ ] Документация обновлена (AGENTS.md, CHANGELOG.md)

---

## Пример commit messages

```
feat(scanner): implement parallel disk scanning with tokio

- Add ParallelScanner struct with tokio spawners
- Support cancel tokens for graceful shutdown
- Add unit tests for async scanning
Closes #123

fix(delete): prevent deletion of system paths

- Add path validation gate before delete operation
- Block C:\Windows, /System, and other critical directories
- Log blocked attempts with reason
Closes #124
```

---

## Источники

- [architecture.md](../architecture.md) — общая архитектура  
- [PRD.md](../../.docs/PRD.md) — Product Requirements Document

**Status**: `Draft` | **Last updated**: 2026-12-03
