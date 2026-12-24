#!/usr/bin/env bash
# Build distributable Linux packages for the native Liora desktop app.
#
# Usage:
#   desktop/installer/linux/build-linux-packages.sh <version> <arch> [dist-dir]
#
#   version   e.g. 0.1.0 (no leading "v")
#   arch      amd64 (x86_64) or arm64 (aarch64)
#   dist-dir  output directory (default: <repo>/dist)
#
# Inputs:
#   - desktop/target/release/liora-desktop (override with LIORA_BINARY)
#   - brand/exports/linux/hicolor (icon theme tree)
#
# Outputs (in dist-dir):
#   - liora_<version>_<arch>.deb          (dpkg-deb required)
#   - liora-<version>-1.<rpmarch>.rpm     (rpmbuild required)
#   - Liora-<version>-<appimagearch>.AppImage
#         (only when APPTIMAGETOOL points to an appimagetool binary/AppRun,
#          or appimagetool is on PATH; otherwise a warning is printed)
#
# This script is runnable on Linux only. It is invoked by the
# `.github/workflows/release.yml` linux-package job.

set -euo pipefail

VERSION="${1:?usage: build-linux-packages.sh <version> <arch> [dist-dir]}"
ARCH="${2:?usage: build-linux-packages.sh <version> <arch> [dist-dir]}"

if [[ ! "$VERSION" =~ ^[A-Za-z0-9._+~-]+$ ]]; then
  echo "error: unsupported version string: $VERSION" >&2
  exit 2
fi

case "$ARCH" in
  amd64|x86_64)
    ARCH="amd64"
    RPM_ARCH="x86_64"
    APPIMAGE_ARCH="x86_64"
    ;;
  arm64|aarch64)
    ARCH="arm64"
    RPM_ARCH="aarch64"
    APPIMAGE_ARCH="aarch64"
    ;;
  *)
    echo "error: unsupported architecture: $ARCH (expected amd64 or arm64)" >&2
    exit 2
    ;;
esac

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../../.." && pwd)"
DIST_DIR="${3:-$REPO_ROOT/dist}"
BINARY="${LIORA_BINARY:-$REPO_ROOT/desktop/target/release/liora-desktop}"
HICOLOR="$REPO_ROOT/brand/exports/linux/hicolor"
TEMPLATES="$SCRIPT_DIR"

if [[ ! -x "$BINARY" ]]; then
  echo "error: release binary not found or not executable: $BINARY" >&2
  exit 1
fi
if [[ ! -d "$HICOLOR" ]]; then
  echo "error: icon theme tree not found: $HICOLOR" >&2
  exit 1
fi

mkdir -p "$DIST_DIR"
DIST_DIR="$(cd "$DIST_DIR" && pwd)"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

# ---------------------------------------------------------------------------
# Shared staged filesystem tree
# ---------------------------------------------------------------------------
STAGE="$WORK/stage"
install -Dm755 "$BINARY" "$STAGE/usr/bin/liora-desktop"
install -Dm644 "$TEMPLATES/liora.desktop" "$STAGE/usr/share/applications/liora.desktop"
install -Dm644 "$TEMPLATES/com.ayushgupta.liora.metainfo.xml" \
  "$STAGE/usr/share/metainfo/com.ayushgupta.liora.metainfo.xml"
mkdir -p "$STAGE/usr/share/icons/hicolor"
cp -a "$HICOLOR/." "$STAGE/usr/share/icons/hicolor/"

# ---------------------------------------------------------------------------
# Debian package
# ---------------------------------------------------------------------------
build_deb() {
  if ! command -v dpkg-deb >/dev/null 2>&1; then
    echo "warning: dpkg-deb not found; skipping .deb" >&2
    return 0
  fi
  local debroot="$WORK/deb"
  cp -a "$STAGE" "$debroot"
  mkdir -p "$debroot/DEBIAN"
  local installed_size
  installed_size="$(du -sk "$STAGE" | cut -f1)"
  sed -e "s|@VERSION@|$VERSION|g" \
      -e "s|@DEB_ARCH@|$ARCH|g" \
      -e "s|@INSTALLED_SIZE@|$installed_size|g" \
      "$TEMPLATES/deb-control.in" > "$debroot/DEBIAN/control"
  local out="$DIST_DIR/liora_${VERSION}_${ARCH}.deb"
  dpkg-deb --root-owner-group --build "$debroot" "$out" >/dev/null
  echo "built $out"
}

# ---------------------------------------------------------------------------
# RPM package
# ---------------------------------------------------------------------------
build_rpm() {
  if ! command -v rpmbuild >/dev/null 2>&1; then
    echo "warning: rpmbuild not found; skipping .rpm" >&2
    return 0
  fi
  local top="$WORK/rpmbuild"
  mkdir -p "$top/BUILD" "$top/RPMS" "$top/SOURCES" "$top/SPECS" "$top/SRPMS"
  local spec="$top/SPECS/liora.spec"
  sed -e "s|@VERSION@|$VERSION|g" \
      -e "s|@RPM_ARCH@|$RPM_ARCH|g" \
      -e "s|@STAGE@|$STAGE|g" \
      "$TEMPLATES/liora.spec.in" > "$spec"
  rpmbuild -bb --quiet \
    --define "_topdir $top" \
    --define "_build_id_links none" \
    "$spec"
  local built
  built="$(find "$top/RPMS" -type f -name '*.rpm' | head -n 1)"
  if [[ -z "$built" ]]; then
    echo "error: rpmbuild produced no package" >&2
    exit 1
  fi
  local out="$DIST_DIR/liora-${VERSION}-1.${RPM_ARCH}.rpm"
  cp "$built" "$out"
  echo "built $out"
}

# ---------------------------------------------------------------------------
# AppImage
# ---------------------------------------------------------------------------
build_appimage() {
  local tool="${APPTIMAGETOOL:-}"
  if [[ -z "$tool" ]] && command -v appimagetool >/dev/null 2>&1; then
    tool="$(command -v appimagetool)"
  fi
  if [[ -z "$tool" ]]; then
    echo "warning: appimagetool not available (set APPTIMAGETOOL); skipping AppImage" >&2
    return 0
  fi
  if [[ ! -x "$tool" ]]; then
    echo "error: APPTIMAGETOOL is not executable: $tool" >&2
    exit 1
  fi
  local appdir="$WORK/AppDir"
  cp -a "$STAGE/." "$appdir/"
  ln -s usr/bin/liora-desktop "$appdir/AppRun"
  cp "$TEMPLATES/liora.desktop" "$appdir/liora.desktop"
  cp "$HICOLOR/512x512/apps/liora.png" "$appdir/liora.png"
  ln -s liora.png "$appdir/.DirIcon"
  local out="$DIST_DIR/Liora-${VERSION}-${APPIMAGE_ARCH}.AppImage"
  # `APPTIMAGETOOL` may point at the extracted `squashfs-root/AppRun` (used on
  # CI runners without FUSE): that build of appimagetool accepts the same
  # arguments as the AppImage itself.
  ARCH="$APPIMAGE_ARCH" "$tool" "$appdir" "$out"
  chmod +x "$out"
  echo "built $out"
}

build_deb
build_rpm
build_appimage

echo "Linux packaging complete for version $VERSION ($ARCH)."
