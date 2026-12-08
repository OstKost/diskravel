# Установка Diskravel

Diskravel распространяется как набор из трёх исполняемых файлов:

| Бинарник | Интерфейс |
|---|---|
| `diskravel` | CLI: `scan`, `top`, `export`, `delete`, `cleanup`, `snapshot` |
| `diskravel-tui` | интерактивный терминальный интерфейс |
| `diskravel-gui` | desktop-приложение на Tauri 2 |

Текущая версия — **1.0.0**. Анализ и preview никогда не изменяют файловую
систему; удаление всегда требует явного подтверждения.

## 1. Требования

| Компонент | Минимум |
|---|---|
| ОС | Windows 10/11, macOS 12+, Linux x86_64/aarch64 |
| Rust (сборка из исходников) | 1.85+ (edition 2021) |
| Диск | ~300 МБ для debug-сборки, ~60 МБ для release-бинарников |
| GUI на Linux | WebKitGTK 4.1 и GTK 3 |
| GUI на Windows | WebView2 (есть в Windows 11; для Windows 10 — Evergreen Runtime) |

TUI и CLI не требуют графических библиотек. Для GUI на Linux нужны системные
пакеты, перечисленные ниже.

## 2. Готовые сборки

1. Откройте [Releases](https://github.com/OstKost/diskravel/releases).
2. Скачайте архив для вашей ОС:
   - `diskravel-Linux.tar.gz`
   - `diskravel-macOS.tar.gz`
   - `diskravel-Windows.zip`
3. Проверьте контрольную сумму из `diskravel-<OS>-SHA256SUMS.txt`:

   ```bash
   sha256sum -c diskravel-Linux-SHA256SUMS.txt   # Linux
   shasum -a 256 -c diskravel-macOS-SHA256SUMS.txt  # macOS
   ```

4. Распакуйте архив и положите бинарники в каталог из `PATH`.

### macOS

```bash
tar -xzf diskravel-macOS.tar.gz
sudo install -m 0755 diskravel diskravel-tui diskravel-gui /usr/local/bin/
```

Сборки 1.0 подписываются Developer ID, если в CI задан сертификат
(`docs/RELEASE.md`). Если Gatekeeper блокирует запуск, разрешите файл явно:

```bash
xattr -d com.apple.quarantine /usr/local/bin/diskravel
xattr -d com.apple.quarantine /usr/local/bin/diskravel-tui
xattr -d com.apple.quarantine /usr/local/bin/diskravel-gui
```

Для чтения защищённых каталогов (`~/Library`, `~/Documents`, `~/Desktop`,
`~/Downloads`, внешних дисков) выдайте терминалу или GUI доступ в
**System Settings → Privacy & Security → Full Disk Access**.

### Linux

```bash
tar -xzf diskravel-Linux.tar.gz
install -m 0755 diskravel diskravel-tui diskravel-gui ~/.local/bin/
```

Убедитесь, что `~/.local/bin` есть в `PATH`:

```bash
echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.profile
. ~/.profile
```

Для GUI установите WebKitGTK:

```bash
# Debian / Ubuntu
sudo apt-get update
sudo apt-get install -y libwebkit2gtk-4.1-dev libayatana-appindicator3-dev \
  librsvg2-dev libgtk-3-0

# Fedora
sudo dnf install webkit2gtk4.1-devel libappindicator-gtk3-devel librsvg2-devel

# Arch
sudo pacman -S webkit2gtk-4.1 libappindicator-gtk3 librsvg
```

Если бинарник собран на другой версии glibc, соберите проект из исходников
(раздел 3).

### Windows

1. Распакуйте `diskravel-Windows.zip`.
2. Переместите `diskravel.exe`, `diskravel-tui.exe`, `diskravel-gui.exe` в
   каталог, например `%USERPROFILE%\bin`.
3. Добавьте каталог в `PATH`:

```powershell
[Environment]::SetEnvironmentVariable(
  "Path",
  "$env:USERPROFILE\bin;" + [Environment]::GetEnvironmentVariable("Path", "User"),
  "User"
)
```

4. Для GUI установите
   [WebView2 Evergreen Runtime](https://developer.microsoft.com/microsoft-edge/webview2/),
   если его ещё нет (Windows 11 включает его по умолчанию).
5. SmartScreen может предупредить о неподписанном приложении: **More info →
   Run anyway**.

Для сканирования системных каталогов запустите терминал от имени
администратора. Diskravel не требует прав администратора для обычных
пользовательских каталогов.

## 3. Сборка из исходников

### 3.1. Установите Rust

```bash
# macOS / Linux
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"

# Windows (PowerShell)
winget install Rustlang.Rustup
```

Проверьте версию:

```bash
rustc --version   # 1.85 или новее
cargo --version
```

### 3.2. Системные зависимости

**Debian / Ubuntu**

```bash
sudo apt-get update
sudo apt-get install -y build-essential pkg-config libssl-dev \
  libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf
```

**Fedora**

```bash
sudo dnf install gcc gcc-c++ make pkgconf-pkg-config openssl-devel \
  webkit2gtk4.1-devel libappindicator-gtk3-devel librsvg2-devel patchelf
```

**Arch**

```bash
sudo pacman -S base-devel pkgconf openssl webkit2gtk-4.1 \
  libappindicator-gtk3 librsvg patchelf
```

**macOS** — только Command Line Tools:

```bash
xcode-select --install
```

**Windows** — [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)
с рабочей нагрузкой **Desktop development with C++** (MSVC, Windows SDK). Rust
использует toolchain `stable-x86_64-pc-windows-msvc`.

### 3.3. Сборка

```bash
git clone https://github.com/OstKost/diskravel.git
cd diskravel

# Проверка
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo doc --workspace --no-deps

# Release-бинарники
cargo build --release
```

Результаты:

```text
target/release/diskravel
target/release/diskravel-tui
target/release/diskravel-gui       # .exe на Windows
```

Можно собрать только нужные приложения:

```bash
cargo build --release -p diskravel-cli -p diskravel-tui
cargo build --release -p diskravel-gui
```

Для разработки GUI без Node.js/bundler:

```bash
cargo run -p diskravel-gui
```

Фронтенд лежит в `apps/gui/dist` (`index.html`, `main.js`, `style.css`,
`locales/`).

## 4. Проверка установки

```bash
diskravel --version
diskravel --help
diskravel-tui --help
diskravel scan ~/Projects -n 5
diskravel cleanup ~/Projects --profile developer --json
```

Ожидаемые результаты:

- `diskravel --help` перечисляет команды `scan`, `top`, `export`, `delete`,
  `cleanup`, `snapshot`;
- скан печатает итоговый размер, число файлов и top-N;
- `cleanup --json` возвращает валидный JSON с полем `candidates`;
- TUI открывает treemap и список файлов;
- GUI показывает стартовый экран и переключатель языка **RU/EN**.

## 5. Первый запуск GUI

```bash
diskravel-gui
# или из исходников
cargo run -p diskravel-gui
```

![Стартовый экран Diskravel](images/gui-start.png)

По умолчанию GUI использует язык системы (русский или английский). Язык
переключается кнопкой **RU/EN** в верхней панели и запоминается в
`localStorage`.

## 6. Обновление

- **Готовые сборки:** скачайте новый архив из Releases и замените бинарники.
- **Из исходников:**

```bash
git pull --ff-only
cargo build --release
```

Снапшоты и JSON-отчёты формата `1.x` совместимы внутри минорной версии.
Формат снапшота содержит версию и поле `tool`; при несовместимом изменении
версия будет увеличена.

## 7. Удаление

Удалите бинарники из `PATH`. Пользовательские данные Diskravel:

| ОС | Каталог |
|---|---|
| Linux | `~/.local/share/diskravel/` |
| macOS | `~/Library/Application Support/diskravel/` |
| Windows | `%LOCALAPPDATA%\diskravel\` |

Там находится журнал удалений `delete-journal.jsonl`. GUI также хранит
настройки языка, темы и последние сканы в `localStorage` webview; они удаляются
вместе с профилем приложения.

## 8. Проблемы?

Смотрите [FAQ и troubleshooting](FAQ.md) и
[CONTRIBUTING.md](../CONTRIBUTING.md). Воспроизводимый баг можно отправить в
[Issues](https://github.com/OstKost/diskravel/issues).
