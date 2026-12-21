param([string]$OutputDirectory = (Join-Path $PSScriptRoot '.build\windows'))

$ErrorActionPreference = 'Stop'
$target = Join-Path $PSScriptRoot '.build\cargo'
$manifest = Join-Path $PSScriptRoot 'desktop\Cargo.toml'
$priorFlags = $env:RUSTFLAGS

try {
    $env:RUSTFLAGS = "$priorFlags -C target-feature=+crt-static".Trim()
    cargo build --locked --release --manifest-path $manifest --target-dir $target
    if ($LASTEXITCODE -ne 0) { throw 'The Windows build failed.' }
    New-Item -ItemType Directory -Force -Path $OutputDirectory | Out-Null
    $exe = Join-Path $OutputDirectory 'OsuTiming.exe'
    Copy-Item -LiteralPath (Join-Path $target 'release\OsuTiming.exe') -Destination $exe -Force
    Write-Output $exe
} finally {
    $env:RUSTFLAGS = $priorFlags
}
