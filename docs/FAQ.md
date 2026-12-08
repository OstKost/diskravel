# FAQ и troubleshooting

Ответы на частые вопросы по установке, сканированию, GUI, удалению, очистке и
снапшотам. Если проблемы нет в списке, приложите вывод `diskravel --version`,
ОС, команду и полный текст ошибки в
[Issue](https://github.com/OstKost/diskravel/issues).

## Установка и сборка

### `cargo: command not found`

Rust не установлен или `~/.cargo/bin` отсутствует в `PATH`:

```bash
source "$HOME/.cargo/env"
rustc --version
```

На Windows перезапустите терминал после `winget install Rustlang.Rustup` или
проверьте `%USERPROFILE%\.cargo\bin`.

### `error: linker 'cc' not found` / `link.exe not found`

- Linux: установите `build-essential` (Debian/Ubuntu) или `base-devel` (Arch)
  и `pkg-config`.
- macOS: `xcode-select --install`.
- Windows: установите Visual Studio Build Tools с workload **Desktop
  development with C++** и используйте toolchain MSVC, а не GNU:
  `rustup default stable-x86_64-pc-windows-msvc`.

### Linux: `webkit2gtk-4.1` не найден при сборке GUI

CLI и TUI не требуют WebKit. Для GUI установите пакеты:

```bash
sudo apt-get install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev \
  librsvg2-dev patchelf
```

В старых дистрибутивах доступен только `webkit2gtk-4.0`; проект использует
Tauri 2 и рассчитан на 4.1. Обновите дистрибутив или соберите Tauri с
подходящей версией зависимости.

### macOS: «diskravel cannot be opened because the developer cannot be verified»

Сборка подписана, если релиз собран с сертификатом Developer ID. Для
неподписанного архива снимите quarantine:

```bash
xattr -d com.apple.quarantine /usr/local/bin/diskravel
```

Либо соберите локально: `cargo build --release`.

### Windows: SmartScreen блокирует `.exe`

Нажмите **More info → Run anyway** или соберите бинарник самостоятельно.
Релизы 1.2 подписываются Authenticode при наличии сертификата; наличие подписи
проверяется командой `Get-AuthenticodeSignature .\diskravel.exe`.

### GUI открывается пустым окном

1. Убедитесь, что каталог `apps/gui/dist` существует и содержит `index.html`,
   `main.js`, `style.css`, `locales/en.json`, `locales/ru.json`.
2. Пересоберите GUI: `cargo build -p diskravel-gui`.
3. Проверьте консоль webview (в dev-сборке) на ошибку загрузки локали.
4. На Linux проверьте, что установлен WebKitGTK 4.1 и переменные
   `DISPLAY`/`WAYLAND_DISPLAY` доступны.

### GUI не видит русский язык

Язык выбирается по `navigator.language`, затем кнопкой **RU/EN**. Выбор
хранится в `localStorage` ключом `diskravel-lang`. Если оба файла локали не
загрузились, приложение покажет toast `GUI bridge unavailable`/`cannot load
locales/...`; проверьте наличие `apps/gui/dist/locales/*.json`.

## Сканирование

### «Permission denied» / пропущенные каталоги

Diskravel не падает на `EACCES`, а прикрепляет проблему к записи. Чтобы
прочитать защищённые каталоги:

- macOS: **System Settings → Privacy & Security → Full Disk Access** для
  Terminal/iTerm или `diskravel-gui`;
- Linux: запустите из-под пользователя, имеющего доступ; `sudo` не нужен для
  домашних каталогов;
- Windows: запустите терминал от администратора, если действительно нужно
  читать системные каталоги.

Проверьте счётчики `Issues` и `Skipped` в выводе `scan` или поле
`node.issue.kind` в JSON.

### Сканирование идёт медленно

- Первый скан холодного кэша ОС всегда медленнее.
- Внешние USB/HDD и сетевые ФС ограничены latency, а не CPU.
- Увеличьте `--workers` (например, `--workers 32`) для SSD/NVMe; не
  превышайте разумный предел на сетевых дисках.
- Ограничьте глубину: `--max-depth 3`.
- Для macOS/Windows не включайте `--follow`, если symlink/reparse points не
  нужны.

### Почему размер меньше, чем показывает Finder/Explorer?

`totals.size` — занятое место с учётом дедупликации жёстких ссылок и
файловых клонов, `apparent_size` — логическая сумма. Различия также дают:

- sparse-файлы, сжатие и APFS clones;
- symlink (по умолчанию 0 байт);
- права доступа и пропущенные каталоги;
- разные единицы: Diskravel использует двоичные KiB/MiB/GiB.

### Symlink не учитывается в размере

Это ожидаемо. По умолчанию ссылка не разыменовывается и получает размер 0.
Используйте `--follow`, чтобы учитывать цель, но помните о возможных циклах —
они определяются и помечаются как `loop_detected`.

### Одинаковые файлы занимают больше, чем кажется

Жёсткие ссылки учитываются один раз в `size`; в `apparent_size` — по числу
записей. Дедупликация отключается только через API
(`ScanOptions::dedupe_hard_links = false`), в CLI флага нет.

## TUI

### Вместо интерфейса печатается сводка

TUI автоматически переходит в `--plain`, если `stdout`/`stdin` не терминал
(CI, перенаправление, некоторые SSH-конфигурации). Запускайте в настоящем
терминале или используйте `diskravel-tui --plain` осознанно.

### «Кракозябры» вместо рамок

Терминал не в UTF-8. Установите локаль (`export LANG=en_US.UTF-8` или
`ru_RU.UTF-8`) и шрифт с Unicode, либо запустите с `--ascii`.

### TUI не реагирует на `d`/`D`

Удаление блокируется, если ничего не выбрано/не отмечено, либо план содержит
системный путь. Проверьте статусную строку и подтвердите операцию.

## Удаление

### «refusing to delete: N target(s) match the system-path blocklist»

Это защита, а не баг. Нельзя удалить корень ФС, `/usr`, `/etc`, `/System`,
`C:\Windows`, `C:\Program Files`, домашний каталог целиком и подобные пути.
Удаляйте конкретный кэш/артефакт внутри них, а не сам системный каталог.

### «refusing to delete without confirmation; re-run with --yes»

Stdin не является терминалом (CI, pipe). Для неинтерактивного запуска
добавьте `--yes` после проверки плана через `--dry-run`.

### Требуется фраза `delete permanently`

Permanent-удаление на 10 GiB и больше требует точную фразу:

```bash
diskravel delete /path --permanent --yes --confirm "delete permanently"
```

Для меньших объёмов фраза не нужна, но `y/N` или `--yes` всё равно
обязательны.

### Удаление в корзину не работает

- Linux: нужна поддерживаемая корзина (XDG) и права на неё; в минимальных
  контейнерах корзины может не быть — используйте `--permanent` осознанно.
- macOS/Windows: проверьте права на каталог и антивирус.
- Если корзина недоступна, результат будет `failed` с сообщением; файлы не
  удаляются молча.

### Где журнал удалений?

```text
Linux:   ~/.local/share/diskravel/delete-journal.jsonl
macOS:   ~/Library/Application Support/diskravel/delete-journal.jsonl
Windows: %LOCALAPPDATA%\diskravel\delete-journal.jsonl
```

Переопределить: `--journal FILE`. `--dry-run` журнал не пишет.

### Можно ли восстановить удалённое?

- Trash: да, через корзину ОС.
- Permanent: нет, Diskravel не делает бэкапов. Поэтому permanent — отдельный
  режим с дополнительным подтверждением.

## Очистка (`cleanup`)

### Почему `cleanup` ничего не находит?

- Профиль по умолчанию — `developer`. Попробуйте `--profile all`.
- `--min-size`/`--older-than` могут отфильтровать кандидатов.
- Сканируемый корень сам не является кандидатом.
- Вложенные артефакты внутри найденного `node_modules`/`target` не
  дублируются.
- Файлы с расширениями ищутся только в выбранном профиле (`downloads`,
  `media`).

### `cleanup` предлагает удалить `dist` или `build`, а там нужные файлы

Правила эвристические. Всегда просматривайте preview. Для проекта с ручным
`dist` используйте `--profile downloads`/`media` или удаляйте конкретные пути
через `diskravel delete`.

### `protected` в отчёте — что это?

Путь совпал с blocklist `diskravel-delete`. Он показан для полноты, но не
попадает в `--delete` и не входит в `cleanable_size`.

### Можно ли запускать `cleanup --delete` в CI?

Технически да (`--yes`), но это опасный сценарий. Сначала зафиксируйте
preview и снапшот, затем выполняйте удаление только для конкретного профиля и
`--min-size`. По умолчанию команда ничего не удаляет.

## Снапшоты

### Diff показывает весь диск как «added»/«removed»

Ключ сравнения включает абсолютный путь корня. Если том смонтирован в другом
месте, diff не сможет сопоставить узлы. Сканируйте одинаковый путь или
пересоздайте снапшот после монтирования.

### Файл снапшота очень большой

Снапшот хранит все узлы. Для больших томов используйте `--dirs-only`: останутся
только каталоги, diff будет по директориям, а не по отдельным файлам.

### Diff не показывает изменение каталога, хотя файл вырос

Это by design: изменения файлов объясняют рост родительских каталогов, поэтому
каталоги с ростом/уменьшением скрываются, чтобы не дублировать строки.
Добавленные/удалённые каталоги показываются один раз целиком.

### Совместимы ли снапшоты между версиями?

Внутри `1.x` — да. Формат содержит `tool` и `version`; при несовместимом
изменении схема версионируется. Читайте снапшот той же или более новой версией
Diskravel.

## Разработка

### Какие проверки должны проходить перед PR?

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo doc --workspace --no-deps
node --check apps/gui/dist/main.js
```

### Где документация API?

`docs/API.md` и `cargo doc --workspace --no-deps --open`. README крейтов
описывают детали: `crates/*/README.md`, `apps/*/README.md`.

### Как добавить язык GUI?

Добавьте `apps/gui/dist/locales/<lang>.json` с теми же ключами, что
`en.json`, затем расширьте выбор языка в `setLanguage`. Тест
`apps/gui/tests/locales.rs` проверяет паритет ключей и `data-i18n*`-атрибуты.
