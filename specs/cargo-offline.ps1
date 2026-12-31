# Offline Cargo runner for ui-rune (vendored crates + local Rune git mirror).
# Works from any project path: project root is derived from this script location.
# Toolchain lookup: <root>\.cache\rust-toolchain\bin first, then user profile rustup.
# Examples:
#   powershell -ExecutionPolicy Bypass -File specs\cargo-offline.ps1 check --locked --offline
#   powershell -ExecutionPolicy Bypass -File specs\cargo-offline.ps1 test --locked --offline
#   powershell -ExecutionPolicy Bypass -File specs\cargo-offline.ps1 build --release --locked --offline
#   powershell -ExecutionPolicy Bypass -File specs\cargo-offline.ps1 run --offline -- --project .. --data-dir ..
param([Parameter(ValueFromRemainingArguments = $true)][string[]]$CargoArgs)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$rootFwd = $root -replace '\\', '/'

$tcCandidates = @(
    (Join-Path $root '.cache\rust-toolchain\bin'),
    (Join-Path $env:USERPROFILE '.rustup\toolchains\1.98.1-x86_64-pc-windows-msvc\bin')
)
$tc = $tcCandidates | Where-Object { Test-Path (Join-Path $_ 'cargo.exe') } | Select-Object -First 1
if (-not $tc) {
    Write-Error 'Rust toolchain not found (.cache\rust-toolchain\bin\cargo.exe or rustup 1.98.1).'
}
$env:Path = "$tc;$env:Path"
$env:CARGO_HOME = Join-Path $root '.cache\cargo-home'
$env:GIT_CONFIG_COUNT = '1'
$env:GIT_CONFIG_KEY_0 = 'url.file:///' + $rootFwd + '/.cache/rune-git.insteadOf'
$env:GIT_CONFIG_VALUE_0 = 'https://github.com/anomalyco/rune'

$config = Join-Path $root '.cache\cargo-offline.generated.toml'
$lines = New-Object System.Collections.Generic.List[string]
$lines.Add('[source.crates-io]')
$lines.Add('replace-with = "vendored-sources"')
$lines.Add('')
$lines.Add('[source.vendored-sources]')
$lines.Add('directory = "' + $rootFwd + '/.cache/docsrs-vendor"')
$lines.Add('')
$lines.Add('[net]')
$lines.Add('git-fetch-with-cli = true')
$lines.Add('')
$lines.Add('[target.x86_64-pc-windows-msvc]')
$lines.Add('rustflags = ["-C", "link-arg=/STACK:33554432", "--cfg", "windows_raw_dylib"]')
[System.IO.File]::WriteAllLines($config, $lines, (New-Object System.Text.UTF8Encoding($false)))

Push-Location (Join-Path $root 'ui-rune')
try {
    & (Join-Path $tc 'cargo.exe') @CargoArgs --config $config
    exit $LASTEXITCODE
} finally {
    Pop-Location
}
