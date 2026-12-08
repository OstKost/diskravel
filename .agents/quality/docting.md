# ✅ Quality — Definition of Done и CI/CD

**Краткий документ (~60 строк)** — критерии готовности и проверки.

---

## 🎯 Definition of Done (DoD) для задачи

Задача завершена, когда:

- [ ] Код написан и соответствует стилю проекта
- [ ] Unit-тесты проходят (>80% coverage)
- [ ] Integration-тесты на fixture структурах проходят
- [ ] Документация актуализирована
- [ ] KANBAN статус обновлён (Todo → Done)
- [ ] PR создан и ревью пройдено
- [ ] Security review (для delete-операций)

---

## 🔧 CI/CD Pipeline

### GitHub Actions матрица:

| OS | Версия | Проверки |
|----|--------|----------|
| Windows | latest | cargo test, clippy, fmt |
| macOS | latest | cargo test, clippy, fmt |
| Linux | Ubuntu LTS | cargo test, clippy, fmt |

### Проверки в CI:

```yaml
- cargo fmt --check
- cargo clippy -- -D warnings
- cargo test --all-features
- cargo doc --no-deps
```

### Performance gates:

- Сканирование 1M files < 15 сек
- RAM < 500 МБ при 1M files
- Treemap открытие < 1 сек
- `scripts/perf-smoke.sh` зелёный на release-сборке (scan/top/export/
  snapshot/cleanup, порог времени и валидация JSON)
- Security review удаления: `docs/SECURITY-REVIEW.md` без открытых High/Critical

---

## 📋 Code Review Checklist

- [ ] Логика удаления подтверждается (gates на месте)
- [ ] Тесты cover edge cases (symlink, hard link, denied access)
- [ ] Performance impact < 10% при масштабировании
- [ ] Документация обновлена (AGENTS.md, CHANGELOG.md)

**Подробнее:** См. [`process/gitflow.md`](../process/gitflow.md) для веток и [`safety/gates.md`](../safety/gates.md) для безопасности.

---

**Last updated:** 2026-12-03
