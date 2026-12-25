# Wydaje nowa wersje: podnosi numer, sprawdza, buduje i publikuje Dockyard.exe w wydaniach na GitHubie.
# Dzialajacy Dockyard znajdzie ja sam i pokaze w Centrum, w dziale Ustawienia.
param(
  [Parameter(Mandatory)][string]$Wersja,   # np. 0.2.0
  [switch]$Sprawdz                         # tylko powiedz, co by sie stalo
)
$ErrorActionPreference = 'Stop'
$repo = 'exrest-com/dockyard'              # to samo miejsce zna src/update.rs
$folder = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$utf8 = New-Object Text.UTF8Encoding $false
$kodowanie = [Console]::OutputEncoding
Push-Location $folder
try {
  [Console]::OutputEncoding = $utf8        # tytuly zmian maja polskie litery

  if ($Wersja -notmatch '^\d+\.\d+\.\d+$') { "Wersja ma wygladac tak: 0.2.0"; exit 1 }
  if ([IO.File]::ReadAllText("$folder\Cargo.toml") -notmatch '(?s)\A\[package\][^\[]*?\nversion = "(\d+\.\d+\.\d+)"') { 'Nie widze wersji w Cargo.toml.'; exit 1 }
  $obecna = $Matches[1]
  $etykieta = "v$Wersja"

  # Trzy pliki z numerem wersji. Najpierw tylko w pamieci.
  $numer = [regex]::Escape($obecna)
  $wzory = [ordered]@{
    'Cargo.toml'      = '(?s)(\A\[package\][^\[]*?\nversion = ")' + $numer + '(")'
    'Cargo.lock'      = '(\nname = "dockyard"\r?\nversion = ")' + $numer + '(")'
    'tauri.conf.json' = '(\n  "version": ")' + $numer + '(")'
  }
  $przed = @{}; $po = @{}; $klopoty = @()
  foreach ($plik in $wzory.Keys) {
    $przed[$plik] = [IO.File]::ReadAllText("$folder\$plik", $utf8)
    if ([regex]::Matches($przed[$plik], $wzory[$plik]).Count -ne 1) { $klopoty += "w $plik nie ma dokladnie jednej wersji $obecna" }
    $po[$plik] = [regex]::Replace($przed[$plik], $wzory[$plik], "`${1}$Wersja`${2}")
  }

  if ([version]$Wersja -le [version]$obecna) { $klopoty += "wersja $Wersja nie jest wyzsza od obecnej $obecna" }
  $galaz = git rev-parse --abbrev-ref HEAD
  if ($galaz -ne 'main') { $klopoty += "to jest galaz $galaz, a wydaje sie z main" }
  if (git status --porcelain) { $klopoty += 'sa zmiany bez zapisu (git status)' }
  if ((git remote get-url origin) -notmatch [regex]::Escape($repo)) { $klopoty += "origin nie prowadzi do $repo" }
  $zdalne = @(git ls-remote origin)        # sam odczyt, niczego nie pobiera
  if ($LASTEXITCODE -ne 0) { $klopoty += 'nie da sie odczytac origin' }
  $main = $zdalne | Where-Object { $_ -match "`trefs/heads/main$" } | ForEach-Object { ($_ -split "`t")[0] }
  if ($main -ne (git rev-parse HEAD)) { $klopoty += 'main nie zgadza sie z origin/main' }
  if ((git tag --list $etykieta) -or ($zdalne -match "`trefs/tags/$([regex]::Escape($etykieta))$")) { $klopoty += "etykieta $etykieta juz istnieje" }
  foreach ($program in 'cargo', 'gh') { if (-not (Get-Command $program -ErrorAction SilentlyContinue)) { $klopoty += "nie ma programu $program" } }

  $poprzednia = git tag --list 'v*' --merged HEAD --sort=-v:refname | Select-Object -First 1
  $zakres = if ($poprzednia) { "$poprzednia..HEAD" } else { 'HEAD' }
  $notatki = @(git log --no-merges '--format=- %s' $zakres)
  if (-not $notatki) { $klopoty += "od $poprzednia nie ma zadnych zmian" }

  $wyniki = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$folder\target" }
  $exe = "$wyniki\wydanie\Dockyard.exe"    # GitHub bierze nazwe z pliku, a cargo daje mala litere
  $opis = "$wyniki\wydanie\notatki.md"
  $budowa = @(
    ,@('cargo', 'test', '--workspace', '--locked')
    ,@('cargo', 'build', '--release', '--locked')
  )
  $wydanie = @(
    ,@('git', 'commit', '-m', "Wersja $Wersja", '--', 'Cargo.toml', 'Cargo.lock', 'tauri.conf.json')
    ,@('git', 'tag', '-a', $etykieta, '-m', "Dockyard $Wersja")
    ,@('git', 'push', '--atomic', 'origin', 'main', $etykieta)
    ,@('gh', 'release', 'create', $etykieta, $exe, '--repo', $repo, '--title', "Dockyard $Wersja", '--notes-file', $opis, '--verify-tag', '--latest')
  )
  function Format-Krok($krok) { ($krok | ForEach-Object { if ($_ -match '\s') { "`"$_`"" } else { $_ } }) -join ' ' }
  function Invoke-Krok($krok) {
    $program, $reszta = $krok
    "> $(Format-Krok $krok)"
    & $program @reszta
    if ($LASTEXITCODE -ne 0) { throw "Nie udalo sie: $(Format-Krok $krok)" }
  }

  "wersja: $obecna -> $Wersja w plikach: $($wzory.Keys -join ', ')"
  "zmiany od: $(if ($poprzednia) { $poprzednia } else { 'poczatku, bo nie ma jeszcze zadnej etykiety' })"
  $notatki | ForEach-Object { "  $_" }
  if ($Sprawdz) { 'kroki:'; $budowa + $wydanie | ForEach-Object { "  $(Format-Krok $_)" } }
  if ($klopoty) { 'tak sie nie da wydac:'; $klopoty | ForEach-Object { "  - $_" }; exit 1 }
  if ($Sprawdz) { 'wszystko gotowe do wydania'; exit 0 }

  $gotowe = -1                             # ile krokow wydania juz sie udalo; -1: jeszcze budowanie
  try {
    foreach ($plik in $po.Keys) { [IO.File]::WriteAllText("$folder\$plik", $po[$plik], $utf8) }
    foreach ($krok in $budowa) { Invoke-Krok $krok }
    New-Item -ItemType Directory -Force (Split-Path $exe) | Out-Null
    Copy-Item -LiteralPath "$wyniki\release\dockyard.exe" $exe -Force
    [IO.File]::WriteAllText($opis, ($notatki -join "`n"), $utf8)
    # To samo pytanie zada nowemu plikowi dzialajacy Dockyard, zanim sie podmieni.
    $proba = Start-Process -FilePath $exe -ArgumentList '--wersja', $Wersja -Wait -PassThru
    if ($proba.ExitCode -ne 0) { throw "Zbudowany plik nie przedstawia sie jako $Wersja" }
    $gotowe = 0
    foreach ($krok in $wydanie) { Invoke-Krok $krok; $gotowe += 1 }
  } catch {
    "$_"
    if ($gotowe -le 0) {
      foreach ($plik in $przed.Keys) { [IO.File]::WriteAllText("$folder\$plik", $przed[$plik], $utf8) }
      'Nic nie zostalo wydane, a w plikach jest znowu poprzednia wersja.'
    } else {
      'Wydanie jest w polowie. Zostalo do zrobienia:'
      $wydanie[$gotowe..($wydanie.Count - 1)] | ForEach-Object { "  $(Format-Krok $_)" }
    }
    exit 1
  }
  "gotowe: https://github.com/$repo/releases/tag/$etykieta"
} finally {
  [Console]::OutputEncoding = $kodowanie
  Pop-Location
}
