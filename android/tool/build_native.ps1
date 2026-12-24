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

# --- Toolchain environment --------------------------------------------------
# Local developer machines may keep tools under E:\devtools; CI runners have
# them on PATH / in environment variables. Only add the devtools folders when
# they actually exist, and prefer the caller's ANDROID_HOME / ANDROID_NDK_HOME.
$DevTools = if ($env:LIORA_DEVTOOLS) { $env:LIORA_DEVTOOLS } else { 'E:\devtools' }
# Guard against a missing dev drive (CI runners have no E:): only probe the
# sub-paths when the devtools root actually exists, and never let a missing
# drive throw under $ErrorActionPreference='Stop'. CI already has
# cargo/rustc/cargo-ndk on PATH, so skipping these there is correct.
$extraPaths = @()
if (Test-Path -LiteralPath $DevTools -ErrorAction SilentlyContinue) {
    $extraPaths = @(
        (Join-Path $DevTools 'nasm\nasm-2.16.03'),
        (Join-Path $DevTools 'rustup\toolchains\stable-x86_64-pc-windows-msvc\bin'),
        (Join-Path $DevTools 'cargo\bin')
    ) | Where-Object { Test-Path -LiteralPath $_ -ErrorAction SilentlyContinue }
}
if ($extraPaths.Count -gt 0) {
    $env:Path = (@($extraPaths) + @($env:Path)) -join ';'
}

if (-not $env:ANDROID_HOME -and (Test-Path -LiteralPath (Join-Path $DevTools 'android-sdk') -ErrorAction SilentlyContinue)) {
    $env:ANDROID_HOME = Join-Path $DevTools 'android-sdk'
}
if (-not $env:ANDROID_HOME -and $env:ANDROID_SDK_ROOT) {
    $env:ANDROID_HOME = $env:ANDROID_SDK_ROOT
}

# Locate the NDK: prefer ANDROID_NDK_HOME, then the pinned version, else newest.
if (-not $env:ANDROID_NDK_HOME -and $env:ANDROID_HOME) {
    $ndkParent = Join-Path $env:ANDROID_HOME 'ndk'
    if ($env:ANDROID_NDK_VERSION) {
        $pinned = Join-Path $ndkParent $env:ANDROID_NDK_VERSION
        if (Test-Path $pinned) { $env:ANDROID_NDK_HOME = $pinned }
    }
    if (-not $env:ANDROID_NDK_HOME -and (Test-Path $ndkParent)) {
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
    # CI sets LIORA_CARGO_OFFLINE=1 when the registry cache is pre-populated.
    $cargoArgs = @('ndk', '-t', 'arm64-v8a', '-t', 'x86_64', '-o', $JniLibs, 'build', '--release', '-p', 'liora-ffi')
    if ($env:LIORA_CARGO_OFFLINE -eq '1') { $cargoArgs += '--offline' }
    cargo @cargoArgs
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