#!/usr/bin/env bash
# Собирает OpenCode Sandbox в .app для macOS и упаковывает в .zip и .dmg.
#
# Использование:
#   scripts/package-macos.sh [--target <triple>] [--out-dir <dir>]
#                            [--skip-build] [--no-dmg]
#
# Примеры:
#   scripts/package-macos.sh
#   scripts/package-macos.sh --target x86_64-apple-darwin
#   scripts/package-macos.sh --skip-build --out-dir dist
#
# Переменные окружения:
#   VERSION               версия бандла (по умолчанию из Cargo.toml)
#   MACOS_SIGN_IDENTITY   сертификат Developer ID Application; без него
#                         используется ad-hoc подпись
#   MACOS_NOTARY_PROFILE  профиль keychain для xcrun notarytool
#   либо MACOS_NOTARY_APPLE_ID + MACOS_NOTARY_TEAM_ID + MACOS_NOTARY_PASSWORD

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

APP_NAME="OpenCode Sandbox"
BIN_NAME="opencode-sandbox"

TARGET="$(rustc -vV | sed -n 's/^host: //p')"
OUT_DIR="$ROOT/dist"
SKIP_BUILD=0
MAKE_DMG=1

usage() {
    sed -n '2,18p' "$0" | sed 's/^# \{0,1\}//'
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --target)
            TARGET="${2:?--target требует значение}"
            shift 2
            ;;
        --out-dir)
            OUT_DIR="${2:?--out-dir требует значение}"
            shift 2
            ;;
        --skip-build)
            SKIP_BUILD=1
            shift
            ;;
        --no-dmg)
            MAKE_DMG=0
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

case "$TARGET" in
    aarch64-apple-darwin) ARCH="arm64" ;;
    x86_64-apple-darwin)  ARCH="x64" ;;
    *)
        echo "Неподдерживаемый target: $TARGET (ожидается aarch64-apple-darwin или x86_64-apple-darwin)" >&2
        exit 1
        ;;
esac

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

VERSION="${VERSION:-$(version_from_cargo)}"
if [[ -z "$VERSION" ]]; then
    echo "Не удалось определить версию из Cargo.toml" >&2
    exit 1
fi

mkdir -p "$OUT_DIR"
OUT_DIR="$(cd "$OUT_DIR" && pwd)"

if [[ "$SKIP_BUILD" -eq 0 ]]; then
    echo "==> Сборка opencode-sandbox $VERSION для $TARGET"
    cargo build --release --locked --target "$TARGET" -p "$BIN_NAME"
fi

BIN="$ROOT/target/$TARGET/release/$BIN_NAME"
if [[ ! -x "$BIN" ]]; then
    echo "Не найден бинарник: $BIN" >&2
    exit 1
fi

APP="$OUT_DIR/$APP_NAME.app"
echo "==> Сборка бандла $APP"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

cp "$BIN" "$APP/Contents/MacOS/$BIN_NAME"
chmod 755 "$APP/Contents/MacOS/$BIN_NAME"
cp packaging/icon.icns "$APP/Contents/Resources/AppIcon.icns"
sed "s/@VERSION@/$VERSION/g" packaging/Info.plist > "$APP/Contents/Info.plist"
printf 'APPL????' > "$APP/Contents/PkgInfo"
plutil -lint "$APP/Contents/Info.plist" >/dev/null

if [[ -n "${MACOS_SIGN_IDENTITY:-}" ]]; then
    echo "==> Подпись: $MACOS_SIGN_IDENTITY"
    codesign --force --options runtime --timestamp \
        --sign "$MACOS_SIGN_IDENTITY" "$APP/Contents/MacOS/$BIN_NAME"
    codesign --force --options runtime --timestamp \
        --sign "$MACOS_SIGN_IDENTITY" "$APP"
else
    echo "==> Ad-hoc подпись (Developer ID не задан)"
    codesign --force --sign - --timestamp=none "$APP/Contents/MacOS/$BIN_NAME"
    codesign --force --sign - --timestamp=none "$APP"
fi
codesign --verify --deep --strict --verbose=2 "$APP"

notary_enabled() {
    [[ -n "${MACOS_SIGN_IDENTITY:-}" ]] || return 1
    [[ -n "${MACOS_NOTARY_PROFILE:-}" ]] && return 0
    [[ -n "${MACOS_NOTARY_APPLE_ID:-}" && -n "${MACOS_NOTARY_TEAM_ID:-}" && -n "${MACOS_NOTARY_PASSWORD:-}" ]]
}

notarize() {
    local file="$1"
    echo "==> Нотаризация $(basename "$file")"
    if [[ -n "${MACOS_NOTARY_PROFILE:-}" ]]; then
        xcrun notarytool submit "$file" --keychain-profile "$MACOS_NOTARY_PROFILE" --wait
    else
        xcrun notarytool submit "$file" \
            --apple-id "$MACOS_NOTARY_APPLE_ID" \
            --team-id "$MACOS_NOTARY_TEAM_ID" \
            --password "$MACOS_NOTARY_PASSWORD" \
            --wait
    fi
}

ZIP_NAME="OpenCode-Sandbox-${VERSION}-macos-${ARCH}.zip"
ZIP="$OUT_DIR/$ZIP_NAME"
make_zip() {
    rm -f "$ZIP"
    ditto --norsrc -c -k --keepParent "$APP" "$ZIP"
}

if notary_enabled; then
    make_zip
    notarize "$ZIP"
    xcrun stapler staple "$APP"
fi

make_zip
echo "==> Архив: $ZIP"

SUMS="SHA256SUMS-macos-${ARCH}.txt"
FILES_TO_HASH=("$ZIP_NAME")

if [[ "$MAKE_DMG" -eq 1 ]]; then
    DMG_NAME="OpenCode-Sandbox-${VERSION}-macos-${ARCH}.dmg"
    DMG="$OUT_DIR/$DMG_NAME"
    STAGE="$(mktemp -d)"
    trap 'rm -rf "$STAGE"' EXIT
    cp -R "$APP" "$STAGE/$APP_NAME.app"
    ln -s /Applications "$STAGE/Applications"
    rm -f "$DMG"
    echo "==> Образ: $DMG"
    hdiutil create -volname "$APP_NAME" -srcfolder "$STAGE" -ov -format UDZO "$DMG" >/dev/null
    if [[ -n "${MACOS_SIGN_IDENTITY:-}" ]]; then
        codesign --force --sign "$MACOS_SIGN_IDENTITY" --timestamp "$DMG"
    fi
    if notary_enabled; then
        notarize "$DMG"
        xcrun stapler staple "$DMG"
    fi
    FILES_TO_HASH+=("$DMG_NAME")
fi

(
    cd "$OUT_DIR"
    shasum -a 256 "${FILES_TO_HASH[@]}" > "$SUMS"
)
echo "==> Контрольные суммы: $OUT_DIR/$SUMS"
cat "$OUT_DIR/$SUMS"
echo "Готово: $VERSION, macOS $ARCH"
