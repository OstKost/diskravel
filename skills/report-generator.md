# 📊 Report Generator Skill — Генерация отчётов

## Описание

Навык, который агрегирует данные, полученные от `scanner-agent`, `index-agent` и `delete-agent`, и форматирует их в стандартные, удобные для пользователя или машины отчеты.

---

## 📊 Структура данных

Отчет должен содержать:
1. Общие статистики (Total Size, File Count).
2. Распределение по категориям (Cache, Logs, UserData).
3. Детализация удаленных элементов (`DeletionRecord`).
4. Список файлов, которые можно проанализировать (Index references).

```rust
pub struct ScanReport {
    pub source_path: String,
    pub total_files: usize,
    pub total_size: u64,
    pub statistics: HashMap<String, usize>, // {category: count}
    pub deletion_summary: Vec<DeletionRecord>,
    pub file_list: Vec<FileEntry>,
}

pub struct DeletionRecord {
    pub path: PathBuf,
    pub size: u64,
    pub reason: String, // e.g., "User requested", "Auto-delete policy"
}
```

---

## Форматы генерации

### 1. JSON Report (Machine Readable)
*   **Использование:** Интеграция с CI/CD, аналитические платформы.
*   **Содержание:** Максимально детализированная структура, позволяющая машине понять каждый аспект.
*   **Функция:** `export_to_json(report: &ScanReport) -> String`

### 2. CSV Report (Tabular Data)
*   **Использование:** Импорт в Excel/Google Sheets.
*   **Содержание:** Горизонтально или вертикально выложенные данные (например, `[Path, Size, Category, DeletionStatus]`).
*   **Функция:** `export_to_csv(report: &ScanReport, columns: &[&str]) -> String`

### 3. HTML/Markdown Report (Human Readable)
*   **Использование:** Финальный отчёт для пользователя.
*   **Содержание:** Сводная таблица, графики (Treemap/Pie Chart), текстовое описание, секция "Риски и рекомендации".
*   **Функция:** `generate_human_readable(report: &ScanReport) -> String`

---

## Процесс генерации

```rust
pub fn generate_report(report: &ScanReport, format: ReportFormat) -> Result<String> {
    match format {
        ReportFormat::Json => export_to_json(report),
        ReportFormat::Csv => export_to_csv(report, &["path", "size", "category"]),
        ReportFormat::Html => generate_human_readable(report),
    }
}
```

---

## Источники

- [AGENTS.md](../.agents/AGENTS.md) — архитектура агентов
- [skills/scanner-core.md](./scanner-core.md) — сканирование FS

**Status**: `Draft` | **Last updated**: 2026-12-01
