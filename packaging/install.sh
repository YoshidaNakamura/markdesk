#!/bin/sh
# MarkDesk 1-line installer for Linux and macOS.
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/YoshidaNakamura/markdesk/main/packaging/install.sh | sh
#
# Optional environment variables:
#   MARKDESK_VERSION      Release version/tag to install (e.g. "v0.2.0" or "0.2.0"). Defaults to latest.
#   MARKDESK_INSTALL_DIR  Destination directory for the `markdesk` binary.
#                         Defaults to /usr/local/bin if writable, otherwise $HOME/.local/bin.
#   MARKDESK_REPO         GitHub repository in owner/name format (default: YoshidaNakamura/markdesk).

set -eu

REPO="${MARKDESK_REPO:-YoshidaNakamura/markdesk}"
TMP_DIR=""

log() {
  printf '%s\n' "$*"
}

err() {
  printf 'Error: %s\n' "$*" >&2
}

cleanup() {
  if [ -n "${TMP_DIR}" ] && [ -d "${TMP_DIR}" ]; then
    rm -rf "${TMP_DIR}"
  fi
}

trap cleanup EXIT INT TERM

need_cmd() {
  if ! command -v "$1" >/dev/null 2>&1; then
    err "Required command '$1' was not found in PATH."
    exit 1
  fi
}

download_file() {
  url="$1"
  dest="$2"
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL --retry 3 --retry-delay 1 -o "$dest" "$url"
  elif command -v wget >/dev/null 2>&1; then
    wget -qO "$dest" "$url"
  else
    err "Either 'curl' or 'wget' is required to download MarkDesk."
    exit 1
  fi
}

resolve_latest_tag() {
  tag=""

  # Prefer HTTP redirect from /releases/latest to avoid GitHub API rate limits.
  if command -v curl >/dev/null 2>&1; then
    effective_url="$(curl -fsSL -o /dev/null -w '%{url_effective}' "https://github.com/${REPO}/releases/latest" 2>/dev/null || true)"
    tag="$(printf '%s' "$effective_url" | sed -n 's|.*/releases/tag/\([^/?#]*\).*|\1|p')"
  fi

  # Fallback to GitHub Releases API (supports wget and environments where redirect URL isn't resolved).
  if [ -z "$tag" ]; then
    api_json="$TMP_DIR/latest.json"
    download_file "https://api.github.com/repos/${REPO}/releases/latest" "$api_json"
    tag="$(sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$api_json" | head -n 1)"
  fi

  if [ -z "$tag" ]; then
    err "Could not determine the latest MarkDesk release tag from https://github.com/${REPO}/releases."
    exit 1
  fi

  printf '%s' "$tag"
}

detect_target() {
  os_name="$(uname -s)"
  arch_name="$(uname -m)"

  case "$os_name" in
    Linux)
      case "$arch_name" in
        x86_64|amd64)
          printf '%s' "x86_64-unknown-linux-gnu"
          ;;
        *)
          err "Unsupported Linux architecture: ${arch_name}."
          err "Pre-built Linux binaries are currently available for x86_64. You can build from source with:"
          err "  cargo install --git https://github.com/${REPO} markdesk-app"
          exit 1
          ;;
      esac
      ;;
    Darwin)
      case "$arch_name" in
        arm64|aarch64)
          printf '%s' "aarch64-apple-darwin"
          ;;
        x86_64|amd64)
          printf '%s' "x86_64-apple-darwin"
          ;;
        *)
          err "Unsupported macOS architecture: ${arch_name}."
          exit 1
          ;;
      esac
      ;;
    *)
      err "Unsupported operating system: ${os_name}."
      err "For Windows, use the PowerShell installer instead:"
      err "  irm https://raw.githubusercontent.com/${REPO}/main/packaging/install.ps1 | iex"
      exit 1
      ;;
  esac
}

compute_sha256() {
  file_path="$1"
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$file_path" | awk '{print tolower($1)}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$file_path" | awk '{print tolower($1)}'
  else
    err "Neither 'sha256sum' nor 'shasum' was found to verify the download checksum."
    exit 1
  fi
}

main() {
  need_cmd tar
  need_cmd awk
  need_cmd sed
  need_cmd mktemp

  OS_NAME="$(uname -s)"
  TARGET="$(detect_target)"

  TMP_DIR="$(mktemp -d 2>/dev/null || mktemp -d -t markdesk-install)"

  if [ -n "${MARKDESK_VERSION:-}" ]; then
    RAW_VER="$(printf '%s' "${MARKDESK_VERSION}" | tr -d '[:space:]')"
    case "$RAW_VER" in
      v*) TAG="$RAW_VER" ;;
      *)  TAG="v${RAW_VER}" ;;
    esac
  else
    log "Resolving latest MarkDesk release..."
    TAG="$(resolve_latest_tag)"
  fi

  ARCHIVE_NAME="markdesk-${TAG}-${TARGET}.tar.gz"
  BASE_URL="https://github.com/${REPO}/releases/download/${TAG}"
  ARCHIVE_URL="${BASE_URL}/${ARCHIVE_NAME}"
  SUMS_URL="${BASE_URL}/SHA256SUMS.txt"

  ARCHIVE_PATH="${TMP_DIR}/${ARCHIVE_NAME}"
  SUMS_PATH="${TMP_DIR}/SHA256SUMS.txt"

  log "Downloading ${ARCHIVE_NAME} (${TAG})..."
  download_file "$ARCHIVE_URL" "$ARCHIVE_PATH"

  log "Downloading SHA256SUMS.txt..."
  download_file "$SUMS_URL" "$SUMS_PATH"

  EXPECTED_SHA="$(awk -v name="$ARCHIVE_NAME" '
    {
      fname = $2
      sub(/^\*/, "", fname)
      if (fname == name) {
        print tolower($1)
        exit
      }
    }
  ' "$SUMS_PATH")"

  if [ -z "$EXPECTED_SHA" ]; then
    err "Checksum entry for '${ARCHIVE_NAME}' was not found in SHA256SUMS.txt."
    exit 1
  fi

  ACTUAL_SHA="$(compute_sha256 "$ARCHIVE_PATH")"
  if [ "$ACTUAL_SHA" != "$EXPECTED_SHA" ]; then
    err "SHA-256 checksum verification failed for ${ARCHIVE_NAME}!"
    err "  Expected: ${EXPECTED_SHA}"
    err "  Actual:   ${ACTUAL_SHA}"
    exit 1
  fi
  log "Verified SHA-256 checksum (${ACTUAL_SHA})."

  EXTRACT_DIR="${TMP_DIR}/extract"
  mkdir -p "$EXTRACT_DIR"
  tar -xzf "$ARCHIVE_PATH" -C "$EXTRACT_DIR"

  BIN_SRC="${EXTRACT_DIR}/markdesk-${TAG}-${TARGET}/markdesk"
  if [ ! -f "$BIN_SRC" ]; then
    BIN_SRC="${EXTRACT_DIR}/markdesk"
  fi
  if [ ! -f "$BIN_SRC" ]; then
    err "Could not locate the 'markdesk' binary inside ${ARCHIVE_NAME}."
    exit 1
  fi

  if [ -n "${MARKDESK_INSTALL_DIR:-}" ]; then
    INSTALL_DIR="${MARKDESK_INSTALL_DIR}"
  elif [ -d "/usr/local/bin" ] && [ -w "/usr/local/bin" ]; then
    INSTALL_DIR="/usr/local/bin"
  else
    INSTALL_DIR="${HOME}/.local/bin"
  fi

  mkdir -p "$INSTALL_DIR"
  DEST_BIN="${INSTALL_DIR}/markdesk"
  STAGED_BIN="${INSTALL_DIR}/.markdesk.tmp.$$"

  cp "$BIN_SRC" "$STAGED_BIN"
  chmod 0755 "$STAGED_BIN"
  mv -f "$STAGED_BIN" "$DEST_BIN"

  log ""
  log "Installed MarkDesk to ${DEST_BIN}"
  log "Requested release: ${TAG}"
  if [ "$OS_NAME" = "Darwin" ]; then
    log "macOS builds are unsigned and unnotarized. Gatekeeper may block the first launch."
    log "If macOS blocks the binary, open System Settings → Privacy & Security and choose Open Anyway."
    log "This installer does not clear the quarantine attribute and does not execute the binary as a trust probe."
  elif "$DEST_BIN" --version >/dev/null 2>&1; then
    log "Version: $("$DEST_BIN" --version)"
  fi

  case ":${PATH:-}:" in
    *":${INSTALL_DIR}:"*)
      log "Run 'markdesk' for the Desktop GUI, 'markdesk --help' for CLI, or 'markdesk mcp' for MCP Server."
      ;;
    *)
      log ""
      log "Note: '${INSTALL_DIR}' is not currently in your PATH."
      log "Add it to your shell profile (~/.bashrc, ~/.zshrc, etc.):"
      log "  export PATH=\"${INSTALL_DIR}:\$PATH\""
      ;;
  esac
}

main "$@"
