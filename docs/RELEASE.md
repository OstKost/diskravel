# Release 1.1 — чек-лист и процесс

Документ описывает, как из тега `v1.1.0` получается проверяемый релиз для
Windows, macOS и Linux, как включить подписание и как проверить артефакты.

## 1. Что входит в релиз

| Артефакт | Содержимое |
|---|---|
| `diskravel-Linux.tar.gz` | `diskravel`, `diskravel-tui`, `diskravel-gui`, README, CHANGELOG, лицензии, `SHA256SUMS.txt` |
| `diskravel-macOS.tar.gz` | то же, с подписью Developer ID при наличии сертификата |
| `diskravel-Windows.zip` | то же, с подписью Authenticode при наличии сертификата |
| `diskravel-<OS>-SHA256SUMS.txt` | SHA-256 самого архива |

Бинарники собираются командой

```bash
cargo build --release --locked -p diskravel-cli -p diskravel-tui -p diskravel-gui
```

`--locked` гарантирует, что CI использует ровно `Cargo.lock` из тега.

## 2. Чек-лист перед тегом

- [ ] `Cargo.toml` (`workspace.package.version`) и
      `apps/gui/tauri.conf.json` содержат `1.1.0`.
- [ ] `CHANGELOG.md` содержит раздел `## [1.1.0]` с датой и без `Unreleased`.
- [ ] `cargo fmt --all -- --check` проходит.
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` проходит.
- [ ] `cargo test --workspace` проходит (включая security- и locale-тесты).
- [ ] `scripts/perf-smoke.sh` проходит на release-сборке.
- [ ] `docs/SECURITY-REVIEW.md` актуален; новых находок нет.
- [ ] README, INSTALLATION и FAQ не называют версию alpha.
- [ ] CI зелёный на `main`.

## 3. Тег и публикация

```bash
git tag -a v1.1.0 -m "Diskravel 1.1.0"
git push origin v1.1.0
```

Тег запускает job `release` в `.github/workflows/ci.yml`:

1. собирает три бинарника на каждой ОС;
2. опционально подписывает их;
3. упаковывает архив с лицензиями и внутренним `SHA256SUMS.txt`;
4. создаёт GitHub Release и загружает архив и внешнюю контрольную сумму.

## 4. Landing page

`docs/index.html` — самодостаточная страница без внешних зависимостей.
Workflow `.github/workflows/pages.yml` публикует каталог `docs/` при изменениях
в `main`. В настройках репозитория **Settings → Pages → Build and deployment**
источником должен быть выбран **GitHub Actions**.

Страница ссылается на `README.md`, `INSTALLATION.md`, `RELEASE.md` и
`SECURITY-REVIEW.md`, поэтому публикуется вместе с документацией.

## 5. Подписание

Подписание включается автоматически, если заданы секреты репозитория. Без них
шаг пропускается, и релиз остаётся неподписанным — CI не падает.

### macOS (Developer ID Application)

| Секрет | Значение |
|---|---|
| `APPLE_CERTIFICATE_P12` | base64 от `.p12` сертификата Developer ID |
| `APPLE_CERTIFICATE_PASSWORD` | пароль `.p12` |
| `APPLE_SIGNING_IDENTITY` | например `Developer ID Application: Name (TEAMID)` |

Job импортирует сертификат во временную keychain и подписывает бинарники с
`--options runtime --timestamp`.

Нотаризация выполняется вручную или отдельным шагом при наличии
`APPLE_ID`, `APPLE_TEAM_ID` и `APPLE_APP_PASSWORD`:

```bash
ditto -c -k --keepParent dist/diskravel-1.1.0-macos.zip notarize.zip
xcrun notarytool submit notarize.zip --apple-id "$APPLE_ID" \
  --team-id "$APPLE_TEAM_ID" --password "$APPLE_APP_PASSWORD" --wait
```

### Windows (Authenticode)

| Секрет | Значение |
|---|---|
| `WINDOWS_CERTIFICATE_PFX` | base64 от `.pfx` |
| `WINDOWS_CERTIFICATE_PASSWORD` | пароль `.pfx` |

Job импортирует сертификат во временный файл и вызывает `signtool sign` с
timestamp-сервером DigiCert.

## 6. Проверка скачанного релиза

```bash
# Linux
sha256sum -c diskravel-Linux-SHA256SUMS.txt

# macOS
shasum -a 256 -c diskravel-macOS-SHA256SUMS.txt

# Внутри архива
cd dist && shasum -a 256 -c SHA256SUMS.txt
```

Для подписанных сборок:

```bash
# macOS
codesign --verify --deep --strict --verbose=2 ./diskravel
spctl --assess --type execute --verbose ./diskravel

# Windows (PowerShell)
Get-AuthenticodeSignature .\diskravel.exe | Format-List
```

## 7. Performance и stability

`scripts/perf-smoke.sh` создаёт синтетическое дерево (по умолчанию 20 000
файлов в 200 каталогах), трижды запускает `scan` и выполняет `top`, `export`
во всех четырёх форматах, `snapshot save/diff` и `cleanup --json`.

```bash
cargo build --release --locked -p diskravel-cli
scripts/perf-smoke.sh

# Более крупный прогон
FILES=100000 DIRS=500 MAX_SECONDS=30 RUNS=5 scripts/perf-smoke.sh
```

Порог по умолчанию — 60 секунд на команду. Скрипт возвращает ненулевой код,
если команда падает, превышает порог или выдаёт невалидный JSON.

Ориентиры для 1.1 (машина разработчика, release-сборка):

| Метрика | Цель |
|---|---|
| Обход ~40 000 файлов | < 1 с |
| Задержка отмены | < 100 мс |
| Открытие treemap (GUI) | < 1 с |
| Память при 1M файлов | < 500 МБ |
| Повторные прогоны | без роста памяти и ошибок |

Расширенный gate «1M файлов < 15 с» проверяется отдельно на референсном
железе: генерация такого дерева не входит в каждый CI-прогон.

## 8. Закрытая бета

Бета идёт после зелёного `v1.1.0-rc.1` и до финального тега.

| Шаг | Критерий выхода |
|---|---|
| Установка на чистых Windows 10/11, macOS 12+/Apple Silicon, Ubuntu 24.04 | запуск CLI, TUI и GUI без недостающих зависимостей |
| Сканирование реальных дисков | нет паник, частичные результаты при отказе в доступе |
| Удаление в корзину и permanent на тестовых файлах | gates срабатывают, журнал пишется |
| Cleanup и снапшоты | preview не меняет ФС, diff корректен |
| Crash-free сессии | > 99% |
| Сбор обратной связи | нет P0/P1 дефектов в течение 5 дней |

Перед публикацией стабильного тега все P0/P1 из беты закрыты; P2 переносятся
в milestone 1.1.

## 9. Откат

Если релиз сломан:

1. пометить GitHub Release как pre-release и убрать бинарники;
2. выпустить `v1.1.1` из hotfix-ветки;
3. обновить CHANGELOG и README, не переписывая историю тега.
