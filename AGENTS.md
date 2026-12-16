# AGENTS.md

Rust 2024 + [Rune](https://github.com/anomalyco/rune) desktop-оболочка для
`opencode-proxy-docker`. UI строится кодом, весь пользовательский текст — на
русском. Ядро перенесено из JavaFX-версии и не зависит от UI.

## Команды

- `cargo run -p opencode-sandbox` — запуск приложения.
- `cargo test` — тесты ядра и UI-smoke-тесты.
- `cargo test -p ocbox-core` — только ядро (парсеры и round-trip).
- `cargo run -p opencode-sandbox -- --snap /tmp/x.png --scene proxy --settle` —
  headless-снимок сцены.
- `scripts/package-windows.ps1` — собрать и упаковать ZIP-дистрибутив для
  Windows в `dist/`.

## Устройство

- `crates/ocbox-core/src/config.rs` — `ProjectLayout`: где лежит `docker-opencode`,
  как создать `.env`, куда разворачиваются встроенные шаблоны
  (`~/.opencode-sandbox/docker-opencode`, миграция из `~/.ocbox`).
  Переопределение каталога проекта — `OCBOX_PROJECT`.
  `resolve_workspace` считает относительный `WORKSPACE` от каталога проекта, как
  compose. `ensure_ready` создаёт `.env`, `~/.opencode-sandbox/workspace`,
  `opencode-config` и `opencode-data`.
- `crates/ocbox-core/src/nginx/` — собственный лексер/парсер/принтер. Комментарии
  прикреплены к узлам (`leading_comments`), пустые строки — `blank_before`.
  `ServerVm`/`LocationVm` хранят исходный `Directive` (`origin`), чтобы форма не
  теряла комментарии при сохранении. `NginxDocument::apply` возвращает пустые
  строки и порядок управляемых директив в каноническом виде.
- `crates/ocbox-core/src/opencode.rs` — `OpencodeDocument` поверх
  `serde_json::Map` с `preserve_order`; неизвестные ключи и их порядок
  сохраняются. Форматирование — two-space pretty JSON, `"key": "value"`.
- `crates/ocbox-core/src/env.rs` — `KEY=VALUE` с комментариями; значения хранятся
  без кавычек, кавычки добавляются только при необходимости.
- `crates/ocbox-core/src/docker.rs` — единственное место запуска процессов.
  Команды собираются как `docker compose -f <root>/docker-compose.yml
  --project-directory <root> …`. Методы синхронные, UI зовёт их из `rune::task`.
- `apps/desktop/src/state.rs` — состояние и побочные эффекты: загрузка/сохранение,
  фоновые docker-задачи, опрос `ps`, тосты. Страницы хранят `TextEdit`-поля и
  применяют их к документу только при сохранении.
- `apps/desktop/src/ui/` — дизайн-система (`components.rs`), оболочка
  (`mod.rs`) и страницы. Новые элементы — через хелперы, цвета — из `Theme` и
  акцента `#3B5CF6`.

## Правила

- После каждой выполненной задачи добавляйте изменения в git и делайте коммит
  (`git add -A && git commit -m "…"`). Сообщение — в стиле истории репозитория:
  префикс `feat:`/`fix:`/`docs:` и короткое описание по-русски. Задача считается
  выполненной только после коммита.
- Перед каждым коммитом поднимайте версию в `Cargo.toml` (workspace
  `version = "…"`): патч-инкремент (`2.0.0` → `2.0.1`) — для обычных правок,
  минорный — для заметных новых возможностей. Версия показывается в шапке
  приложения через `CARGO_PKG_VERSION`, `Cargo.lock` обновляется при сборке.
- Не меняйте `docker-opencode/docker-compose.yml` без причины: изоляция сети —
  суть решения.
- `docker-opencode/.env` машинно-зависим и в git не попадает; шаблон —
  `.env.example`. `ProjectLayout::ensure_ready` подставляет путь по умолчанию.
- При правке парсеров/принтеров запускайте `cargo test -p ocbox-core`: тесты
  сравнивают round-trip реальных `nginx-proxy.conf` и `.env.example`.
- Формы nginx обязаны сохранять `origin` узла: иначе пропадут комментарии.
- Новые тексты интерфейса — по-русски, стили — через `ui/components.rs` и
  `rune::tok::Theme`.
- Дизайн держим «человеческим»: карточки, подписи, подсказки и статусы вместо
  плотных таблиц и технических имён без объяснений.
