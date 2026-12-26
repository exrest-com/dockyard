# Publishes a new version: raises the number, tests, builds and puts Dockyard.exe in the GitHub releases.
# A running Dockyard finds it on its own and shows it in Dockyard Center, in the Program section.
# Everything happens in a separate copy made from main, so changes saved in the project during the build
# neither get into the release nor get lost.
param(
  [Parameter(Mandatory)][string]$Version,  # for example 0.2.0, or 0.3.0-beta for a trial one
  [switch]$Check                           # only say what would happen
)
$ErrorActionPreference = 'Stop'
$repo = 'exrest-com/dockyard'              # src/update.rs knows the same place
$folder = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$utf8 = New-Object Text.UTF8Encoding $false
$encoding = [Console]::OutputEncoding
Push-Location $folder
try {
  [Console]::OutputEncoding = $utf8        # the Polish part of the notes has Polish letters

  # 0.3.0-beta, 0.3.0-beta.2 and only then 0.3.0. src/update.rs orders them in the same way.
  $form = '\d+\.\d+\.\d+(?:-beta(?:\.[1-9]\d*)?)?'
  function Get-Rank([string]$text) {
    $plain, $trial = $text -split '-beta', 2
    $last = if ($null -eq $trial) { [int]::MaxValue } elseif ($trial) { [int]$trial.Substring(1) } else { 0 }
    [version]"$plain.$last"
  }
  if ($Version -cnotmatch "^$form$") { 'The version has to look like this: 0.2.0, 0.3.0-beta or 0.3.0-beta.2'; exit 1 }
  $isTrial = $Version -match '-beta'
  if ([IO.File]::ReadAllText("$folder\Cargo.toml") -notmatch ('(?s)\A\[package\][^\[]*?\nversion = "(' + $form + ')"')) { 'No version found in Cargo.toml.'; exit 1 }
  $current = $Matches[1]
  $tag = "v$Version"

  # Three files with the version number. In memory only at first.
  $number = [regex]::Escape($current)
  $patterns = [ordered]@{
    'Cargo.toml'      = '(?s)(\A\[package\][^\[]*?\nversion = ")' + $number + '(")'
    'Cargo.lock'      = '(\nname = "dockyard"\r?\nversion = ")' + $number + '(")'
    'tauri.conf.json' = '(\n  "version": ")' + $number + '(")'
  }
  $after = @{}; $problems = @()
  foreach ($file in $patterns.Keys) {
    $before = [IO.File]::ReadAllText("$folder\$file", $utf8)
    if ([regex]::Matches($before, $patterns[$file]).Count -ne 1) { $problems += "$file does not have exactly one version $current" }
    $after[$file] = [regex]::Replace($before, $patterns[$file], "`${1}$Version`${2}")
  }

  if ((Get-Rank $Version) -le (Get-Rank $current)) { $problems += "version $Version is not higher than the current $current" }
  $branch = git rev-parse --abbrev-ref HEAD
  if ($branch -ne 'main') { $problems += "this is branch $branch, and releases come from main" }
  if (git status --porcelain) { $problems += 'there are uncommitted changes (git status)' }
  $origin = git remote get-url origin
  if ($origin -notmatch [regex]::Escape($repo)) { $problems += "origin does not lead to $repo" }
  $remote = @(git ls-remote origin)        # reads only, downloads nothing
  if ($LASTEXITCODE -ne 0) { $problems += 'origin cannot be read' }
  $base = git rev-parse HEAD
  $main = $remote | Where-Object { $_ -match "`trefs/heads/main$" } | ForEach-Object { ($_ -split "`t")[0] }
  if ($main -ne $base) { $problems += 'main does not match origin/main' }
  if ((git tag --list $tag) -or ($remote -match "`trefs/tags/$([regex]::Escape($tag))$")) { $problems += "tag $tag already exists" }
  foreach ($program in 'cargo', 'gh') { if (-not (Get-Command $program -ErrorAction SilentlyContinue)) { $problems += "program $program is missing" } }
  if (Get-Command gh -ErrorAction SilentlyContinue) {
    $ErrorActionPreference = 'Continue'    # gh writes about trouble to the error output, and that must not stop the script
    gh auth status --hostname github.com *> $null
    if ($LASTEXITCODE -ne 0) { $problems += 'gh is not signed in (gh auth login)' }
    $ErrorActionPreference = 'Stop'
  }

  $previous = git -c versionsort.suffix=-beta tag --list 'v*' --merged HEAD --sort=-v:refname | Select-Object -First 1
  $range = if ($previous) { "$previous..HEAD" } else { 'HEAD' }
  $changes = @(git log --no-merges '--format=- %s' $range)
  if (-not $changes) { $problems += "there are no changes since $previous" }

  # Release notes: English on top, Polish under its heading. Dockyard Center shows the one in its own language (src/update.rs).
  $notes = ''
  $notesFile = "docs/releases/$Version.md"
  if (Test-Path -LiteralPath "$folder\$notesFile") {
    $notes = [IO.File]::ReadAllText("$folder\$notesFile", $utf8).Trim()
    if ($notes -notmatch '(?s)\S.*\n## Po polsku\r?\n.*\S') { $problems += "$notesFile needs notes in English, and under them the heading '## Po polsku' and notes in Polish" }
  } else { $problems += "there are no release notes in $notesFile" }
  $waiting = @(if (Test-Path -LiteralPath "$folder\changelog.d") { Get-ChildItem -LiteralPath "$folder\changelog.d" | Where-Object Name -ne 'README.md' })
  if ($waiting) { $problems += "notes are still waiting in changelog.d: $($waiting.Name -join ', '). Run node tools\notes.mjs collect $Version" }

  $results = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$folder\target" }
  $copy = Join-Path ([IO.Path]::GetTempPath()) "dockyard-release-$Version-$PID"
  $exe = "$results\publish\Dockyard.exe"   # GitHub takes the name from the file, and cargo gives it a small letter
  $body = "$results\publish\notes.md"
  $licences = "$results\publish\Licences.txt"   # they have to go together with the program
  # gh signs in git itself too, without changing its settings
  $git = @('git', '-c', 'credential.helper=', '-c', 'credential.helper=!gh auth git-credential')
  $build = @(
    ,@('cargo', 'test', '--workspace', '--locked')
    ,@('cargo', 'build', '--release', '--locked')
  )
  $publish = @(
    ,@('git', 'commit', '-q', '-m', "Version $Version", '--', 'Cargo.toml', 'Cargo.lock', 'tauri.conf.json')
    ,@('git', 'tag', '-a', $tag, '-m', "Dockyard $Version")
    ,($git + @('push', '--atomic', 'origin', 'HEAD:refs/heads/main', "refs/tags/$tag"))
    ,@('gh', 'release', 'create', $tag, $exe, $licences, '--repo', $repo, '--title', "Dockyard $Version", '--notes-file', $body, '--verify-tag', $(if ($isTrial) { '--prerelease' } else { '--latest' }))
  )
  function Format-Step($step) { ($step | ForEach-Object { if ($_ -match '\s') { "`"$_`"" } else { $_ } }) -join ' ' }
  function Invoke-Step($step) {
    $program, $rest = $step
    "> $(Format-Step $step)"
    & $program @rest
    if ($LASTEXITCODE -ne 0) { throw "Failed: $(Format-Step $step)" }
  }

  if ($isTrial) { 'a trial version: GitHub marks it as a pre-release, and only Dockyards that are trial versions themselves find it' }
  "version: $current -> $Version in: $($patterns.Keys -join ', ')"
  "changes since: $(if ($previous) { $previous } else { 'the beginning, because there is no tag yet' })"
  $changes | ForEach-Object { "  $_" }
  if ($notes) { "notes from ${notesFile}:"; $notes -split '\r?\n' | ForEach-Object { "  $_" } }
  if ($Check) { "steps, in the copy ${copy}:"; $build + $publish | ForEach-Object { "  $(Format-Step $_)" } }
  if ($problems) { 'this cannot be released:'; $problems | ForEach-Object { "  - $_" }; exit 1 }
  if ($Check) { 'everything is ready for a release'; exit 0 }

  $finished = 0                            # how many publishing steps have succeeded
  $target = $env:CARGO_TARGET_DIR
  $before = $flags = $env:CARGO_ENCODED_RUSTFLAGS
  try {
    git clone -q --no-hardlinks --branch main $folder $copy
    if ($LASTEXITCODE -ne 0) { throw 'The project could not be copied' }
    Push-Location $copy
    try {
      if ((git rev-parse HEAD) -ne $base) { throw 'The project changed while it was being copied' }
      git remote set-url origin $origin
      foreach ($key in 'user.name', 'user.email') { $value = git -C $folder config $key; if ($value) { git config $key $value } }
      foreach ($file in $after.Keys) { [IO.File]::WriteAllText("$copy\$file", $after[$file], $utf8) }
      $env:CARGO_TARGET_DIR = $results     # libraries built earlier are useful here too
      # Libraries leave the paths of their sources in the program, and with them the name of the Windows account.
      $libraries = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
      if (-not $flags -and $env:RUSTFLAGS) { $flags = ($env:RUSTFLAGS -split '\s+' | Where-Object { $_ }) -join [char]0x1f }
      $env:CARGO_ENCODED_RUSTFLAGS = (@($flags, "--remap-path-prefix=$libraries=cargo") | Where-Object { $_ }) -join [char]0x1f
      foreach ($step in $build) { Invoke-Step $step }
      New-Item -ItemType Directory -Force (Split-Path $exe) | Out-Null
      Copy-Item -LiteralPath "$results\release\dockyard.exe" $exe -Force
      $bytes = [IO.File]::ReadAllBytes($exe)
      foreach ($letters in $utf8, [Text.Encoding]::Unicode) {
        if ($letters.GetString($bytes).IndexOf($env:USERPROFILE, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "The built file still has $env:USERPROFILE in it" }
      }
      $texts = @('LICENSE', 'THIRD-PARTY.md') + @(Get-ChildItem LICENSES\*.txt | ForEach-Object { "LICENSES\$($_.Name)" }) + @('crates\board\modules\COPYING')
      $about = "Dockyard $Version`nThe source code of this version: https://github.com/$repo/tree/$tag`n"
      [IO.File]::WriteAllText($licences, (@($about) + @($texts | ForEach-Object { "$('=' * 80)`n$_`n$('=' * 80)`n`n" + [IO.File]::ReadAllText("$copy\$_", $utf8) }) -join "`n"), $utf8)
      [IO.File]::WriteAllText($body, $notes, $utf8)
      # A running Dockyard will ask the new file the same question before it swaps itself.
      $trial = Start-Process -FilePath $exe -ArgumentList '--wersja', $Version -Wait -PassThru
      if ($trial.ExitCode -ne 0) { throw "The built file does not introduce itself as $Version" }
      foreach ($step in $publish) { Invoke-Step $step; $finished += 1 }
    } finally { Pop-Location }
  } catch {
    "$_"
    if ($finished -lt 3) {
      'Nothing was released, and the project is as it was. If main on GitHub has moved on in the meantime, pull it and try again.'
    } else {
      'The number and the tag are already on GitHub, only the release itself is missing. This finishes it:'
      "  $(Format-Step $publish[3])"
    }
    exit 1
  } finally {
    $env:CARGO_TARGET_DIR = $target
    $env:CARGO_ENCODED_RUSTFLAGS = $before
    if (Test-Path -LiteralPath $copy) { Remove-Item -LiteralPath $copy -Recurse -Force -ErrorAction SilentlyContinue }
  }
  'To have the new number in the project too, pull main: git pull --rebase'
  "done: https://github.com/$repo/releases/tag/$tag"
} finally {
  [Console]::OutputEncoding = $encoding
  Pop-Location
}
