# 💻 CLI Agent

**Краткий документ (~30 строк)** — командная строка, скрипты.

---

## 📦 Ответственность

- **CLI:** clap для subcommands (`scan`, `top`, `export`)
- **Форматы:** JSON, CSV, Markdown отчёты
- **CI/CD:** Автоматизация в пайплайнах

## 🔗 Основные ссылки

| Документ | Описание | Размер |
|----------|----------|--------|
| [INDEX.md](../INDEX.md) | Entry point проекта | ~20 строк |
| [`TASKS/13-cli.json`](../../TASKS/13-cli.json) | CLI задачи MVP | — |
| `process/workflow.md` | Маршрутизация запросов | ~50 строк |

## 📝 Основные команды

```bash
diskravel scan <path>          # Сканирование
diskravel top <path>           # Топ-N файлов
diskravel export <output>      # Экспорт в JSON/CSV
diskravel clean --dry-run      # Предпросмотр удаления
```

**Подробнее:** См. [`skills/report-generator.md`](../../skills/) для отчётов и PRD раздел 13 CLI требования.

---

**Last updated:** 2026-12-02
