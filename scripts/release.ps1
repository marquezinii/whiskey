# Builds a release as the release workflow does, in dist\:
#
#   whiskey-v<version>-windows-x64.zip (+ .sha256)   the package, for the launcher's own updates
#                                                    and for those who want no installer
#   Whiskey-Setup-<version>.exe (+ .sha256)          the installer (NSIS: makensis on the path)
#
#   scripts\release.ps1 [-SkipBuild] [-SkipInstaller]
#
# The version is the workspace's (Cargo.toml). The launcher is built for any processor (it
# tells one without AVX2 the layer cannot run there); the layer with fat LTO, one code unit and
# x86-64-v3 (AVX2).
param([switch]$SkipBuild, [switch]$SkipInstaller)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$version = (Select-String -LiteralPath (Join-Path $root 'Cargo.toml') -Pattern '^version = "(.+)"$').Matches[0].Groups[1].Value
if (-not $version) { throw 'the version was not found in Cargo.toml' }
$tag = "v$version"

if (-not $SkipBuild) {
    cargo build --locked --release -p whiskey-launcher
    if ($LASTEXITCODE -ne 0) { throw 'the launcher did not build' }
    $env:RUSTFLAGS = '-C target-cpu=x86-64-v3'
    $env:CARGO_PROFILE_RELEASE_LTO = 'fat'
    $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '1'
    try {
        cargo build --locked --release -p whiskey
        if ($LASTEXITCODE -ne 0) { throw 'the layer did not build' }
    }
    finally {
        Remove-Item Env:RUSTFLAGS, Env:CARGO_PROFILE_RELEASE_LTO, Env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS -ErrorAction SilentlyContinue
    }
}

$dist = Join-Path $root 'dist'
$name = "whiskey-$tag-windows-x64"
$package = Join-Path $dist $name
if (Test-Path -LiteralPath $dist) { Remove-Item -LiteralPath $dist -Recurse -Force }
New-Item -ItemType Directory -Force $dist | Out-Null

$redist = Join-Path $root 'redist'
if (-not (Test-Path -LiteralPath (Join-Path $redist 'D3D12\D3D12Core.dll'))) {
    & (Join-Path $PSScriptRoot 'redist.ps1') -Out $redist
}
& (Join-Path $PSScriptRoot 'package.ps1') -Redist $redist -Out $package

function Write-Sum([string]$file) {
    $hash = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant()
    # As sha256sum writes it: the hash, two spaces, the file's name.
    [IO.File]::WriteAllText("$file.sha256", "$hash  $(Split-Path -Leaf $file)`n")
}

$zip = Join-Path $dist "$name.zip"
Compress-Archive -Path (Join-Path $package '*') -DestinationPath $zip
Write-Sum $zip

if (-not $SkipInstaller) {
    $makensis = (Get-Command makensis -ErrorAction SilentlyContinue).Source
    if (-not $makensis) {
        $makensis = @("${env:ProgramFiles(x86)}\NSIS\makensis.exe", "$env:ProgramFiles\NSIS\makensis.exe") |
            Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
    }
    if (-not $makensis) { throw 'makensis was not found: install NSIS 3, or pass -SkipInstaller' }
    $setup = Join-Path $dist "Whiskey-Setup-$version.exe"
    # Windows' version fields take numbers only: a test version's suffix (-beta.1) is left out of them.
    $numbers = $version -replace '-.*$', ''
    & $makensis /V2 "/DVERSION=$version" "/DVIVERSION=$numbers" "/DPAYLOAD=$package" "/DOUTFILE=$setup" (Join-Path $root 'installer\whiskey.nsi')
    if ($LASTEXITCODE -ne 0) { throw 'the installer did not build' }
    Write-Sum $setup
}

Remove-Item -LiteralPath $package -Recurse -Force
Get-ChildItem -LiteralPath $dist | ForEach-Object { Write-Host ("{0,12:N0}  {1}" -f $_.Length, $_.Name) }
