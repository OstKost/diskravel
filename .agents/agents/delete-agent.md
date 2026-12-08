# 🗑️ Delete Agent

**Краткий документ (~40 строк)** — безопасное удаление с gates.

---

## 📦 Ответственность

- **Удаление:** корзина Windows/macOS/Linux (по умолчанию)
- **Gates:** path-validation, confirmation-gate, dry-run-first
- **Risk scoring:** системные пути, файлы под монтировкой

## 🔗 Основные ссылки

| Документ | Описание | Размер |
|----------|----------|--------|
| [INDEX.md](../INDEX.md) | Entry point проекта | ~20 строк |
| [`TASKS/08-delete.json`](../../TASKS/08-delete.json) | Задачи удаления | — |
| `safety/gates.md` | Gates и блок-листы | ~80 строк |

## 📝 Основные gates (из PRD раздел 8):

| Gate | Описание | Где проверяется |
|------|----------|-----------------|
| `path-validation` | Блокировка системных путей | delete-agent |
| `confirmation-gate` | Подтверждение удаления >100MB | UI dialog |
| `dry-run-first` | Предпросмотр перед удалением | GUI/TUI |

**Blocklist:** `/System`, `C:\Windows`, `/usr`, `/etc`, `/bin`, `/sbin`

**Подробнее:** См. [`TASKS/09-perm-delete.json`](../../TASKS/09-perm-delete.json) и [`skills/delete-safety.md`](../../skills/) для деталей.

---

**Last updated:** 2026-12-02
