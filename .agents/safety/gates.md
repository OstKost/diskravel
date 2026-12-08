# 🛡️ Security Gates — Качество-гейты Diskravel

## Обязательные gates для MVP

### 1. path-validation (Блокировка системных путей)

```rust
const SYSTEM_PATHS: &[&str] = &[
    "C:\\Windows", "/System", "/usr", "/bin", "/etc"
];

fn is_system_path(path: &Path) -> bool {
    SYSTEM_PATHS.iter().any(|s| path.to_string_lossy().contains(*s))
}
```

**Где проверяется:** `delete-agent` перед удалением

### 2. confirmation-gate (Подтверждение удаления >100MB)

```rust
fn requires_confirmation(path: &Path) -> bool {
    let size = get_size(path).unwrap_or(0);
    size > 100 * 1024 * 1024  // 100 MB
}
```

**UI:** Dialog с кнопками "Удалить" / "Отмена"  
**CLI:** Флаг `--yes` для пропуска подтверждения

### 3. trash-by-default (Автопереключение на корзину)

```rust
pub enum DeleteMode {
    Trash(String),        // В корзину (default)
    Permanent             // Постоянно без корзины
}
```

**Windows:** `Recycle Bin` + `Empty Recycle Bin`  
**macOS:** `Trash` + `Empty Trash` flag

### 4. dry-run-first (Предпросмотр удаления)

GUI: Показать список файлов с итоговым размером перед подтверждением  
CLI: Флаг `--dry-run` выводит предпросмотр без действий

### 5. permission-check (Проверка прав доступа)

```rust
fn check_permissions(path: &Path) -> Result<(), Error> {
    let meta = std::fs::metadata(path)?;
    // Проверить read/execute permissions
    if !meta.is_file() && !meta.permissions().readonly() {
        warn!("Non-readable directory, skipping");
    }
    Ok(())
}
```

**Где проверяется:** `scanner-agent` при инициализации

---

## Блок-лист системных путей

| Путь | Причина блокировки |
|------|-------------------|
| `C:\Windows` | Критичные системные файлы Windows |
| `/System` | Системная директория macOS |
| `/usr`, `/bin` | Пользовательские утилиты Unix |
| `/proc`, `/sys` | Файловая система ядра Linux |

---

## Flow удаления с gates

```
┌──────────────┐
│ User selects │
│ files to     │
│ delete       │
└──────┬───────┘
       ▼
┌─────────────────────┐
│ 1. Calculate size   │
└──────┬──────────────┘
       ▼
┌─────────────────────┐
│ 2. Check gates:     │
│    - System paths   │
│    - Confirmation   │
│    - Trash mode     │
└──────┬──────────────┘
       ▼
┌─────────────────────┐
│ 3. Dry-run preview  │
└──────┬──────────────┘
       ▼
┌─────────────────────┐
│ 4. Confirm dialog   │
└──────┬──────────────┘
       ▼
┌─────────────────────┐
│ 5. Delete to trash  │
└──────┬──────────────┘
       ▼
┌─────────────────────┐
│ 6. Log operation    │
└─────────────────────┘
```

---

## Обработка ошибок

| Ошибка | Действие агента |
|--------|-----------------|
| `SystemPathBlocked` | Блокировка с объяснением причины |
| `ConfirmationRequired` | Показ диалога подтверждения |
| `PermissionDenied` | Пропуск файла, логирование предупреждения |
| `Cancelled` | Прервать токеном отмены, сохранить partial result |

---

## Источники

- [process/workflow.md](../process/workflow.md) — маршрутизация между агентами  
- [architecture.md](../architecture.md) — архитектура агентов

**Status**: `Draft` | **Last updated**: 2026-12-01
