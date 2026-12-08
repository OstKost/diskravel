# ⚙️ Rules Engine Skill — Классификация файлов

## Описание

Навык для определения категорий:
- Каши, логи, временные файлы
- Программное обеспечение
- Персональные данные

---

## Категории и правила

```rust
pub enum Category {
    Cache,           // .cache, tmp, temp
    Logs,            // *.log, journal.log
    TempFiles,       // ~$, .tmp, .swp
    SystemSoftware,  // C:\Windows, /usr/bin
    UserData,        // Documents, Photos, Music
}

pub struct Rule {
    pub name: &'static str,
    pub pattern: Pattern,    // Regex or glob
    pub category: Category,
    pub min_size: u64,       // Мин размер для категоризации
    pub action: Action,      // tag, merge, skip
}

const RULES: &[Rule] = &[
    Rule { name: "Cache", pattern: PatternGlob("*.cache"), category: Category::Cache },
    Rule { name: "Logs", pattern: PatternGlob("*.log"), category: Category::Logs },
    Rule { name: "TempFiles", pattern: PatternGlob("~$*|$.tmp*"), category: Category::TempFiles },
];
```

---

## Применение правил

```rust
pub fn classify_file(&self, path: &Path) -> Result<Category> {
    
    // 1. По имени файла (pattern match)
    for rule in RULES.iter() {
        if rule.pattern.matches(path) {
            return Ok(rule.category.clone());
        }
    }
    
    // 2. По директории (prefix match)
    let path_str = path.to_string_lossy();
    if path_str.starts_with("C:\\Windows\\") {
        return Ok(Category::SystemSoftware);
    }
    
    // 3. Default к категории Unknown
    Ok(Category::Unknown)
}
```

---

## Категории для удаления

| Категория | Можно удалить? | Требует подтверждения |
|-----------|---------------|---------------------|
| Cache | Да | Нет (> 100MB: да) |
| Logs | Да | Нет (по умолчанию в корзину) |
| TempFiles | Да | Нет |
| SystemSoftware | Нет | Блокируется security gate |
| Unknown | С осторожностью | Да, всегда |

---

## Источники

- [AGENTS.md](../.agents/AGENTS.md) — общая архитектура  
- [skills/scanner-core.md](./scanner-core.md) — сканирование  

**Status**: `Draft` | **Last updated**: 2026-12-01
