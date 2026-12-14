# Opencode in docker

Запуск ИИ-агента opencode в docker контейнере с полной изоляцией от внешней сети и окружения хоста.

Образ opencode собирается локально из `Dockerfile` на базе Ubuntu 24.04
(glibc), с предустановленным окружением для проектов: git, Python 3,
Node.js, Go, Rust, Temurin JDK 21 и сборкой из исходников (build-essential).
Меняйте `Dockerfile`, когда проекту нужно дополнительное окружение
(`apt install`, `pip install`, `npm install` и т.д.), и пересобирайте образ
через `docker compose build --no-cache`.

Обновление самого opencode: образ по умолчанию ставит свежую версию из npm
registry. Чтобы проверить версию и пересобрать, запустите
`./update-opencode.sh` (или сразу `./update-opencode.sh --latest` /
`--pin X.Y.Z`).

Подготовка:
1. `.env` создаётся приложением из `.env.example`; по умолчанию
   `WORKSPACE=~/.opencode-sandbox/workspace` (встроенный пустой каталог).
   Можно указать абсолютный путь до своего проекта.
2. Конфигурация и данные opencode хранятся на диске хоста (а не в контейнере):
   `OPENCODE_CONFIG` → `~/.opencode-sandbox/opencode-config` (opencode.json, auth.json, настройки),
   `OPENCODE_DATA` → `~/.opencode-sandbox/opencode-data` (база opencode.db и логи).
   Каталоги создаются приложением автоматически и переживают пересоздание контейнера.
3. Бесплатные модели, которые OpenCode предоставляет сам, по умолчанию скрыты
   (`OPENCODE_DISABLE_FREE_MODELS=1` в `docker-compose.yml`). Включаются
   переключателем «Показывать бесплатные модели OpenCode» на вкладке
   «Модели» (или `OPENCODE_DISABLE_FREE_MODELS=0` в `.env`); после изменения
   пересоздайте контейнер.
4. Запускаем LM Studio или Olama. В их настройках есть запуск web-сервиса для запросов к моделям, как правило адрес будет http://127.0.0.1:1234
5. Запустить docker контейнер. Команды запуска смотри в [opencode.md](opencode.md)