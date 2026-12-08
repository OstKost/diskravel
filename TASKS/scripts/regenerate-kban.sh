#!/bin/bash
# Rebuild KANBAN table from JSON task files

TASKS_DIR="/Volumes/KingstonM2/Projects/diskravel/TASKS"
OUTPUT="$TASKS_DIR/KANBAN.md"

echo "Generating KANBAN table..."

# Create temp file for sorted data
TEMP_FILE=$(mktemp)

for f in $TASKS_DIR/*.json; do
    name=$(basename "$f")
    content=$(cat "$f")
    
    # Extract title, priority, and id from JSON
    title=$(echo "$content" | grep '"title"' | sed 's/.*: *"\([^"]*\)".*/\1/')
    priority=$(echo "$content" | grep '"priority"' | sed 's/.*: *"\([^"]*\)".*/\1/')
    
    # Add to temp file with pipe separator
    echo "${name}|${title}|${priority}" >> "$TEMP_FILE"
done

# Sort by number prefix in filename (01, 02, ...)
sorted_tasks=$(sort -t'|' -k1 -V "$TEMP_FILE")

# Generate table header
echo "## ⏳ Todo (Список задач MVP)" > "$OUTPUT"
printf "| ID | Задача | Описание | Приоритет | Оценка часов |\n" >> "$OUTPUT"
printf "|----|--------|----------|-----------|--------------|\n" >> "$OUTPUT"

echo "Current tasks in todo:"
while IFS='|' read -r id title priority; do
    # Extract number from filename (01-scan.json -> 01)
    num=$(echo "$id" | grep -oE '^[0-9]+')
    hours="${content:-0}"  # default to 0 if not parsed
    
    printf "| %s | %s | %s | %s | %sh |\n" "$num" "$title" "$priority" "$title" "$hours" >> "$OUTPUT"
done <<< "$sorted_tasks"

# Append In Progress section (currently empty)
cat << 'EOF' >> "$OUTPUT"

---

## 🔨 In Progress (В работе)

| ID | Задача | Описание | Приоритет | Оценка часов |
|----|--------|----------|-----------|--------------|
EOF

# Append Done section (currently empty)
cat << 'EOF' >> "$OUTPUT"

---

## ✅ Done (Завершено)

| ID | Задача | Описание | Приоритет | Оценка часов |
|----|--------|----------|-----------|--------------|
EOF

rm -f "$TEMP_FILE"
echo "Done. KANBAN updated."
