# 🖥️ Scanner Core Skill — Параллельное сканирование

## Описание

Навык для модуля сканирования диска с поддержкой:
- Параллельного чтения (tokio::spawn)
- Отмены операций (CancelToken)
- Адаптации под FAT32/NTFS/exFAT

---

## Структура

```
crates/diskravel-scanner/src/
├── lib.rs            // Параллельный сканер
├── progress.rs       // Прогресс бар сканирования
├── adaptors/
│   ├── linux.rs      // ext4, btrfs, xfs
│   ├── windows.rs    // NTFS, FAT32
│   └── macos.rs      // APFS, HFS+
└── errors.rs         // Ошибки сканирования
```

---

## Параллельное сканирование

```rust
pub struct ParallelScanner {
    workers: usize,        // Количество воркеров (по умолчанию 8)
    buffer_size: usize,    // Буфер для результатов
}

impl ParallelScanner {
    pub async fn scan(&self, path: &Path) -> Result<ScanResult> {
        let mut scanner = WorkerPool::new(self.workers);
        
        for entry in self.walk_dir(path)? {
            if let Ok(metadata) = fs::metadata(&entry).await {
                // Parallel processing of multiple directories
                tasks.push(Task::spawn(
                    self.process_file(&entry, &metadata),
                    cancel.child_token()
                ));
            }
        }
        
        Ok(tasks.await.collect())
    }
}
```

---

## Адаптация под файловые системы

| FS | Особенности | Adbater |
|----|-------------|---------|
| ext4 (Linux) | Журнал, symlinks | `walk_dir` с поддержкой hard links |
| NTFS (Windows) | MFT index, EFS encrypt | Чтение через Windows API |
| APFS (macOS) | Encrypted volumes | Скрытие защищенных файлов |
| FAT32/exFAT | Нет journaling | Простой traversal без оптимизаций |

---

## Отмена операций

```rust
pub async fn scan(
    paths: Vec<PathBuf>,
    cancel: CancellationToken
) -> Result<ScanResult> {
    
    let mut scanner = ParallelScanner::new();
    let (tx, rx) = mpsc::channel::<FileEntry>();
    
    // Запуск параллельных задач сканирования
    for path in &paths {
        tokio::spawn(
            async move {
                if cancel.is_cancelled() { return Err(Cancelled); }
                process_dir(path, &tx).await;
            }
        );
    }
    
    Ok(rx.await.collect())
}
```

---

## Источники

- [AGENTS.md](../.agents/AGENTS.md) — архитектура агентов  
- [workflow.md](../.agents/workflow.md) — маршрутизация между агентами

**Status**: `Draft` | **Last updated**: 2026-12-01
