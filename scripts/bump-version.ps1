# Usage: scripts/bump-version.ps1 2.0.1
# Sets the version of the v2 build (app, server, audio); the release workflow checks the tag against app/Cargo.toml.
param([Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$')][string]$Version)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent

function Set-Version($file, $pattern, $replacement) {
    $path = Join-Path $root $file
    $text = [IO.File]::ReadAllText($path)
    $regex = [regex]$pattern
    if (-not $regex.IsMatch($text)) { throw "no version found in $file" }
    [IO.File]::WriteAllText($path, $regex.Replace($text, $replacement, 1))
}

foreach ($crate in 'app', 'server', 'audio') {
    Set-Version "$crate/Cargo.toml" '(?m)^version = "[^"]+"' "version = `"$Version`""
}
cargo update --workspace --manifest-path (Join-Path $root 'Cargo.toml')
