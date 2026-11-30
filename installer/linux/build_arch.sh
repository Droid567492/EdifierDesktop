#!/usr/bin/env bash
# Build a native Arch Linux package (.pkg.tar.zst) for Edifier Desktop (Tauri v2 + Rust).
# Requires: rust/cargo, node/npm, webkit2gtk-4.1, gtk3, base-devel (makepkg).
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"

APP_VERSION="$(grep -m1 '^version' src-tauri/Cargo.toml | cut -d'"' -f2)"
echo "==> Building Edifier Desktop v${APP_VERSION} Arch package (x86_64)"

echo "[1/4] Building frontend bundle..."
pushd frontend >/dev/null
npm ci
npm run build
popd >/dev/null

echo "[2/4] Building native Tauri Rust release binary..."
cargo build --release --manifest-path src-tauri/Cargo.toml
BIN_PATH="src-tauri/target/release/edifier-desktop"
if [ ! -f "$BIN_PATH" ]; then
  echo "ERROR: Expected binary at ${BIN_PATH}" >&2
  exit 1
fi
chmod +x "$BIN_PATH"

echo "[3/4] Staging PKGBUILD & payload..."
mkdir -p build dist
STAGE_DIR="${ROOT_DIR}/build/arch-stage"
rm -rf "$STAGE_DIR"
mkdir -p "${STAGE_DIR}/payload"
cp "$BIN_PATH" "${STAGE_DIR}/payload/edifier-desktop"
sed "s/^pkgver=.*/pkgver=${APP_VERSION}/" installer/linux/arch/PKGBUILD > "${STAGE_DIR}/PKGBUILD"
cp installer/linux/arch/edifier-desktop.install "${STAGE_DIR}/edifier-desktop.install"
cp installer/linux/edifier-desktop.desktop "${STAGE_DIR}/edifier-desktop.desktop"
cp src-tauri/icons/128x128@2x.png "${STAGE_DIR}/edifier-desktop.png"
cp LICENSE "${STAGE_DIR}/LICENSE"

echo "[4/4] Running makepkg..."
if [ "$(id -u)" = "0" ]; then
  if ! id builder >/dev/null 2>&1; then
    useradd -m builder
  fi
  chown -R builder:builder "$STAGE_DIR"
  su -s /bin/bash builder -c "cd '${STAGE_DIR}' && makepkg -f --noconfirm"
else
  (cd "$STAGE_DIR" && makepkg -f --noconfirm)
fi

PKG_NAME="edifier-desktop-${APP_VERSION}-1-x86_64.pkg.tar.zst"
if [ ! -f "${STAGE_DIR}/${PKG_NAME}" ]; then
  echo "ERROR: makepkg did not produce ${PKG_NAME}" >&2
  ls -la "$STAGE_DIR" >&2
  exit 1
fi
cp "${STAGE_DIR}/${PKG_NAME}" "dist/${PKG_NAME}"
ls -lh "dist/${PKG_NAME}"
