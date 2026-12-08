# 🎨 Visual Agent

**Краткий документ (~35 строк)** — treemap/sunburst визуализация.

---

## 📦 Ответственность

- **Treemap:** Canvas API + squarified layout
- **Sunburst:** Концентрическая диаграмма
- **Интерактивность:** Зум, pan, tooltip с деталями

## 🔗 Основные ссылки

| Документ | Описание | Размер |
|----------|----------|--------|
| [INDEX.md](../INDEX.md) | Entry point проекта | ~20 строк |
| [`TASKS/03-treemap.json`](../../TASKS/03-treemap.json) | Задачи treemap | — |
| `skills/treemap.tsx` | Canvas компоненты | — |

## 📝 Основные требования (из PRD раздел 7):

- Treemap: площадь прямоугольника ∝ размеру каталога
- Зум по выбранному узлу
- Цветовая кодировка по типу, возрасту, расширению
- Tooltip с полным путём и деталями

**Подробнее:** См. [`skills/visual-model.md`](../../skills/) и `skills/treemap.tsx` для UI компонентов.

---

**Last updated:** 2026-12-03
