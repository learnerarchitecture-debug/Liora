# Liora Linux packaging (x86_64; aarch64 supported by the script)

The native Rust desktop app (`desktop/`) runs on Linux with the same
`liora-core` engine as Windows and Android. This folder holds the Linux
desktop integration and packaging templates:

| File | Purpose |
|---|---|
| `liora.desktop` | Freedesktop launcher entry (`Exec=liora-desktop`, `Icon=liora`, `StartupWMClass=com.ayushgupta.liora`) |
| `com.ayushgupta.liora.metainfo.xml` | AppStream metadata for software centers |
| `deb-control.in` | Debian control template |
| `liora.spec.in` | RPM spec template |
| `build-linux-packages.sh` | Builds `.deb`, `.rpm` and (when `appimagetool` is available) AppImage |

Icons come from `brand/exports/linux/hicolor` (16–512 px) and are installed to
`/usr/share/icons/hicolor/<size>/apps/liora.png`; the binary is installed as
`/usr/bin/liora-desktop`.

## Building

On a Linux x86_64 host with Rust stable and the desktop build dependencies:

```bash
# Desktop system libraries (Ubuntu/Debian build deps for eframe/wgpu/winit)
sudo apt-get install -y build-essential pkg-config libx11-dev libxi-dev \
  libxcursor-dev libxrandr-dev libxinerama-dev libxkbcommon-dev \
  libwayland-dev libgl1-mesa-dev libegl1-mesa-dev rpm

cd desktop
cargo build --release --locked -p liora-desktop
cargo test --release --locked -p liora-desktop
cd ..

# Optional AppImage tooling (no FUSE required):
curl -fsSL -o /tmp/appimagetool \
  https://github.com/AppImage/AppImageKit/releases/download/continuous/appimagetool-x86_64.AppImage
chmod +x /tmp/appimagetool
(cd /tmp && ./appimagetool --appimage-extract)
export APPTIMAGETOOL=/tmp/squashfs-root/AppRun

bash desktop/installer/linux/build-linux-packages.sh 0.1.0 amd64 dist
```

Outputs:

- `dist/liora_<version>_amd64.deb`
- `dist/liora-<version>-1.x86_64.rpm`
- `dist/Liora-<version>-x86_64.AppImage`

`dpkg-deb` and `rpmbuild` are used only if present; `appimagetool` is optional
locally but is downloaded and wired up by the `linux-package` job in
`.github/workflows/release.yml`, which uploads the artifacts for the Windows
release job to attach to the draft GitHub Release.

## Status

Packaging templates and the script are committed and wired into CI/release
automation. The current development environment is Windows-only, so the Linux
binaries/packages themselves have **not** been built or runtime-tested on this
machine; they require a Linux runner or host (the CI workflow runs on
`ubuntu-22.04`). Linux builds are unsigned unless a distribution signing step
is added later.
