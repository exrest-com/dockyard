# Wydaje nowa wersje: podnosi numer, sprawdza, buduje i publikuje Dockyard.exe w wydaniach na GitHubie.
# Dzialajacy Dockyard znajdzie ja sam i pokaze w Centrum, w dziale Program.
# Wszystko dzieje sie w osobnej kopii zrobionej z main, wiec zmiany zapisane w projekcie w trakcie budowania
# ani nie wejda do wydania, ani nie zgina.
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
  $po = @{}; $klopoty = @()
  foreach ($plik in $wzory.Keys) {
    $przed = [IO.File]::ReadAllText("$folder\$plik", $utf8)
    if ([regex]::Matches($przed, $wzory[$plik]).Count -ne 1) { $klopoty += "w $plik nie ma dokladnie jednej wersji $obecna" }
    $po[$plik] = [regex]::Replace($przed, $wzory[$plik], "`${1}$Wersja`${2}")
  }

  if ([version]$Wersja -le [version]$obecna) { $klopoty += "wersja $Wersja nie jest wyzsza od obecnej $obecna" }
  $galaz = git rev-parse --abbrev-ref HEAD
  if ($galaz -ne 'main') { $klopoty += "to jest galaz $galaz, a wydaje sie z main" }
  if (git status --porcelain) { $klopoty += 'sa zmiany bez zapisu (git status)' }
  $origin = git remote get-url origin
  if ($origin -notmatch [regex]::Escape($repo)) { $klopoty += "origin nie prowadzi do $repo" }
  $zdalne = @(git ls-remote origin)        # sam odczyt, niczego nie pobiera
  if ($LASTEXITCODE -ne 0) { $klopoty += 'nie da sie odczytac origin' }
  $podstawa = git rev-parse HEAD
  $main = $zdalne | Where-Object { $_ -match "`trefs/heads/main$" } | ForEach-Object { ($_ -split "`t")[0] }
  if ($main -ne $podstawa) { $klopoty += 'main nie zgadza sie z origin/main' }
  if ((git tag --list $etykieta) -or ($zdalne -match "`trefs/tags/$([regex]::Escape($etykieta))$")) { $klopoty += "etykieta $etykieta juz istnieje" }
  foreach ($program in 'cargo', 'gh') { if (-not (Get-Command $program -ErrorAction SilentlyContinue)) { $klopoty += "nie ma programu $program" } }
  if (Get-Command gh -ErrorAction SilentlyContinue) {
    $ErrorActionPreference = 'Continue'    # gh pisze o klopotach na wyjsciu bledow, a to nie ma przerwac skryptu
    gh auth status --hostname github.com *> $null
    if ($LASTEXITCODE -ne 0) { $klopoty += 'gh nie jest zalogowany (gh auth login)' }
    $ErrorActionPreference = 'Stop'
  }

  $poprzednia = git tag --list 'v*' --merged HEAD --sort=-v:refname | Select-Object -First 1
  $zakres = if ($poprzednia) { "$poprzednia..HEAD" } else { 'HEAD' }
  $zmiany = @(git log --no-merges '--format=- %s' $zakres)
  if (-not $zmiany) { $klopoty += "od $poprzednia nie ma zadnych zmian" }

  # Opis wydania: angielski na gorze, polski pod naglowkiem. Centrum pokazuje tylko polski (polish w src/update.rs).
  $notatki = ''
  $plikOpisu = "docs/releases/$Wersja.md"
  if (Test-Path -LiteralPath "$folder\$plikOpisu") {
    $notatki = [IO.File]::ReadAllText("$folder\$plikOpisu", $utf8).Trim()
    if ($notatki -notmatch '(?s)\S.*\n## Po polsku\r?\n.*\S') { $klopoty += "$plikOpisu ma miec opis po angielsku, a pod nim naglowek '## Po polsku' i opis po polsku" }
  } else { $klopoty += "nie ma opisu wydania $plikOpisu" }

  $wyniki = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$folder\target" }
  $kopia = Join-Path ([IO.Path]::GetTempPath()) "dockyard-wydanie-$Wersja-$PID"
  $exe = "$wyniki\wydanie\Dockyard.exe"    # GitHub bierze nazwe z pliku, a cargo daje mala litere
  $opis = "$wyniki\wydanie\notatki.md"
  # gh loguje tez samego gita, bez zmiany jego ustawien
  $git = @('git', '-c', 'credential.helper=', '-c', 'credential.helper=!gh auth git-credential')
  $budowa = @(
    ,@('cargo', 'test', '--workspace', '--locked')
    ,@('cargo', 'build', '--release', '--locked')
  )
  $wydanie = @(
    ,@('git', 'commit', '-q', '-m', "Version $Wersja", '--', 'Cargo.toml', 'Cargo.lock', 'tauri.conf.json')
    ,@('git', 'tag', '-a', $etykieta, '-m', "Dockyard $Wersja")
    ,($git + @('push', '--atomic', 'origin', 'HEAD:refs/heads/main', "refs/tags/$etykieta"))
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
  $zmiany | ForEach-Object { "  $_" }
  if ($notatki) { "opis z ${plikOpisu}:"; $notatki -split '\r?\n' | ForEach-Object { "  $_" } }
  if ($Sprawdz) { "kroki, w kopii ${kopia}:"; $budowa + $wydanie | ForEach-Object { "  $(Format-Krok $_)" } }
  if ($klopoty) { 'tak sie nie da wydac:'; $klopoty | ForEach-Object { "  - $_" }; exit 1 }
  if ($Sprawdz) { 'wszystko gotowe do wydania'; exit 0 }

  $gotowe = 0                              # ile krokow wydania juz sie udalo
  $cel = $env:CARGO_TARGET_DIR
  try {
    git clone -q --no-hardlinks --branch main $folder $kopia
    if ($LASTEXITCODE -ne 0) { throw 'Nie udalo sie zrobic kopii projektu' }
    Push-Location $kopia
    try {
      if ((git rev-parse HEAD) -ne $podstawa) { throw 'Projekt zmienil sie w trakcie robienia kopii' }
      git remote set-url origin $origin
      foreach ($dane in 'user.name', 'user.email') { $wartosc = git -C $folder config $dane; if ($wartosc) { git config $dane $wartosc } }
      foreach ($plik in $po.Keys) { [IO.File]::WriteAllText("$kopia\$plik", $po[$plik], $utf8) }
      $env:CARGO_TARGET_DIR = $wyniki      # zbudowane wczesniej biblioteki przydadza sie i tutaj
      foreach ($krok in $budowa) { Invoke-Krok $krok }
      New-Item -ItemType Directory -Force (Split-Path $exe) | Out-Null
      Copy-Item -LiteralPath "$wyniki\release\dockyard.exe" $exe -Force
      [IO.File]::WriteAllText($opis, $notatki, $utf8)
      # To samo pytanie zada nowemu plikowi dzialajacy Dockyard, zanim sie podmieni.
      $proba = Start-Process -FilePath $exe -ArgumentList '--wersja', $Wersja -Wait -PassThru
      if ($proba.ExitCode -ne 0) { throw "Zbudowany plik nie przedstawia sie jako $Wersja" }
      foreach ($krok in $wydanie) { Invoke-Krok $krok; $gotowe += 1 }
    } finally { Pop-Location }
  } catch {
    "$_"
    if ($gotowe -lt 3) {
      'Nic nie zostalo wydane, a projekt jest taki jak przedtem. Jesli main na GitHubie poszedl w miedzyczasie dalej, pobierz go i sprobuj jeszcze raz.'
    } else {
      'Numer i etykieta sa juz na GitHubie, brakuje samego wydania. Dokonczy je:'
      "  $(Format-Krok $wydanie[3])"
    }
    exit 1
  } finally {
    $env:CARGO_TARGET_DIR = $cel
    if (Test-Path -LiteralPath $kopia) { Remove-Item -LiteralPath $kopia -Recurse -Force -ErrorAction SilentlyContinue }
  }
  'Zeby miec nowy numer takze w projekcie, pobierz main: git pull --rebase'
  "gotowe: https://github.com/$repo/releases/tag/$etykieta"
} finally {
  [Console]::OutputEncoding = $kodowanie
  Pop-Location
}
