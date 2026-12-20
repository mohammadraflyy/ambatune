# Builds Ambatune 2's NSIS installer, signs it with the updater key and writes latest.json in the
# schema v0.x's Tauri updater and v2's updater both read. Run after `cargo build --release -p server -p app`
# and scripts/prepare-bundle.ps1 (which fetches the pinned yt-dlp and deno into client\resources).
# Signing key: $env:TAURI_SIGNING_PRIVATE_KEY (CI secret) or -KeyPath/-PasswordPath (local).
param(
    [string]$Version,
    # Where the installer will be downloadable from; latest.json points there.
    [string]$BaseUrl,
    [string]$Notes = '',
    [string]$KeyPath = "$HOME\.tauri\ambatune.key",
    [string]$PasswordPath = "$HOME\.tauri\ambatune.password",
    # Extra makensis defines, e.g. PRODUCTNAME=AmbatuneG4,MAINBINARYNAME=ambatune-g4 for an isolated test install.
    [string[]]$NsisDefine = @(),
    [string]$OutDir
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
if (-not $Version) {
    $Version = ([regex]'(?m)^version = "([^"]+)"').Match((Get-Content (Join-Path $root 'app\Cargo.toml') -Raw)).Groups[1].Value
}
if (-not $BaseUrl) { $BaseUrl = "https://github.com/mohammadraflyy/ambatune/releases/download/v$Version" }
if (-not $OutDir) { $OutDir = Join-Path $root 'target\installer' }
$out = New-Item -ItemType Directory -Force $OutDir
$stage = New-Item -ItemType Directory -Force (Join-Path $out 'stage')

$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
Copy-Item (Join-Path $target 'release\ambatune-v2.exe'), (Join-Path $target 'release\ambatune-server.exe') $stage
Copy-Item (Join-Path $root 'client\resources\yt-dlp.exe'), (Join-Path $root 'client\resources\deno.exe') $stage
Copy-Item (Join-Path $root 'app\icons\icon.ico') $stage

$makensis = (Get-Command makensis -ErrorAction SilentlyContinue).Source
if (-not $makensis) {
    $makensis = @("${env:ProgramFiles(x86)}\NSIS\makensis.exe", "$env:ProgramFiles\NSIS\makensis.exe") + @(Get-ChildItem "$env:LOCALAPPDATA\tauri\NSIS-*\makensis.exe" -ErrorAction SilentlyContinue | ForEach-Object FullName) |
        Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
}
if (-not $makensis) { throw 'makensis not found: winget install NSIS.NSIS (or choco install nsis)' }

$name = "Ambatune_${Version}_x64-setup.exe"
$installer = Join-Path $out $name
$vi = (($Version -split '-')[0]) + '.0'
& $makensis -V2 "-DVERSION=$Version" "-DVIVERSION=$vi" @($NsisDefine | ForEach-Object { "-D$_" }) "-DSRC=$stage" "-DOUT=$installer" (Join-Path $root 'nsis\installer.nsi')
if ($LASTEXITCODE -ne 0) { throw 'makensis failed' }

# --app-version binds the version into the signed trusted comment, as `tauri build` does.
if ($env:TAURI_SIGNING_PRIVATE_KEY) {
    npx --yes @tauri-apps/cli@2.13.1 signer sign --app-version $Version $installer | Out-Null
} else {
    $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = (Get-Content $PasswordPath -Raw).Trim()
    try {
        npx --yes @tauri-apps/cli@2.13.1 signer sign -f $KeyPath --app-version $Version $installer | Out-Null
    } finally {
        Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD
    }
}
if ($LASTEXITCODE -ne 0) { throw 'signing failed' }

$sig = (Get-Content "$installer.sig" -Raw).Trim()
$entry = [ordered]@{ signature = $sig; url = "$BaseUrl/$name" }
$manifest = [ordered]@{
    version   = $Version
    notes     = $Notes
    pub_date  = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ss.fffZ')
    platforms = [ordered]@{ 'windows-x86_64-nsis' = $entry; 'windows-x86_64' = $entry }
}
# UTF-8 without a BOM: the updater's JSON parser rejects a BOM.
[IO.File]::WriteAllText((Join-Path $out 'latest.json'), ($manifest | ConvertTo-Json -Depth 4), [Text.UTF8Encoding]::new($false))

"installer: $installer"
"signature: $installer.sig"
"manifest:  $(Join-Path $out 'latest.json')"
