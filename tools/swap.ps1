# Swaps the running Dockyard.exe for a freshly built one and starts it. Stops only the program itself: the guard (--guard)
# ends on its own after it, and the go-between (--mcp) belongs to another application.
param(
  [string]$New = (Join-Path $PSScriptRoot '..\target\release\dockyard.exe'),
  [string]$Folder,               # where it should live; without this, where it runs from now
  [string]$Name = 'Dockyard.exe',
  [switch]$Check,                # only say what would happen
  [switch]$NoStart
)
$ErrorActionPreference = 'Stop'
if (-not (Test-Path -LiteralPath $New)) { "No such file: $New. First: cargo build --release"; exit 1 }
$running = @(Get-CimInstance Win32_Process -Filter "Name='$Name'" | Where-Object { $_.CommandLine -notmatch '--(mcp|guard)' })
if (-not $Folder) {
  if (-not $running) { 'Dockyard is not running, so give -Folder.'; exit 1 }
  $Folder = Split-Path $running[0].ExecutablePath
}
$target = Join-Path $Folder $Name
"running: $(if ($running) { ($running | ForEach-Object { "$($_.ProcessId) $($_.ExecutablePath)" }) -join ', ' } else { 'nothing' })"
"new file: $((Resolve-Path -LiteralPath $New).Path) -> $target"
if ($Check) { exit 0 }

New-Item -ItemType Directory -Force $Folder | Out-Null
$beside = "$target.new"
Copy-Item -LiteralPath $New $beside -Force   # copy first, so that a full disk does not leave us without the program
$running | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
Start-Sleep -Milliseconds 400
# A running file cannot be deleted, but it can be renamed. Earlier ones disappear at the next swap.
# The '-stary-' name is shared with src/update/swap.rs and with versions already installed, so it stays.
$stem = [IO.Path]::GetFileNameWithoutExtension($Name)
Get-ChildItem -LiteralPath $Folder -Filter "$stem-stary-*.exe" | Remove-Item -Force -ErrorAction SilentlyContinue
if (Test-Path -LiteralPath $target) { Move-Item -LiteralPath $target (Join-Path $Folder "$stem-stary-$(Get-Date -Format yyyyMMddHHmmss).exe") }
Move-Item -LiteralPath $beside $target
if (-not $NoStart) { explorer.exe $target }   # through Explorer, so that the program does not belong to the terminal
"done: $((Get-Item -LiteralPath $target).LastWriteTime)"
