# 🗑️ Delete Safety Skill — Безопасное удаление с gates

## Описание

Навык, который обеспечивает, что удаление происходит безопасно, подтверждено и соответствует правилам проекта (ACL/Rules).

---

## Основные механизмы (Gates)

1. **`PathValidation`**: Блокировка системных путей. (Использует `security-gates.md`).
2. **`ConfirmationGate`**: Проверка размера ( > 100MB) и явное подтверждение от пользователя.
3. **`RestoreToTrash`**: По умолчанию удаление в системную корзину.
4. **`DryRun`**: Обязательная стадия предпросмотра.

---

## Логика удаления

```rust
pub async fn delete_item(path: &Path, mode: DeleteMode, cancel: CancellationToken) -> Result<OperationResult> {
    // 1. Check Gates (Combined check)
    if !can_delete(&path, &mode)? {
        return Err(OperationError::PermissionDenied);
    }
    
    if requires_confirmation(&path) && !confirmation_given() {
        // Pause flow for user confirmation
        return Err(OperationError::ConfirmationRequired);
    }

    // 2. Dry Run Preview
    let preview = run_dry_run(path).await?;
    if !show_preview_and_confirm(&preview)? {
        return Ok(OperationResult::Cancelled);
    }

    // 3. Execution
    let result = match mode {
        DeleteMode::Trash => {
            restore_to_trash(path, cancel).await?
        }
        DeleteMode::Permanent => {
            permanent_delete(path, cancel).await?
        }
    };
    
    // 4. Logging
    log_operation(path, &result)?;

    Ok(OperationResult::Success)
}
```

---

## Enum и Типы

```rust
pub enum DeleteMode {
    Trash,       // По умолчанию, в системную корзину
    Permanent,   // Полное стирание
    Skip          // Отмена операции
}

pub enum OperationError {
    PermissionDenied,
    ConfirmationRequired,
    SystemPathBlocked,
    Cancelled,
}

pub struct OperationResult {
    pub success: bool,
    pub message: String,
    pub affected_size: u64,
}
```

---

## Источники

- [workflow.md](../.agents/workflow.md) — маршрутизация между агентами
- [security-gates.md](../.agents/security-gates.md) — качество-гейты

**Status**: `Draft` | **Last updated**: 2026-12-01
