# Contributing to Diskravel

Спасибо, что хотите помочь проекту! Diskravel — кроссплатформенный анализатор
дискового пространства на Rust. Ниже — минимальный процесс, который позволит
быстро провести изменение от идеи до merge.

## Перед началом

Участвуя в проекте, вы соглашаетесь соблюдать
[Code of Conduct](CODE_OF_CONDUCT.md).

1. Проверьте [открытые issues](https://github.com/OstKost/diskravel/issues) и
   [`TASKS/KANBAN.md`](TASKS/KANBAN.md): возможно, задача уже обсуждается.
2. Для крупных изменений (новая подсистема, удаление, GUI) сначала создайте
   issue с описанием подхода.
3. Для мелких исправлений (опечатки, документация, тесты) можно сразу
   открывать pull request.

## Требования

- Rust 1.85+ (edition 2021).
- `rustfmt` и `clippy`.
- Git с настроенными `user.name` и `user.email`.

## Настройка окружения

```bash
git clone git@github.com:OstKost/diskravel.git
cd diskravel

cargo fetch
cargo test --workspace
```

## Перед отправкой PR

Все команды должны проходить локально:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo doc --workspace --no-deps
```

Если изменение затрагивает поведение сканера, добавьте integration-тест в
`crates/diskravel-scanner/tests/scan.rs`. Для отчётов — тесты в
`crates/diskravel-report`. Для CLI — в `apps/cli/tests/cli.rs`.

## Стиль кода

- Следуйте `rustfmt`; вручную форматирование не правьте.
- Публичные API должны иметь `///`-документацию.
- Ошибки не должны паниковать: используйте `anyhow`/`thiserror` на границах
  приложения и типизированные ошибки внутри библиотек.
- `unsafe` запрещён в большинстве крейтов; в `diskravel-fs` он допускается
  только для небольших аудированных Win32-вызовов и должен быть обоснован
  комментарием.
- Не добавляйте сетевые вызовы, телеметрию и загрузку путей по умолчанию.
- Новые зависимости согласуйте в issue: проект сознательно держит дерево
  зависимостей компактным.

## Коммиты

Используется [Conventional Commits](https://www.conventionalcommits.org/):

```text
feat(scanner): deduplicate hard links by inode
fix(tui): keep cursor inside the filtered list
docs(readme): describe report formats
test(report): cover empty indexes
chore(ci): cache cargo registry
```

Типы: `feat`, `fix`, `docs`, `test`, `refactor`, `perf`, `chore`, `ci`.
Область (`scope`) — по возможности имя крейта или подсистемы.

## Ветки и pull requests

```bash
git switch -c feat/scanner-hard-links
# ... изменения ...
git add .
git commit -m "feat(scanner): ..."
git push -u origin feat/scanner-hard-links
```

В PR укажите:

- что изменено и зачем;
- как проверено (команды, платформа);
- связанные issues (`Closes #123`);
- скриншот/запись для изменений TUI или GUI.

CI должен быть зелёным на Linux, macOS и Windows.

## Безопасность и удаление

Любой код, который удаляет файлы, требует отдельного ревью и должен
следовать [`.agents/safety/gates.md`](.agents/safety/gates.md):

- dry-run и явное подтверждение;
- корзина ОС по умолчанию;
- блок-листы системных путей;
- журнал операций;
- тесты на временных каталогах и fixture-структурах.

Не отправляйте PR, который добавляет удаление без этих механизмов.

## Лицензия

Отправляя pull request, вы соглашаетесь распространять свой вклад на условиях
двойной лицензии проекта: **MIT OR Apache-2.0**.
