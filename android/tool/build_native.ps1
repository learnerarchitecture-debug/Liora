# Builds the Rust FFI native libraries (libliora_ffi.so) for Android and drops
# them into android/app/src/main/jniLibs/<abi>/ so `flutter build apk` packages
# them into the APK.
#
# Requires: the Rust (MSVC) toolchain, `cargo-ndk`, and the Android NDK.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File android\tool\build_native.ps1
#   pwsh android/tool/build_native.ps1
#
# Adjust the $DevTools paths below if your toolchain lives elsewhere.

$ErrorActionPreference = 'Stop'

# Script lives at <repo>/android/tool/build_native.ps1.
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$CoreDir  = Join-Path $RepoRoot 'core'
$JniLibs  = Join-Path $RepoRoot 'android\android\app\src\main\jniLibs'

# --- Toolchain environment (edit if your devtools live elsewhere) -----------
$DevTools = 'E:\devtools'
$env:Path = @(
    (Join-Path $DevTools 'nasm\nasm-2.16.03'),
    (Join-Path $DevTools 'rustup\toolchains\stable-x86_64-pc-windows-msvc\bin'),
    (Join-Path $DevTools 'cargo\bin'),
    $env:Path
) -join ';'

if (-not $env:ANDROID_HOME) { $env:ANDROID_HOME = Join-Path $DevTools 'android-sdk' }

# Locate the NDK (prefer ANDROID_NDK_HOME, else newest under $ANDROID_HOME/ndk).
if (-not $env:ANDROID_NDK_HOME) {
    $ndkParent = Join-Path $env:ANDROID_HOME 'ndk'
    if (Test-Path $ndkParent) {
        $env:ANDROID_NDK_HOME = (Get-ChildItem $ndkParent -Directory |
            Sort-Object Name -Descending | Select-Object -First 1).FullName
    }
}

Write-Host '== Liora Android native build =='
Write-Host "  repo:    $RepoRoot"
Write-Host "  NDK:     $env:ANDROID_NDK_HOME"
Write-Host "  jniLibs: $JniLibs"

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw 'cargo not found on PATH — check the $DevTools paths at the top of this script.'
}
if (-not $env:ANDROID_NDK_HOME -or -not (Test-Path $env:ANDROID_NDK_HOME)) {
    throw 'Android NDK not found — set ANDROID_NDK_HOME or ANDROID_HOME.'
}

New-Item -ItemType Directory -Force -Path $JniLibs | Out-Null

Push-Location $CoreDir
try {
    # arm64-v8a = physical devices; x86_64 = emulators.
    cargo ndk -t arm64-v8a -t x86_64 -o $JniLibs build --release -p liora-ffi
    if ($LASTEXITCODE -ne 0) { throw "cargo ndk failed (exit $LASTEXITCODE)" }
}
finally {
    Pop-Location
}

Write-Host '== Built native libraries =='
Get-ChildItem $JniLibs -Recurse -Filter *.so | ForEach-Object {
    Write-Host ('  {0}  ({1:N1} MB)' -f $_.FullName, ($_.Length / 1MB))
}
Write-Host 'Done. Now run: flutter build apk --release'