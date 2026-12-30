#!/usr/bin/env bash
# Build MarkDesk.app bundle and drag-to-Applications .dmg on macOS.
#
# Usage:
#   packaging/macos/build-dmg.sh \
#     --binary target/aarch64-apple-darwin/release/markdesk \
#     --version v0.2.0 \
#     --target aarch64-apple-darwin \
#     --output dist/MarkDesk-v0.2.0-aarch64-apple-darwin.dmg \
#     [--icon path/to/markdesk.icns] \
#     [--stage-only path/to/dir]

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
PLIST_TEMPLATE="${SCRIPT_DIR}/Info.plist.template"

BINARY=""
VERSION=""
TARGET=""
OUTPUT=""
ICON=""
STAGE_ONLY=""

usage() {
  cat <<'EOF'
Usage: build-dmg.sh --binary <path> --version <ver> [--target <triple>] [--output <dmg-path>] [--icon <icns-path>] [--stage-only <dir>]
EOF
}

while [ $# -gt 0 ]; do
  case "$1" in
    --binary)
      BINARY="${2:-}"
      shift 2
      ;;
    --version)
      VERSION="${2:-}"
      shift 2
      ;;
    --target)
      TARGET="${2:-}"
      shift 2
      ;;
    --output)
      OUTPUT="${2:-}"
      shift 2
      ;;
    --icon)
      ICON="${2:-}"
      shift 2
      ;;
    --stage-only)
      STAGE_ONLY="${2:-}"
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Error: Unknown argument: $1" >&2
      usage >&2
      exit 1
      ;;
  esac
done

if [ -z "$BINARY" ] || [ -z "$VERSION" ]; then
  echo "Error: --binary and --version are required." >&2
  usage >&2
  exit 1
fi

if [ ! -f "$BINARY" ]; then
  echo "Error: Binary not found: ${BINARY}" >&2
  exit 1
fi

if [ ! -f "$PLIST_TEMPLATE" ]; then
  echo "Error: Info.plist template not found: ${PLIST_TEMPLATE}" >&2
  exit 1
fi

SAFE_VERSION="${VERSION//\//-}"
PLIST_VERSION="${SAFE_VERSION#v}"
if [[ ! "$PLIST_VERSION" =~ ^[0-9]+(\.[0-9]+)* ]]; then
  PLIST_VERSION="0.0.0"
fi
BUNDLE_VERSION="${PLIST_VERSION%%-*}"

if [ -z "$OUTPUT" ] && [ -z "$STAGE_ONLY" ]; then
  if [ -n "$TARGET" ]; then
    OUTPUT="${REPO_ROOT}/dist/MarkDesk-${SAFE_VERSION}-${TARGET}.dmg"
  else
    OUTPUT="${REPO_ROOT}/dist/MarkDesk-${SAFE_VERSION}.dmg"
  fi
fi

TMP_WORK=""
GENERATED_ICNS_DIR=""
cleanup() {
  if [ -n "$TMP_WORK" ] && [ -d "$TMP_WORK" ]; then
    rm -rf "$TMP_WORK"
  fi
  if [ -n "$GENERATED_ICNS_DIR" ] && [ -d "$GENERATED_ICNS_DIR" ]; then
    rm -rf "$GENERATED_ICNS_DIR"
  fi
}
trap cleanup EXIT

# Auto-discover or generate a real .icns from the existing PNG icon assets.
if [ -z "$ICON" ]; then
  for candidate in \
    "${SCRIPT_DIR}/markdesk.icns" \
    "${REPO_ROOT}/crates/markdesk-app/assets/icon/markdesk.icns" \
    "${REPO_ROOT}/crates/markdesk-app/assets/markdesk.icns" \
    "${REPO_ROOT}/crates/markdesk-app/assets/icon.icns"; do
    if [ -f "$candidate" ]; then
      ICON="$candidate"
      break
    fi
  done
elif [ ! -f "$ICON" ]; then
  echo "Error: Specified icon file not found: ${ICON}" >&2
  exit 1
fi

if [ -z "$ICON" ]; then
  PNG_256="${REPO_ROOT}/crates/markdesk-app/assets/icon/markdesk-256.png"
  PNG_512="${REPO_ROOT}/crates/markdesk-app/assets/icon/markdesk-512.png"
  if [ ! -f "$PNG_256" ]; then
    echo "Error: 256px icon asset not found: ${PNG_256}" >&2
    exit 1
  fi
  # Portable template: BSD/macOS `mktemp -t prefix.XXXXXX` can leave XXXXXX literal.
  GENERATED_ICNS_DIR="$(mktemp -d "${TMPDIR:-/tmp}/markdesk-icns.XXXXXX")"
  GENERATED_ICNS="${GENERATED_ICNS_DIR}/markdesk.icns"
  python3 "${SCRIPT_DIR}/make-icns.py" \
    --png-256 "$PNG_256" \
    --png-512 "$PNG_512" \
    --output "$GENERATED_ICNS"
  ICON="$GENERATED_ICNS"
fi

if [ -n "$STAGE_ONLY" ]; then
  DMG_STAGE="$STAGE_ONLY"
  rm -rf "$DMG_STAGE"
  mkdir -p "$DMG_STAGE"
else
  TMP_WORK="$(mktemp -d)"
  DMG_STAGE="${TMP_WORK}/dmg-stage"
  mkdir -p "$DMG_STAGE"
fi

APP_DIR="${DMG_STAGE}/MarkDesk.app"
CONTENTS_DIR="${APP_DIR}/Contents"
MACOS_DIR="${CONTENTS_DIR}/MacOS"
RESOURCES_DIR="${CONTENTS_DIR}/Resources"

mkdir -p "$MACOS_DIR" "$RESOURCES_DIR"

cp "$BINARY" "${MACOS_DIR}/markdesk"
chmod 0755 "${MACOS_DIR}/markdesk"

printf 'APPL????' > "${CONTENTS_DIR}/PkgInfo"

if [ -z "$ICON" ] || [ ! -f "$ICON" ]; then
  echo "Error: macOS bundle requires a generated markdesk.icns icon." >&2
  exit 1
fi
cp "$ICON" "${RESOURCES_DIR}/markdesk.icns"
ICON_BLOCK=$'    <key>CFBundleIconFile</key>\n    <string>markdesk</string>'

export PLIST_TEMPLATE PLIST_VERSION BUNDLE_VERSION ICON_BLOCK
export PLIST_OUT="${CONTENTS_DIR}/Info.plist"
python3 - <<'PY'
import os
from pathlib import Path

template = Path(os.environ["PLIST_TEMPLATE"]).read_text(encoding="utf-8")
icon_block = os.environ["ICON_BLOCK"]
rendered = (
    template
    .replace("__VERSION__", os.environ["PLIST_VERSION"])
    .replace("__BUNDLE_VERSION__", os.environ["BUNDLE_VERSION"])
)
if icon_block:
    rendered = rendered.replace("__ICON_BLOCK__", icon_block)
else:
    rendered = rendered.replace("__ICON_BLOCK__\n", "").replace("__ICON_BLOCK__", "")
Path(os.environ["PLIST_OUT"]).write_text(rendered, encoding="utf-8")
PY

if [ -f "${REPO_ROOT}/LICENSE" ]; then
  cp "${REPO_ROOT}/LICENSE" "${DMG_STAGE}/LICENSE"
fi

ln -s /Applications "${DMG_STAGE}/Applications"

# Apply an ad-hoc signature on macOS so Apple Silicon / Intel bundles have a consistent signature.
if command -v codesign >/dev/null 2>&1; then
  codesign --force --deep --sign - "$APP_DIR"
fi

if [ -n "$STAGE_ONLY" ]; then
  echo "Staged MarkDesk.app bundle at ${APP_DIR}"
  exit 0
fi

if ! command -v hdiutil >/dev/null 2>&1; then
  echo "Error: 'hdiutil' is required to build a .dmg (run this script on macOS)." >&2
  exit 1
fi

mkdir -p "$(dirname "$OUTPUT")"
rm -f "$OUTPUT"

hdiutil create \
  -volname "MarkDesk" \
  -srcfolder "$DMG_STAGE" \
  -ov \
  -format UDZO \
  "$OUTPUT"

echo "Built macOS disk image: ${OUTPUT}"
