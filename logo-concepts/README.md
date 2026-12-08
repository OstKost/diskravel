# Diskravel — иконка приложения

Финальный знак — **06 Solid Rings**: три сплошных кольца с разрывами,
мятный и синий акценты на тёмно-синем фоне. Читается от 16 px до 1024 px,
без текста.

| Файл | Роль |
|---|---|
| `06-solid-rings.svg` | **Финальная иконка** (исходник 1024×1024) |
| `10-dot-matrix.svg` | Альтернатива: только точки в концентрических кольцах |

Палитра: `#060B18` (фон), `#4EE7C4` (мятный), `#0F7BFF` (синий).

## Готовые размеры

Экспортированные иконки лежат в `../apps/gui/icons/`:
`32x32.png`, `64x64.png`, `128x128.png`, `128x128@2x.png`, `icon.png` (512),
`icon.ico`, `icon.icns`. Они подключены в `apps/gui/tauri.conf.json`.

## Просмотр и пересборка

Откройте `index.html` (или `preview.png`) — там SVG и превью в 16/32/64 px.

```sh
node _generate.mjs
```

Обновить иконки Tauri после правок:

```sh
npx @tauri-apps/cli@2 icon 06-solid-rings.svg --output /tmp/diskravel-icons
cp /tmp/diskravel-icons/{32x32.png,64x64.png,128x128.png,128x128@2x.png,icon.png,icon.ico,icon.icns} ../../apps/gui/icons/
```
