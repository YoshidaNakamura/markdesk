#!/usr/bin/env bash
# Build a Debian/Ubuntu .deb package for MarkDesk.
#
# Usage:
#   packaging/linux/build-deb.sh \
#     --binary target/x86_64-unknown-linux-gnu/release/markdesk \
#     --version v0.2.0 \
#     [--output dist/markdesk_0.2.0_amd64.deb] \
#     [--output-dir dist] \
#     [--icon path/to/markdesk-256.png] \
#     [--arch amd64]

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
DESKTOP_FILE="${SCRIPT_DIR}/markdesk.desktop"

BINARY=""
VERSION=""
OUTPUT=""
OUTPUT_DIR="${REPO_ROOT}/dist"
ICON=""
ARCH="amd64"

usage() {
  cat <<'EOF'
Usage: build-deb.sh --binary <path> --version <ver> [--output <deb-path>] [--output-dir <dir>] [--icon <png-path>] [--arch <arch>]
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
    --output)
      OUTPUT="${2:-}"
      shift 2
      ;;
    --output-dir)
      OUTPUT_DIR="${2:-}"
      shift 2
      ;;
    --icon)
      ICON="${2:-}"
      shift 2
      ;;
    --arch)
      ARCH="${2:-}"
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

if [ ! -f "$DESKTOP_FILE" ]; then
  echo "Error: Desktop entry file not found: ${DESKTOP_FILE}" >&2
  exit 1
fi

if ! command -v dpkg-deb >/dev/null 2>&1; then
  echo "Error: 'dpkg-deb' is required to build a .deb package." >&2
  exit 1
fi

# Sanitize version for Debian policy (must start with a digit and use [0-9A-Za-z.+~:-]).
RAW_VER="${VERSION#v}"
DEB_VERSION="$(printf '%s' "$RAW_VER" | sed 's/[^0-9A-Za-z.+~-]/./g')"
if [[ ! "$DEB_VERSION" =~ ^[0-9] ]]; then
  DEB_VERSION="0.0.0~${DEB_VERSION:-dev}"
fi

if [ -z "$OUTPUT" ]; then
  OUTPUT="${OUTPUT_DIR}/markdesk_${DEB_VERSION}_${ARCH}.deb"
fi

# Auto-discover a 256x256 PNG icon if not explicitly provided.
if [ -z "$ICON" ]; then
  for candidate in \
    "${REPO_ROOT}/crates/markdesk-app/assets/icon/markdesk-256.png" \
    "${SCRIPT_DIR}/markdesk-256.png" \
    "${SCRIPT_DIR}/markdesk.png" \
    "${REPO_ROOT}/crates/markdesk-app/assets/markdesk.png" \
    "${REPO_ROOT}/crates/markdesk-app/assets/icon.png"; do
    if [ -f "$candidate" ]; then
      ICON="$candidate"
      break
    fi
  done
elif [ ! -f "$ICON" ]; then
  echo "Error: Specified icon file not found: ${ICON}" >&2
  exit 1
fi

TMP_WORK="$(mktemp -d)"
cleanup() {
  rm -rf "$TMP_WORK"
}
trap cleanup EXIT

PKG_ROOT="${TMP_WORK}/markdesk_${DEB_VERSION}_${ARCH}"
mkdir -p \
  "${PKG_ROOT}/DEBIAN" \
  "${PKG_ROOT}/usr/bin" \
  "${PKG_ROOT}/usr/share/applications" \
  "${PKG_ROOT}/usr/share/doc/markdesk"

install -m 0755 "$BINARY" "${PKG_ROOT}/usr/bin/markdesk"
install -m 0644 "$DESKTOP_FILE" "${PKG_ROOT}/usr/share/applications/markdesk.desktop"

if [ -n "$ICON" ]; then
  mkdir -p "${PKG_ROOT}/usr/share/icons/hicolor/256x256/apps"
  install -m 0644 "$ICON" "${PKG_ROOT}/usr/share/icons/hicolor/256x256/apps/markdesk.png"
fi

if [ -f "${REPO_ROOT}/LICENSE" ]; then
  install -m 0644 "${REPO_ROOT}/LICENSE" "${PKG_ROOT}/usr/share/doc/markdesk/copyright"
fi

INSTALLED_SIZE="$(du -sk "${PKG_ROOT}/usr" | awk '{print $1}')"

cat > "${PKG_ROOT}/DEBIAN/control" <<EOF
Package: markdesk
Version: ${DEB_VERSION}
Section: utils
Priority: optional
Architecture: ${ARCH}
Installed-Size: ${INSTALLED_SIZE}
Maintainer: Duc Minh Nguyen <YoshidaNakamura@users.noreply.github.com>
Homepage: https://github.com/YoshidaNakamura/markdesk
Depends: libc6 (>= 2.35)
Recommends: libgtk-3-0, libgl1, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libx11-6, libxcb1, xdg-desktop-portal, xdg-desktop-portal-gtk
Description: Pure-Rust Office & PDF to Markdown Workbench
 MarkDesk converts Office documents (DOCX, XLSX, PPTX, ODT, ODS), PDFs,
 EPUBs, HTML, and CSV/TSV files into clean AI/RAG-ready Markdown or JSON
 completely offline. Ships a native Desktop GUI, multi-threaded CLI, and
 stdio MCP Server in a single self-contained binary.
EOF
chmod 0644 "${PKG_ROOT}/DEBIAN/control"
chmod 0755 "${PKG_ROOT}/DEBIAN"

mkdir -p "$(dirname "$OUTPUT")"
rm -f "$OUTPUT"

DPKG_DEB_HELP="$(dpkg-deb --help 2>&1 || true)"
case "$DPKG_DEB_HELP" in
  *--root-owner-group*)
    dpkg-deb --root-owner-group --build "$PKG_ROOT" "$OUTPUT"
    ;;
  *)
    dpkg-deb --build "$PKG_ROOT" "$OUTPUT"
    ;;
esac

echo "Built Debian package: ${OUTPUT}"
