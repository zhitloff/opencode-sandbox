#!/usr/bin/env bash
# Готовит и отправляет тег vX.Y.Z в GitHub — запускает Actions-релиз
# (.github/workflows/release.yml), который соберёт DMG/ZIP для macOS и ZIP для
# Windows и опубликует Release.
#
# Использование:
#   scripts/release.sh [--bump patch|minor|major] [--skip-tests] [--dry-run]
#
# Без --bump тегируется текущая версия из Cargo.toml. С --bump версия
# поднимается, Cargo.lock обновляется и изменения коммитятся; рабочее дерево
# должно быть чистым.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

BUMP=""
SKIP_TESTS=0
DRY_RUN=0

usage() {
    sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --bump)
            BUMP="${2:?--bump требует patch, minor или major}"
            shift 2
            ;;
        --skip-tests)
            SKIP_TESTS=1
            shift
            ;;
        --dry-run)
            DRY_RUN=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "Неизвестный параметр: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

if [[ -n "$(git status --porcelain)" ]]; then
    echo "Рабочее дерево не чистое. Сначала закоммитьте изменения." >&2
    git status --short >&2
    exit 1
fi

version_from_cargo() {
    awk '
        /^\[workspace\.package\]/ { in_section = 1; next }
        /^\[/ { in_section = 0 }
        in_section && /^version[[:space:]]*=/ {
            sub(/^[^=]*=[[:space:]]*"/, "")
            sub(/".*$/, "")
            print
            exit
        }
    ' Cargo.toml
}

VERSION="$(version_from_cargo)"
if [[ -z "$VERSION" ]]; then
    echo "Не удалось прочитать версию из Cargo.toml" >&2
    exit 1
fi

if [[ -n "$BUMP" ]]; then
    IFS=. read -r MAJOR MINOR PATCH <<< "$VERSION"
    case "$BUMP" in
        patch) PATCH=$((PATCH + 1)) ;;
        minor) MINOR=$((MINOR + 1)); PATCH=0 ;;
        major) MAJOR=$((MAJOR + 1)); MINOR=0; PATCH=0 ;;
        *)
            echo "Неизвестный тип инкремента: $BUMP (ожидается patch, minor или major)" >&2
            exit 2
            ;;
    esac
    NEW_VERSION="$MAJOR.$MINOR.$PATCH"
    echo "==> Версия $VERSION → $NEW_VERSION"
    if [[ "$DRY_RUN" -eq 1 ]]; then
        echo "[dry-run] Cargo.toml, Cargo.lock не изменены"
    else
        TMP="$(mktemp)"
        awk -v ver="$NEW_VERSION" '
            /^\[workspace\.package\]/ { in_section = 1 }
            /^\[/ && !/^\[workspace\.package\]/ { in_section = 0 }
            in_section && /^version[[:space:]]*=/ {
                print "version = \"" ver "\""
                next
            }
            { print }
        ' Cargo.toml > "$TMP"
        mv "$TMP" Cargo.toml
        # Обновляет записи workspace-пакетов в Cargo.lock.
        cargo update --offline -p ocbox-core -p opencode-sandbox >/dev/null
        git add Cargo.toml Cargo.lock
        git commit -m "feat: выпуск версии $NEW_VERSION"
    fi
    VERSION="$NEW_VERSION"
fi

TAG="v$VERSION"
TAG_EXISTS=0
if git rev-parse -q --verify "refs/tags/$TAG" >/dev/null; then
    if [[ "$(git rev-parse "$TAG^{commit}")" != "$(git rev-parse HEAD)" ]]; then
        echo "Тег $TAG уже существует и указывает не на HEAD." >&2
        exit 1
    fi
    echo "==> Тег $TAG уже создан локально, отправляю его"
    TAG_EXISTS=1
fi

if [[ "$SKIP_TESTS" -eq 0 && "$DRY_RUN" -eq 0 ]]; then
    echo "==> Тесты"
    cargo test --locked --workspace
fi

if [[ "$DRY_RUN" -eq 1 ]]; then
    if [[ "$TAG_EXISTS" -eq 0 ]]; then
        echo "[dry-run] git tag -a $TAG -m \"Выпуск $TAG\""
    fi
    echo "[dry-run] git push origin HEAD && git push origin $TAG"
    exit 0
fi

if [[ "$TAG_EXISTS" -eq 0 ]]; then
    git tag -a "$TAG" -m "Выпуск $TAG"
fi
echo "==> Отправка $TAG в origin"
git push origin HEAD
git push origin "$TAG"
echo "Тег $TAG отправлен. Ход сборки: $(git remote get-url origin | sed 's#git@github.com:#https://github.com/#; s#\.git$##')/actions"
