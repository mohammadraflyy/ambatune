# Runs a command with the Google sync client from ~/.ambatune/google-oauth.env (GOOGLE_CLIENT_ID,
# GOOGLE_CLIENT_SECRET) set as AMBATUNE_GOOGLE_CLIENT_ID/SECRET, which app/src/google.rs reads at
# build time. The values are never printed; keep them out of the repo.
# Usage: scripts/with-google-oauth.ps1 cargo build --release -p app
# PowerShell drops a bare --, so quote it: scripts/with-google-oauth.ps1 cargo test -p app '--' --ignored
$ErrorActionPreference = 'Stop'
$file = Join-Path $HOME '.ambatune/google-oauth.env'
$vars = @{}
foreach ($line in Get-Content $file) {
    if ($line -match '^\s*(GOOGLE_CLIENT_ID|GOOGLE_CLIENT_SECRET)\s*=\s*(.*?)\s*$') {
        $vars[$Matches[1]] = $Matches[2].Trim('"', "'")
    }
}
if ($args.Count -eq 0) { throw 'usage: scripts/with-google-oauth.ps1 <command> [args...]' }
if (-not $vars.GOOGLE_CLIENT_ID -or -not $vars.GOOGLE_CLIENT_SECRET) {
    throw "$file needs GOOGLE_CLIENT_ID and GOOGLE_CLIENT_SECRET"
}
$env:AMBATUNE_GOOGLE_CLIENT_ID = $vars.GOOGLE_CLIENT_ID
$env:AMBATUNE_GOOGLE_CLIENT_SECRET = $vars.GOOGLE_CLIENT_SECRET
# Windows PowerShell turns a native tool's stderr into errors, which Stop would make fatal.
$ErrorActionPreference = 'Continue'
try {
    $exe, $rest = $args
    & $exe @rest
    exit $LASTEXITCODE
} finally {
    Remove-Item Env:AMBATUNE_GOOGLE_CLIENT_ID, Env:AMBATUNE_GOOGLE_CLIENT_SECRET -ErrorAction SilentlyContinue
}
