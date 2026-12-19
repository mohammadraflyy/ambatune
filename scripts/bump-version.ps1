# Usage: scripts/bump-version.ps1 0.2.0
param([Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent

function Set-Version($file, $pattern, $replacement) {
    $path = Join-Path $root $file
    $text = [IO.File]::ReadAllText($path)
    $regex = [regex]$pattern
    if (-not $regex.IsMatch($text)) { throw "no version found in $file" }
    [IO.File]::WriteAllText($path, $regex.Replace($text, $replacement, 1))
}

Set-Version 'client/tauri.conf.json' '"version": "[^"]+"' "`"version`": `"$Version`""
Set-Version 'client/Cargo.toml' '(?m)^version = "[^"]+"' "version = `"$Version`""
Set-Version 'server/Cargo.toml' '(?m)^version = "[^"]+"' "version = `"$Version`""
cargo update --workspace --manifest-path (Join-Path $root 'Cargo.toml')
