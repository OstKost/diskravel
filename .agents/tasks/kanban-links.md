# 📋 Tasks — Ссылки на KANBAN и задачи MVP

**Краткий документ (~40 строк)** — как работать с задачами.

---

## 📍 Где находятся задачи

| Артефакт | Путь | Описание |
|----------|------|----------|
| **KANBAN board** | [`TASKS/KANBAN.md`](../../TASKS/KANBAN.md) | Статусы Todo/In Progress/Done/Backlog |
| **JSON задачи** | [`TASKS/*.json`](../../TASKS/) | 19 задач MVP с деталями |
| **Скрипт обновления** | `TASKS/scripts/regenerate-kban.sh` | Генерация KANBAN из JSON |

---

## 🔄 Процесс работы с задачами

1. **Todo → In Progress**: Задача взята в работу (одна одновременно)
2. **In Progress → Done**: DoD выполнен, код протестирован
3. **In Progress → Todo**: Задача уперлась в блок/архитектурный вопрос

---

## 📊 Все задачи MVP (19 шт)

| Категория | Задачи | Файлы |
|-----------|--------|-------|
| **Сканирование** | F-01, F-02, F-10, F-11 | 01-scan, 02-index, 10-cancel, 11-progress |
| **Визуализация** | F-03, F-04, F-05 | 03-treemap, 04-nav, 05-sort |
| **Поиск** | F-06, F-07 | 06-search, 07-filters |
| **Удаление** | F-08, F-09 | 08-delete, 09-perm-delete |
| **Экспорт** | F-12 | 12-export |
| **Интерфейсы** | F-13, F-14 | 13-cli, 14-tui |
| **Инфраструктура** | F-15, CI, docs, UI | 15-cross-platform, 16-ci, 17-monorepo, 18-docs, 19-ui-design |

---

## 🎯 Текущая фаза

**Etap 1: Core Scanner** — задачи 01, 02, 10, 11, 15.

**Подробнее:** См. [`TASKS/KANBAN.md`](../../TASKS/KANBAN.md) для полной таблицы и roadmap.

---

**Last updated:** 2026-12-03
