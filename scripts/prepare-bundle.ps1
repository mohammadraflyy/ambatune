# Builds the server and downloads yt-dlp and deno into client/, where tauri.release.json picks them up.
# The pins below are also in app/src/runtime.rs (Ambatune 2 downloads them on first launch).
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$client = Join-Path $root 'client'

$ytdlpUrl = 'https://github.com/yt-dlp/yt-dlp/releases/download/2026.12.12/yt-dlp.exe'
$ytdlpSha = '4ecf269cf8d492df9a1e5c8b52658a2b531bb18cb7739045229707fa3d8c76b6'
$denoUrl = 'https://github.com/denoland/deno/releases/download/v2.9.9/deno-x86_64-pc-windows-msvc.zip'
$denoSha = 'efdeb5d780faba02b4af2dddaaae6b360c188f97f0e43774df56e0240b7aeade'

function Get-Verified($url, $sha, $dest) {
    if ((Test-Path $dest) -and (Get-FileHash $dest -Algorithm SHA256).Hash -eq $sha) { return }
    Invoke-WebRequest $url -OutFile $dest -UseBasicParsing
    $actual = (Get-FileHash $dest -Algorithm SHA256).Hash
    if ($actual -ne $sha) {
        Remove-Item $dest
        throw "SHA256 mismatch for $url`: got $actual"
    }
}

cargo build --release -p server --manifest-path (Join-Path $root 'Cargo.toml')
if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
$binaries = New-Item -ItemType Directory -Force (Join-Path $client 'binaries')
Copy-Item (Join-Path $target 'release\ambatune-server.exe') (Join-Path $binaries 'ambatune-server-x86_64-pc-windows-msvc.exe')

$resources = New-Item -ItemType Directory -Force (Join-Path $client 'resources')
Get-Verified $ytdlpUrl $ytdlpSha (Join-Path $resources 'yt-dlp.exe')
# The zip stays as the verified cache; tauri.release.json only bundles deno.exe.
$zip = Join-Path $resources 'deno.zip'
Get-Verified $denoUrl $denoSha $zip
Expand-Archive $zip -DestinationPath $resources -Force
