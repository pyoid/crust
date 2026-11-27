# Runs Windowpane in a throwaway profile: its own settings, projects and pi
# sign-ins, so onboarding shows and nothing touches your real setup.
# Usage: script\scratch.ps1 [-Reset]
param([switch]$Reset)
$root = Join-Path $env:TEMP "windowpane-scratch"

# A running app (or a bridge it left behind) keeps files open; stop them first.
Get-Process windowpane -ErrorAction SilentlyContinue | Stop-Process -Force
Get-CimInstance Win32_Process -Filter "Name='node.exe'" |
    Where-Object { $_.CommandLine -like "*windowpane-scratch*" } |
    ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
Start-Sleep -Milliseconds 300

if ($Reset -and (Test-Path $root)) {
    Remove-Item -Recurse -Force $root -ErrorAction Stop
}
New-Item -ItemType Directory -Force $root | Out-Null
$env:HOME = $root
$env:USERPROFILE = $root
$env:PI_CODING_AGENT_DIR = Join-Path $root ".pi\agent"
Remove-Item Env:XDG_CONFIG_HOME -ErrorAction SilentlyContinue
$exe = Join-Path $PSScriptRoot "..\target\release\windowpane.exe"
Start-Process $exe
"Windowpane scratch profile: $root"
