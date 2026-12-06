#!/usr/bin/env sh
# Install the Atlas CLI (`atlas`) on Linux or macOS with zero sudo required.
#
#   curl -fsSL https://raw.githubusercontent.com/Prometheus-Dynamics/Atlas-Hardware-Manager/next/install.sh | sh
#
# Environment overrides:
#   ATLAS_VERSION      Release tag to install (default: latest release)
#   ATLAS_INSTALL_DIR  Destination directory (default: ~/.local/bin)
#   ATLAS_REPO         GitHub owner/repo (default: Prometheus-Dynamics/Atlas-Hardware-Manager)
set -eu

REPO="${ATLAS_REPO:-Prometheus-Dynamics/Atlas-Hardware-Manager}"
INSTALL_DIR="${ATLAS_INSTALL_DIR:-$HOME/.local/bin}"
VERSION="${ATLAS_VERSION:-}"

need() {
  command -v "$1" >/dev/null 2>&1 || {
    echo "atlas-install: required command not found: $1" >&2
    exit 1
  }
}

need curl
need tar

OS=$(uname -s)
ARCH=$(uname -m)

case "$OS" in
  Linux)
    case "$ARCH" in
      x86_64|amd64) TRIPLE="x86_64-unknown-linux-gnu" ;;
      aarch64|arm64) TRIPLE="aarch64-unknown-linux-gnu" ;;
      *) echo "atlas-install: unsupported Linux architecture: $ARCH" >&2; exit 1 ;;
    esac
    ;;
  Darwin)
    case "$ARCH" in
      arm64|aarch64) TRIPLE="aarch64-apple-darwin" ;;
      x86_64) TRIPLE="x86_64-apple-darwin" ;;
      *) echo "atlas-install: unsupported macOS architecture: $ARCH" >&2; exit 1 ;;
    esac
    ;;
  *)
    echo "atlas-install: unsupported OS: $OS (use install.ps1 on Windows)" >&2
    exit 1
    ;;
esac

if [ -z "$VERSION" ]; then
  VERSION=$(curl -fsSL "https://api.github.com/repos/${REPO}/releases/latest" \
    | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' \
    | head -n 1)
  if [ -z "$VERSION" ]; then
    echo "atlas-install: could not determine latest release tag from GitHub (set ATLAS_VERSION=v...)" >&2
    exit 1
  fi
fi

CLEAN_VER="${VERSION#v}"
ARCHIVE="atlas-${CLEAN_VER}-${TRIPLE}.tar.gz"
BASE_URL="https://github.com/${REPO}/releases/download/${VERSION}"

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

echo "Downloading ${ARCHIVE} (${VERSION})..."
curl -fsSL "${BASE_URL}/${ARCHIVE}" -o "${TMP}/${ARCHIVE}"

if curl -fsSL "${BASE_URL}/SHA256SUMS.txt" -o "${TMP}/SHA256SUMS.txt" 2>/dev/null; then
  EXPECTED=$(awk -v f="$ARCHIVE" '$2 == f || $2 == "*" f { print $1; exit }' "${TMP}/SHA256SUMS.txt")
  if [ -n "$EXPECTED" ]; then
    if command -v sha256sum >/dev/null 2>&1; then
      ACTUAL=$(sha256sum "${TMP}/${ARCHIVE}" | awk '{ print $1 }')
    elif command -v shasum >/dev/null 2>&1; then
      ACTUAL=$(shasum -a 256 "${TMP}/${ARCHIVE}" | awk '{ print $1 }')
    else
      ACTUAL=""
    fi
    if [ -n "$ACTUAL" ] && [ "$ACTUAL" != "$EXPECTED" ]; then
      echo "atlas-install: SHA-256 mismatch for ${ARCHIVE}!" >&2
      echo "  expected: ${EXPECTED}" >&2
      echo "  actual:   ${ACTUAL}" >&2
      exit 1
    fi
    echo "Verified SHA-256 checksum."
  fi
fi

tar -xzf "${TMP}/${ARCHIVE}" -C "$TMP"
BIN_PATH=$(find "$TMP" -type f -name atlas | head -n 1)
if [ -z "$BIN_PATH" ]; then
  echo "atlas-install: archive ${ARCHIVE} did not contain an 'atlas' binary" >&2
  exit 1
fi

mkdir -p "$INSTALL_DIR"
install -m 0755 "$BIN_PATH" "${INSTALL_DIR}/atlas"
echo "Installed atlas to ${INSTALL_DIR}/atlas"

case ":${PATH}:" in
  *":${INSTALL_DIR}:"*) ;;
  *)
    echo ""
    echo "Note: ${INSTALL_DIR} is not on your PATH. Add this to your shell profile:"
    echo "  export PATH=\"${INSTALL_DIR}:\$PATH\""
    ;;
esac

if [ "$OS" = "Linux" ]; then
  echo ""
  echo "For the full Desktop app + automatic USB udev rules (no sudo needed to flash boards),"
  echo "install the .deb, .rpm, or .AppImage package from:"
  echo "  https://github.com/${REPO}/releases/tag/${VERSION}"
fi
