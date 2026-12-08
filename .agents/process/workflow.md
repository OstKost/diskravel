# 🔄 Workflow — Маршрутизация между агентами Diskravel

**Модульный документ** — используйте только для задач, связанных с маршрутизацией.

---

## 🎯 Обзор маршрутизации

Агенты кооперируются вокруг общего ядра Rust:

```
GUI/TUI → Scanner Agent → Index Agent → Visual Agent
         ↓              ↓               ↓
     Delete Agent ←─── Report Agent  Config Agent
```

### Типы запросов (AgentRequest):

| Запрос | Описание | От кого | Кому |
|--------|----------|---------|------|
| `Scan(paths)` | Сканирование путей | GUI/TUI/CLI | Scanner |
| `LoadSnapshot(uuid)` | Загрузить снапшот | Visual/Index | Index |
| `PrepareTreemap(node)` | Treemap по узлу | GUI | Visual |
| `SafeDelete(path, mode)` | Удаление с gates | GUI/CLI | Delete |

---

## 🌐 Шлюзы передачи данных (AgentGateway)

```rust
pub struct AgentGateway {
    request: AgentRequest,            // Входной запрос
    validate: fn(&Self) -> Result<(), Error>,  // Валидация
    execute: fn(Self) -> AgentResponse,   // Выполнение
    response: AgentResponse,           // Результат
}
```

### Примеры рабочих процессов

1. **Сканирование:** GUI → scanner-agent → index-agent → visual-agent
2. **Удаление:** SafeDelete с gate-проверкой (system paths, confirmation)
3. **Отчёты:** CLI → report-agent → JSON/CSV/MHTML

**Подробнее:** См. [`security-gates.md`](../safety/gates.md) для gates и [`quality/docting.md`](../quality/docting.md) для DoD.

---

**Last updated:** 2026-12-02
