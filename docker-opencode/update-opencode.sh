#!/usr/bin/env bash
#
# Проверяет актуальную версию opencode в npm registry и, если надо,
# пересобирает образ opencode-dev.
#
# Запуск из каталога docker-opencode/:
#   ./update-opencode.sh            # интерактивно: показать версии и выбрать действие
#   ./update-opencode.sh --latest   # сразу пересобрать с последней версией
#   ./update-opencode.sh --pin 2.5.1  # сразу пересобрать с закреплённой версией
set -euo pipefail

cd "$(dirname "$0")"

MODE="${1:-}"
PIN="${2:-}"

# --- Архитектура и имя npm-пакета ------------------------------------------
case "$(uname -m)" in
  x86_64|amd64) ARCH=x64 ;;
  arm64|aarch64) ARCH=arm64 ;;
  *) echo "Неподдерживаемая архитектура: $(uname -m)" >&2; exit 1 ;;
esac
PKG="@opencode/cli-linux-${ARCH}"
REG_URL="https://registry.npmjs.org/${PKG}/latest"
IMAGE="opencode-dev:latest"

# --- Парсинг JSON: предпочитаем jq, иначе python3 --------------------------
json_field() {
  local key="$1" file="$2"
  if command -v jq >/dev/null 2>&1; then
    jq -r ".${key}" "$file"
  elif command -v python3 >/dev/null 2>&1; then
    python3 -c "import sys,json;print(json.load(open('${file}'))['${key}'])"
  else
    echo "Нужен jq или python3 для разбора ответа npm registry" >&2
    exit 1
  fi
}

# --- Свежая версия из registry ----------------------------------------------
echo "Спрашиваю npm registry (${PKG})…"
META="$(mktemp)"
trap 'rm -f "$META"' EXIT
curl -fsSL "$REG_URL" -o "$META"

LATEST="$(json_field version "$META")"
echo "Актуальная версия opencode: ${LATEST}"

# --- Установленная версия в собранном образе --------------------------------
INSTALLED=""
if docker image inspect "$IMAGE" >/dev/null 2>&1; then
  INSTALLED="$(docker run --rm --entrypoint opencode "$IMAGE" --version 2>/dev/null \
    | grep -oE '[0-9]+\.[0-9]+\.[0-9]+' | head -n1 || true)"
fi

if [ -n "$INSTALLED" ]; then
  echo "Установленная версия:      ${INSTALLED}"
  if [ "$INSTALLED" = "$LATEST" ]; then
    echo "Образ актуален, пересборка не требуется."
    exit 0
  fi
  echo "Доступно обновление: ${INSTALLED} -> ${LATEST}"
else
  echo "Образ ещё не собран (или opencode не запускается из образа)."
fi

# --- Выбор действия ---------------------------------------------------------
rebuild() {
  local arg="${1:-latest}"
  if [ "$arg" = "latest" ]; then
    docker compose build --no-cache
  else
    docker compose build --no-cache --build-arg OPENCODE_VERSION="$arg"
  fi
}

case "$MODE" in
  --latest)
    echo "Пересобираю с последней версией (${LATEST})…"
    rebuild latest
    exit 0
    ;;
  --pin)
    if [ -z "$PIN" ]; then
      echo "Укажите версию: ./update-opencode.sh --pin X.Y.Z" >&2
      exit 1
    fi
    echo "Пересобираю с закреплённой версией (${PIN})…"
    rebuild "$PIN"
    exit 0
    ;;
  "") : ;;
  *)
    echo "Неизвестный аргумент: ${MODE}" >&2
    echo "Использование: ./update-opencode.sh [--latest | --pin X.Y.Z]" >&2
    exit 1
    ;;
esac

echo
echo "Варианты:"
echo "  1) Пересобрать с последней версией (${LATEST})"
echo "  2) Пересобрать с закреплённой версией (задать номер)"
echo "  3) Ничего не делать"
read -r -p "Выбор [1/2/3]: " choice
case "$choice" in
  1)
    rebuild latest
    ;;
  2)
    read -r -p "Версия: " pin
    if [ -n "$pin" ]; then
      rebuild "$pin"
    else
      echo "Версия не задана, отмена."
    fi
    ;;
  *)
    echo "Отмена."
    ;;
esac
