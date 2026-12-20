# Builds the spike's NSIS installer, signs it with the updater key and writes a latest.json
# that a v0.x updater accepts. Inputs: target\release\{ambatune-v2,ambatune-server}.exe and
# client\resources\{yt-dlp,deno}.exe. The key password is read into an env var, never printed.
param(
    [string]$Version = '0.5.0-spike.1',
    [string]$BaseUrl = 'http://127.0.0.1:8765',
    [string]$KeyPath = "$HOME\.tauri\ambatune.key",
    [string]$PasswordPath = "$HOME\.tauri\ambatune.password",
    # Extra makensis defines, e.g. PRODUCTNAME=AmbatuneG4,MAINBINARYNAME=ambatune-g4 for an isolated test install.
    [string[]]$NsisDefine = @()
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$out = New-Item -ItemType Directory -Force (Join-Path $root 'target\spike-installer')
$stage = New-Item -ItemType Directory -Force (Join-Path $out 'stage')

Copy-Item (Join-Path $root 'target\release\ambatune-v2.exe'), (Join-Path $root 'target\release\ambatune-server.exe') $stage
Copy-Item (Join-Path $root 'client\resources\yt-dlp.exe'), (Join-Path $root 'client\resources\deno.exe') $stage

$makensis = (Get-Command makensis -ErrorAction SilentlyContinue).Source
if (-not $makensis) {
    $makensis = Get-ChildItem "$env:LOCALAPPDATA\tauri\NSIS-*\makensis.exe" -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty FullName
}
if (-not $makensis) { throw 'makensis not found: run any tauri build once, or winget install NSIS.NSIS' }

$name = "Ambatune_${Version}_x64-setup.exe"
$installer = Join-Path $out $name
& $makensis -V2 "-DVERSION=$Version" @($NsisDefine | ForEach-Object { "-D$_" })"-DSRC=$stage" "-DOUT=$installer" (Join-Path $root 'nsis\spike.nsi')
if ($LASTEXITCODE -ne 0) { throw 'makensis failed' }

$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = (Get-Content $PasswordPath -Raw).Trim()
try {
    # --app-version binds the version into the signed trusted comment, as `tauri build` does.
    npx --yes @tauri-apps/cli@2.13.1 signer sign -f $KeyPath --app-version $Version $installer | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'signing failed' }
} finally {
    Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD
}

$sig = (Get-Content "$installer.sig" -Raw).Trim()
$entry = @{ signature = $sig; url = "$BaseUrl/$name" }
$manifest = [ordered]@{
    version   = $Version
    notes     = 'v2 spike install-over test'
    pub_date  = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ss.fffZ')
    platforms = [ordered]@{ 'windows-x86_64-nsis' = $entry; 'windows-x86_64' = $entry }
}
$json = $manifest | ConvertTo-Json -Depth 4
# UTF-8 without a BOM: the updater's JSON parser rejects a BOM.
[IO.File]::WriteAllText((Join-Path $out 'latest.json'), $json, [Text.UTF8Encoding]::new($false))

"installer: $installer"
"signature: $installer.sig"
"manifest:  $(Join-Path $out 'latest.json')"
