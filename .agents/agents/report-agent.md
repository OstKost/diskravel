# 📝 Report Agent

**Краткий документ (~30 строк)** — JSON/CSV/MHTML отчёты.

---

## 📦 Ответственность

- **Экспорт:** JSON (полный), CSV (для Excel), Markdown, HTML
- **Отчёты:** сравнение снапшотов, новые/исчезнушие каталоги
- **Форматы:** на выбор пользователя через CLI флаг `--format`

## 🔗 Основные ссылки

| Документ | Описание | Размер |
|----------|----------|--------|
| [INDEX.md](../INDEX.md) | Entry point проекта | ~20 строк |
| [overview.md](../overview.md) | Обзор продукта | ~80 строк |
| [`TASKS/12-export.json`](../../TASKS/12-export.json) | Задачи экспорта | — |

## 📝 Основные команды:

```bash
diskravel export /var --format json > report.json
diskravel export /var --format csv > report.csv
diskravel scan /home --diff  # Сравнение со снапшотом
```

**Подробнее:** См. [`skills/report-generator.md`](../../skills/) для реализации отчётов и [`TASKS/12-export.json`](../../TASKS/12-export.json) для задач.

---

**Last updated:** 2026-12-03
