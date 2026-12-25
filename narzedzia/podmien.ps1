# Podmienia dzialajacy Dockyard.exe na nowo zbudowany i uruchamia go. Zatrzymuje tylko sam program: straznik (--guard)
# konczy sie po nim sam, a posrednik (--mcp) nalezy do innej aplikacji.
param(
  [string]$Nowy = (Join-Path $PSScriptRoot '..\target\release\dockyard.exe'),
  [string]$Folder,               # gdzie ma lezec; bez tego tam, skad dziala teraz
  [string]$Nazwa = 'Dockyard.exe',
  [switch]$Sprawdz,              # tylko powiedz, co by sie stalo
  [switch]$BezUruchamiania
)
$ErrorActionPreference = 'Stop'
if (-not (Test-Path -LiteralPath $Nowy)) { "Nie ma pliku: $Nowy. Najpierw: cargo build --release"; exit 1 }
$dziala = @(Get-CimInstance Win32_Process -Filter "Name='$Nazwa'" | Where-Object { $_.CommandLine -notmatch '--(mcp|guard)' })
if (-not $Folder) {
  if (-not $dziala) { 'Dockyard nie dziala, wiec podaj -Folder.'; exit 1 }
  $Folder = Split-Path $dziala[0].ExecutablePath
}
$cel = Join-Path $Folder $Nazwa
"dziala: $(if ($dziala) { ($dziala | ForEach-Object { "$($_.ProcessId) $($_.ExecutablePath)" }) -join ', ' } else { 'nic' })"
"nowy plik: $((Resolve-Path -LiteralPath $Nowy).Path) -> $cel"
if ($Sprawdz) { exit 0 }

New-Item -ItemType Directory -Force $Folder | Out-Null
$obok = "$cel.nowy"
Copy-Item -LiteralPath $Nowy $obok -Force   # najpierw kopia, zeby pelny dysk nie zostawil nas bez programu
$dziala | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
Start-Sleep -Milliseconds 400
# Dzialajacego pliku nie da sie skasowac, ale da sie go przemianowac. Poprzednie znikaja przy nastepnej podmianie.
$rdzen = [IO.Path]::GetFileNameWithoutExtension($Nazwa)
Get-ChildItem -LiteralPath $Folder -Filter "$rdzen-stary-*.exe" | Remove-Item -Force -ErrorAction SilentlyContinue
if (Test-Path -LiteralPath $cel) { Move-Item -LiteralPath $cel (Join-Path $Folder "$rdzen-stary-$(Get-Date -Format yyyyMMddHHmmss).exe") }
Move-Item -LiteralPath $obok $cel
if (-not $BezUruchamiania) { explorer.exe $cel }   # przez Eksploratora, zeby program nie nalezal do terminala
"gotowe: $((Get-Item -LiteralPath $cel).LastWriteTime)"
