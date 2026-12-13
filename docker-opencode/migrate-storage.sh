#!/usr/bin/env bash
#
# Перенос конфигурации и базы данных opencode из старого Docker-тома и
# writable-слоя контейнера в каталоги на диске хоста (OPENCODE_CONFIG /
# OPENCODE_DATA из .env).
#
# Запускать ДО пересоздания контейнера новой версией compose — пока старый
# контейнер `opencode` (с базой в writable-слое) ещё существует.
#
#   ./migrate-storage.sh             # перенести (непустые каталоги не трогаются)
#   ./migrate-storage.sh --force     # перезаписать существующие файлы
#   ./migrate-storage.sh --dry-run   # только показать план
#   ./migrate-storage.sh --keep-running  # копировать, не останавливая контейнер
#   ./migrate-storage.sh --volume NAME   # явно указать старый том конфига
set -euo pipefail
cd "$(dirname "$0")"

FORCE=false
DRY=false
KEEP_RUNNING=false
VOLUME_OVERRIDE=""
while [ $# -gt 0 ]; do
  case "$1" in
    --force) FORCE=true ;;
    --dry-run) DRY=true ;;
    --keep-running) KEEP_RUNNING=true ;;
    --volume) VOLUME_OVERRIDE="${2:-}"; shift ;;
    -h|--help) sed -n '2,20p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "Неизвестный аргумент: $1" >&2; exit 1 ;;
  esac
  shift
done

env_value() {
  local key="$1" line val
  line="$(grep -E "^[[:space:]]*${key}=" .env 2>/dev/null | tail -n1 || true)"
  if [ -z "$line" ]; then printf ''; return; fi
  val="${line#*=}"
  val="${val%$'\r'}"
  case "$val" in
    \"*\") val="${val#\"}"; val="${val%\"}" ;;
    \'*\') val="${val#\'}"; val="${val%\'}" ;;
  esac
  printf '%s' "$val"
}

is_empty() { [ -z "$(ls -A "$1" 2>/dev/null)" ]; }

CONFIG_DIR="$(env_value OPENCODE_CONFIG)"
DATA_DIR="$(env_value OPENCODE_DATA)"
CONFIG_DIR="${CONFIG_DIR:-$HOME/.opencode-sandbox/opencode-config}"
DATA_DIR="${DATA_DIR:-$HOME/.opencode-sandbox/opencode-data}"

echo "Каталог конфигурации: $CONFIG_DIR"
echo "Каталог данных:       $DATA_DIR"
echo

# --- Источник: старый контейнер (предпочтительно) --------------------------
CONTAINER=""
if docker container inspect opencode >/dev/null 2>&1; then
  if ! docker inspect opencode --format '{{range .Mounts}}{{.Destination}}{{"\n"}}{{end}}' \
        | grep -qx '/root/.local/share/opencode'; then
    CONTAINER=opencode   # /root/.local/share/opencode НЕ смонтирован → старый вариант
  fi
fi

# --- Источник: старый именованный том конфига (запасной) --------------------
VOLUME=""
if [ -n "$VOLUME_OVERRIDE" ]; then
  VOLUME="$VOLUME_OVERRIDE"
elif [ -z "$CONTAINER" ]; then
  mapfile -t CANDIDATES < <(docker volume ls --format '{{.Name}}' \
      | grep -E '(^|_)opencode-config$' || true)
  if [ "${#CANDIDATES[@]}" -eq 1 ]; then
    VOLUME="${CANDIDATES[0]}"
  elif [ "${#CANDIDATES[@]}" -gt 1 ]; then
    echo "Найдено несколько томов opencode-config: ${CANDIDATES[*]}"
    echo "Укажите нужный: ./migrate-storage.sh --volume <имя>"
    exit 1
  fi
fi

if [ -z "$CONTAINER" ] && [ -z "$VOLUME" ]; then
  echo "Нечего переносить: нет ни старого контейнера opencode, ни тома opencode-config."
  echo "Если контейнер уже пересоздан новой версией compose — база из writable-слоя"
  echo "уже потеряна, а конфиг теперь пишется сразу в $CONFIG_DIR."
  exit 0
fi

# --- Останавливаем контейнер для консистентной копии базы -------------------
RUNNING=false
if [ "$CONTAINER" = opencode ] && [ "$(docker inspect -f '{{.State.Running}}' opencode 2>/dev/null || echo false)" = true ]; then
  RUNNING=true
fi
if [ "$RUNNING" = true ] && [ "$KEEP_RUNNING" = false ]; then
  echo "Останавливаю контейнер opencode, чтобы база скопировалась без незавершённых записей…"
  [ "$DRY" = true ] || docker stop opencode >/dev/null
fi

copied_any=false

copy_from_container() {
  local src="$1" dst="$2" label="$3" exclude="${4:-}"
  if ! is_empty "$dst" && [ "$FORCE" != true ]; then
    echo "  $label: $dst не пуст — пропускаю (используйте --force)"
    return
  fi
  if [ "$DRY" = true ]; then
    echo "  [dry-run] docker cp opencode:$src/. -> $dst/"
    copied_any=true
    return
  fi
  mkdir -p "$dst"
  docker cp "opencode:$src/." "$dst/" >/dev/null
  if [ -n "$exclude" ] && [ -f "$dst/$exclude" ]; then
    rm -f "$dst/$exclude"
  fi
  echo "  $label: перенесено из контейнера -> $dst"
  copied_any=true
}

copy_from_volume() {
  local vol="$1" dst="$2" label="$3"
  if ! is_empty "$dst" && [ "$FORCE" != true ]; then
    echo "  $label: $dst не пуст — пропускаю (используйте --force)"
    return
  fi
  local helper=""
  for img in ubuntu:24.04 alpine busybox; do
    if docker image inspect "$img" >/dev/null 2>&1; then helper="$img"; break; fi
  done
  helper="${helper:-alpine}"
  if [ "$DRY" = true ]; then
    echo "  [dry-run] docker run $helper: cp $vol -> $dst"
    copied_any=true
    return
  fi
  mkdir -p "$dst"
  docker run --rm -v "${vol}:/src:ro" -v "${dst}:/dst" --entrypoint sh "$helper" \
    -c 'cp -a /src/. /dst/' >/dev/null
  echo "  $label: перенесено из тома $vol -> $dst"
  copied_any=true
}

echo "Переношу данные:"
if [ "$CONTAINER" = opencode ]; then
  copy_from_container /root/.local/share/opencode "$DATA_DIR" "база и логи"
  # Конфиг из контейнера (это старый том); opencode.json управляется приложением
  # и монтируется отдельно, поэтому в каталог конфига его не копируем.
  copy_from_container /root/.config/opencode "$CONFIG_DIR" "конфигурация" "opencode.json"
else
  copy_from_volume "$VOLUME" "$CONFIG_DIR" "конфигурация"
  echo "  база и логи: старый контейнер не найден — данные из writable-слоя недоступны."
fi

if [ "$copied_any" != true ]; then
  echo "Ничего не перенесено."
  exit 0
fi

echo
if [ "$DRY" = true ]; then
  echo "Это был dry-run. Повторите без --dry-run, чтобы применить."
  exit 0
fi

if [ "$RUNNING" = true ] && [ "$KEEP_RUNNING" = false ]; then
  echo "Контейнер opencode остановлен. Поднимите его с новой конфигурацией:"
  echo "  docker compose up -d"
else
  echo "Готово. Пересоздайте контейнер, чтобы он увидел новые каталоги:"
  echo "  docker compose up -d"
fi
