# 📊 Visual Model Skill — Treemap/Sunburst данные

## Описание

Навык для подготовки данных визуализации:
- Treemap (nested boxes)
- Sunburst (radial treemap)
- Top-N список объектов

---

## Структура данных

```rust
#[derive(Serialize, Deserialize)]
pub struct TreemapNode {
    pub name: String,           // C:\Windows\temp
    pub size: u64,              // Размер в байтах
    pub children: Vec<TreemapNode>,
    pub count: usize,           // Количество файлов
}

#[derive(Serialize)]
pub struct TreemapData {
    pub root: TreemapNode,
    pub top_n: Vec<(String, u64)>,  // Топ-50 объектов
    pub total_size: u64,             // Общий размер
    pub file_count: usize,           // Всего файлов
}
```

---

## Генерация treemap

### Алгоритм построения (Top-down quadtree)

```rust
pub fn build_treemap(root: &Path, max_depth: usize) -> TreemapNode {
    
    if root.is_dir() {
        let mut node = TreemapNode {
            name: root.display().to_string(),
            size: 0,
            count: 0,
            children: Vec::new(),
        };
        
        for entry in walk_dir(root) {
            // Parallel scan of subdirectories
            if entry.is_dir() && node.children.len() < max_depth {
                let child = build_treemap(&entry, max_depth);
                node.add_child(child)?;
            }
        }
        
        Ok(node)
    } else {
        Ok(TreemapNode {
            name: root.display().to_string(),
            size: fs::metadata(root)?.len(),
            count: 1,
            children: Vec::new(),
        })
    }
}
```

---

## Sunburst data

Для radial treemap нужна иерархия по углам:

```rust
pub fn prepare_sunburst(&self, root: &Path) -> SunburstData {
    
    let mut hierarchy = Vec::new();
    
    // DFS traversal для построения дерева углов
    self.traverse(root, 0.0, &mut hierarchy);
    
    Ok(SunburstData {
        center: Point::default(),   // Центр диаграммы
        nodes: hierarchy,           // Деревья по углам
        total_size: self.total_size,
    })
}

fn traverse(&self, path: &Path, angle: f32, stack: &mut Vec<SunburstNode>) {
    
    let node = TreemapNode::new(path);
    
    stack.push(node);
    
    // Calculate angle step based on size
    let angle_step = 360.0 / self.file_count as f32;
    
    for child in self.children.iter() {
        traverse(child, angle + angle_step, stack);
    }
}
```

---

## Top-N агрегация

Для быстрой навигации показываем топ-50:

```rust
pub fn get_top_n(&self, limit: usize) -> Vec<TopNode> {
    
    // Flatten tree и собрать все объекты
    let mut all_objects = Vec::new();
    self.flatten(&self.root, &mut all_objects);
    
    // Отсортировка по размеру (спусть)
    all_objects.sort_by(|a, b| b.size.cmp(&a.size));
    
    all_objects.into_iter()
        .take(limit)
        .collect()
}
```

---

## Источники

- [AGENTS.md](../.agents/AGENTS.md) — архитектура агентов  
- [skills/scanner-core.md](./scanner-core.md) — сканирование FS

**Status**: `Draft` | **Last updated**: 2026-12-01
