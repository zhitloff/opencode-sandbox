# OpenCode Sandbox (Rust)

![Окно приложения OpenCode Sandbox](screenshot.png)

## О приложении

**OpenCode Sandbox** — настольное приложение для запуска и настройки
[opencode](https://opencode.ai) в Docker. Оно само создаёт рабочее окружение из
встроенных шаблонов, помогает настроить прокси для моделей (в том числе локальных через
[LM Studio](https://lmstudio.ai/), [BigMoeOnEdge](https://github.com/Helldez/BigMoeOnEdge),
[Magnitude](https://github.com/magnitudedev/magnitude), [Splash](https://github.com/incoai/splash)
и подобных), раздаёт доступ к API-ключам и следит за
контейнерами. Агент при этом работает в изолированной Docker-сети: наружу
смотрит только nginx-прокси, а не сам opencode.

Зачем это нужно:

- не держать в голове пути, переменные `.env` и синтаксис `nginx.conf`;
- безопасно менять конфигурацию: приложение парсит файлы, сохраняет
  комментарии и неизвестные ключи, подсказывает ошибки до запуска;
- запускать, останавливать и перезапускать контейнеры, смотреть их логи и
  копировать пароль веб-интерфейса в один клик;
- одним переключателем менять провайдеров и модели, не редактируя JSON
  вручную.
- включать бесплатные модели самого OpenCode: приложение само настроит
  изолированный доступ к `opencode.ai` и `models.opencode.ai` через nginx и
  предупредит, когда такой доступ разрешён.

### Что умеет

- **Обзор** — текущее состояние окружения, быстрые действия, ключевые цифры и
  проверка готовности к запуску. Если разрешены бесплатные модели OpenCode, в
  верхней части страницы показывается предупреждение об этом.
- **Docker** — управление контейнерами `docker compose`, проверки `compose` и
  `nginx -t`, логи сервисов, запуск, остановка и перезапуск с пересозданием
  контейнеров, чтобы применились `.env` и `docker-compose.yml`.
- **Провайдеры** — добавление и настройка провайдеров и моделей, правила
  доступа агента, JSON-редактор для сложных случаев. В верхней строке вкладки
  есть переключатель «Бесплатные модели OpenCode»: он сразу пишет
  `OPENCODE_DISABLE_FREE_MODELS` в `.env` и предлагает перезапустить opencode.
  По умолчанию бесплатные модели скрыты.
- **Прокси** — серверы и location nginx с понятными подписями, переключатели
  HTTP/1.1 и буферизации, полный доступ к `nginx.conf`. Транспортный поток
  `stream` пропускает TLS только к `opencode.ai` и `models.opencode.ai` — для
  бесплатных моделей, без подмены сертификатов.
- **Рабочий каталог** — карточка `.env` с проверкой пути и аккуратный список
  переменных окружения.
- **Окружение** — сведения о системе внутри контейнера opencode (ОС, ядро,
  память, диск, время работы), установленные инструменты (JDK, Node.js, npm,
  Python, Go, Rust, Git и другие) с версиями и путями, переменные окружения
  контейнера, а также ОС хоста и версия Docker Engine. Отчёт можно обновить и
  скопировать в буфер обмена.
- **Логи** — журнал действий приложения, логи opencode и nginx; обновление и
  копирование в буфер обмена.
- Тёмная и светлая темы, строка состояния, горячие клавиши.

### Как пользоваться

1. Убедитесь, что установлен Docker Desktop с `docker compose`, и запустите
   приложение (`cargo run -p opencode-sandbox` или собранный `.app`/бинарник).
2. При первом запуске приложение само развернёт шаблоны в
   `~/.opencode-sandbox/docker-opencode`, создаст `.env` и рабочие каталоги.
   При желании путь к проекту можно задать переменной `OCBOX_PROJECT`.
3. Проверьте раздел **«Обзор»**: там видно, готово ли окружение и что требует
   внимания. Быстрые кнопки запускают основные действия.
4. В разделе **«Провайдеры»** включите нужные модели и настройте правила
   доступа, в **«Прокси»** — серверы и маршруты, в **«Рабочий каталог»** —
   `.env` и путь к проекту. После правок нажмите «Сохранить» или
   `⌘/Ctrl + S`. Переключатель бесплатных моделей OpenCode сохраняется
   сразу: приложение предложит перезапустить opencode сейчас, напомнит
   сделать это позже или отменит переключение.
5. Перейдите в **«Docker»** и запустите контейнеры. Проверьте `compose` и
   `nginx -t`, при необходимости посмотрите логи в разделе **«Логи»** и
   скопируйте пароль веб-интерфейса. «Открыть UI» берёт свежий пароль из
   логов контейнеров и открывает `http://127.0.0.1:4096/` с автовходом.
6. Переключайте разделы с помощью `⌘/Ctrl + 1…7` и темы оформления в шапке;
   последнее сообщение и статус задач видны в строке состояния внизу.
7. В разделе **«Окружение»** смотрите, что установлено внутри контейнера
   opencode: версии JDK, Node.js, npm, Python, Go, Rust и других инструментов,
   ресурсы контейнера и переменные окружения. Кнопка «Скопировать» отдаёт
   полный отчёт в буфер обмена.


## Структура проекта

```
opencode-sandbox/
├── apps/desktop/           # Rune UI (Rust, один бинарник)
│   └── src/
│       ├── main.rs         # AppSpec, сцены для headless-снимков
│       ├── state/          # состояние, загрузка/сохранение, фоновые задачи
│       └── ui/             # оболочка и страницы (обзор, docker, opencode, прокси, .env, окружение, логи)
├── crates/ocbox-core/      # ядро без UI
│   └── src/
│       ├── config.rs       # ProjectLayout, FileIo, встроенные шаблоны
│       ├── env.rs          # .env с комментариями и пустыми строками
│       ├── logging.rs      # журнал приложения в ~/.opencode-sandbox/logs
│       ├── nginx/          # лексер, парсер, принтер и view-модели nginx
│       ├── opencode.rs     # opencode.json поверх serde_json (неизвестные ключи живут)
│       ├── system.rs       # сведения о системе и инструментах в контейнере
│       └── docker.rs       # docker compose, ps, логи, EnvironmentState, пароль
├── docker-opencode/        # управляемый проект (копия opencode-proxy-docker)
├── packaging/              # иконка: SVG-исходник, ICNS и PNG для окна
└── Cargo.toml              # workspace; Rune прибит к тому же rev, что в opencode-rune
```

`docker-opencode/` встроен в бинарник через `include_bytes!`: если рядом нет этой
папки, приложение развернёт её в `~/.opencode-sandbox/docker-opencode` (файлы
старых установок из `~/.ocbox/docker-opencode` переносятся автоматически).
Каталог проекта можно переопределить переменной `OCBOX_PROJECT`.

## Требования

- Rust 1.99+ (edition 2024). В репозитории закреплён `1.100.1`.
- Docker Desktop с `docker compose`.
- macOS, Windows или Linux с GPU, поддерживаемой Rune (Metal, DX12, Vulkan).
  Для headless-снимков GPU и дисплей не нужны.

## Запуск

```bash
cargo run -p opencode-sandbox
```

Первый запуск создаёт `docker-opencode/.env` из `.env.example` и подставляет
`WORKSPACE=~/.opencode-sandbox/workspace`. Каталоги конфигурации и данных
opencode (`OPENCODE_CONFIG`, `OPENCODE_DATA`) тоже создаются автоматически.
`opencode.json` приложения лежит в `~/.opencode-sandbox/opencode-config/` и при
первом запуске создаётся из шаблона `docker-opencode/opencode.json`.

Журнал приложения пишется в `~/.opencode-sandbox/logs/app.log` (при размере
больше 1 МБ ротируется в `app.log.1`) и открывается в разделе «Логи».

## Сборка для macOS

```bash
scripts/package-macos.sh
```

Скрипт собирает release-бинарник, создаёт `dist/OpenCode Sandbox.app`
(`Info.plist`, иконка `AppIcon.icns`), подписывает бандл (ad-hoc, если не задан
`MACOS_SIGN_IDENTITY`), упаковывает его в
`OpenCode-Sandbox-<версия>-macos-arm64.zip` и `.dmg` и пишет контрольные суммы.
Для Intel-сборки используйте `--target x86_64-apple-darwin` (предварительно
`rustup target add x86_64-apple-darwin`).

Для подписи и нотаризации можно задать `MACOS_SIGN_IDENTITY` и
`MACOS_NOTARY_PROFILE` либо `MACOS_NOTARY_APPLE_ID`, `MACOS_NOTARY_TEAM_ID`,
`MACOS_NOTARY_PASSWORD`.

## Сборка для Windows

```powershell
scripts\package-windows.ps1
```

Скрипт собирает release-бинарник под `x86_64-pc-windows-msvc`, встраивает
иконку и сведения о приложении в `OpenCode Sandbox.exe`, упаковывает его в
`dist/OpenCode-Sandbox-<версия>-windows-x64.zip` (внутри папка «OpenCode
Sandbox») и пишет `SHA256SUMS-windows-x64.txt`. Для ARM-сборки используйте
`-Target aarch64-pc-windows-msvc` (предварительно
`rustup target add aarch64-pc-windows-msvc`), для сборки из готового
бинарника — `-SkipBuild`.

## Релиз

Пуш тега `vX.Y.Z` запускает `.github/workflows/release.yml`: тесты, сборка для
macOS (`arm64` и `x64`) и Windows (`x64`), публикация DMG, ZIP и
`SHA256SUMS.txt` в GitHub Release. Версия тега должна совпадать с
`[workspace.package].version` в `Cargo.toml`.

```bash
scripts/release.sh --bump minor   # поднять версию, закоммитить, поставить тег и запушить
scripts/release.sh                # если версия уже закоммичена — поставить тег и запушить
```

Для подписи в CI добавьте secrets `MACOS_CERTIFICATE` (base64 от `.p12`),
`MACOS_CERTIFICATE_PASSWORD`, `MACOS_SIGN_IDENTITY`, `MACOS_KEYCHAIN_PASSWORD`, а
для нотаризации — `APPLE_ID`, `APPLE_TEAM_ID`, `APPLE_APP_PASSWORD`. Без них
собирается ad-hoc-подписанный бандл.

## Тесты

```bash
cargo test
```

`ocbox-core` проверяет round-trip реальных `nginx-proxy.conf` и `.env.example`,
сохранение комментариев при правке, неизвестные ключи `opencode.json`, разбор
`docker compose ps`, состояние контейнеров, извлечение пароля из логов, а также
обновление `docker-compose.yml` и `nginx-proxy.conf` для бесплатных моделей.
UI-тесты Rune проверяют навигацию, переключение темы, работу переключателя
бесплатных моделей и диалог подтверждения перезапуска без открытия окна.

## Снимки UI

Debug-сборка Rune умеет рендерить сцены в PNG без дисплея:

```bash
cargo run -p opencode-sandbox -- --snap /tmp/overview.png --scene overview --settle
cargo run -p opencode-sandbox -- --snap /tmp/docker.png   --scene docker   --settle
cargo run -p opencode-sandbox -- --snap /tmp/models.png   --scene models   --settle
cargo run -p opencode-sandbox -- --snap /tmp/rules.png    --scene rules    --settle
cargo run -p opencode-sandbox -- --snap /tmp/proxy.png    --scene proxy    --settle
cargo run -p opencode-sandbox -- --snap /tmp/env.png      --scene env      --settle
cargo run -p opencode-sandbox -- --snap /tmp/logs.png     --scene logs     --settle
cargo run -p opencode-sandbox -- --snap /tmp/oclogs.png   --scene logs-opencode --settle
cargo run -p opencode-sandbox -- --snap /tmp/nginxlogs.png --scene logs-nginx --settle
cargo run -p opencode-sandbox -- --snap /tmp/light.png    --scene light    --settle
cargo run -p opencode-sandbox -- --snap /tmp/raw.png      --scene raw      --settle
```

Сцены: `overview`, `docker`, `models`, `rules`, `proxy`, `env`, `logs`,
`logs-opencode`, `logs-nginx`, `light`, `raw`, `password`, `offline`.

## Как это работает

- Все изменения в формах живут в состоянии страницы и попадают в файл только по
  «Сохранить» (или `⌘/Ctrl + S`). Запись идёт на месте, без rename, чтобы не
  ломать bind-mount отдельных файлов в Docker.
- Формы прокси хранят исходный узел nginx, поэтому комментарии и неизвестные
  директивы переживают сохранение. Верхнеуровневые блоки вроде `stream` не
  трогаются.
- `opencode.json` редактируется поверх дерева `serde_json` с сохранением порядка
  ключей: приложение меняет только провайдеров, модели и права, остальное
  возвращает как было.
- Переключатель бесплатных моделей пишет `OPENCODE_DISABLE_FREE_MODELS` в
  `.env` и пересоздаёт контейнер opencode только после подтверждения; «Позже»
  оставляет напоминание, «Отмена» возвращает прежнее значение в `.env`.
  `ProjectLayout::ensure_ready` при необходимости дописывает в старые
  `docker-compose.yml` и `nginx-proxy.conf` проброс переменной, сетевые
  алиасы `opencode.ai`/`models.opencode.ai` для proxy и `stream`-прокси по SNI.
- «Перезапустить» и «Перезапустить всё» пересоздают контейнеры
  (`compose up -d --force-recreate`), чтобы изменения `.env` и compose
  гарантированно применились.
- Docker-команды выполняются в фоновых задачах Rune; состояние обновляется
  событиями, а опрос `docker compose ps` идёт раз в три секунды и коммитит UI
  только при изменениях.
- Пароль UI при открытии заново ищется в свежих логах (`server password …`) с
  несколькими повторами на случай первого старта и копируется в буфер; он же
  подставляется в `auth_token` ссылки `http://127.0.0.1:4096/`, чтобы обойти
  устаревшие записи `localhost` в браузере.

## Ограничения

- Форма nginx переписывает управляемые директивы в каноническом порядке
  (`proxy_pass`, заголовки, флаги). Для нестандартных конфигураций есть режим
  `nginx.conf`.
- Приложение не вводит новые сервисы в `docker-compose.yml`: изоляция сети —
  суть решения. Для бесплатных моделей opencode через nginx открыт доступ
  только к `opencode.ai` и `models.opencode.ai`, остальные SNI отклоняются.
- Бесплатные модели OpenCode по умолчанию скрыты; при их включении приложение
  предупреждает об этом на «Обзоре». Доступ к ним зависит от внешних серверов
  OpenCode и может требовать перезапуска opencode.
- UI не запускает LM Studio/локальные модели, только настраивает прокси.
