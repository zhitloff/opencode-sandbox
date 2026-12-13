# OpenCode - AI агент

https://opencode.ai/v2/docs/

## Посмотреть последние версии

https://github.com/anomalyco/opencode/pkgs/container/opencode

Образ opencode собирается локально из `Dockerfile` (Ubuntu 24.04 + окружение для
проектов: git, python, node, go, rust, temurin JDK 21). Первый `up -d` соберёт
его автоматически.

### Собрать / пересобрать образ
```shell
docker compose build --no-cache
```

Или через скрипт обновления, который ставит свежую версию opencode:
```shell
./update-opencode.sh --latest
```

### Запуск контейнера
```shell
docker compose up -d
```

После правки `Dockerfile` пересоберите образ и пересоздайте контейнер:
```shell
docker compose build --no-cache
docker compose up -d --force-recreate
```
### Посмотреть в логах контейнера пароль для входа в UI
```shell
docker compose logs opencode
```

### Остановка и удаление контейнера
```shell
docker compose down
```

Конфигурация и база данных opencode хранятся в каталогах на диске хоста
(`OPENCODE_CONFIG` и `OPENCODE_DATA` из `.env`), поэтому `down` их не удаляет.
Ключ `-v` удаляет только именованные docker-тома — их здесь больше нет.

### Рестарт после изменения конфигурации opencode.json
```shell
docker compose restart opencode
```

### OpenCode UI
http://localhost:4096/