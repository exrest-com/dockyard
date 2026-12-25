# Processes, memory and processor use of the whole program, measured for 12 seconds.
$root = @(Get-Process Dockyard -EA 0 | ForEach-Object Id)
$all = Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe' OR Name='Dockyard.exe'"
$tree = $root; do { $n = $tree.Count; $tree += @($all | Where-Object { $tree -contains $_.ParentProcessId -and $tree -notcontains $_.ProcessId } | ForEach-Object ProcessId) } while ($tree.Count -ne $n)
$perf = @{}; Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | ForEach-Object { $perf[[int]$_.IDProcess] = $_.WorkingSetPrivate }
$cpu = @{}; foreach ($id in $tree) { $cpu[$id] = (Get-Process -Id $id -EA 0).TotalProcessorTime.TotalMilliseconds }; Start-Sleep 12
$rows = foreach ($id in $tree) { $p = $all | Where-Object ProcessId -eq $id; $g = Get-Process -Id $id -EA 0; if ($g) { [pscustomobject]@{ Kind = if ($p.CommandLine -match '--type=([\w-]+)') { $matches[1] } elseif ($p.Name -match 'webview') { 'browser' } else { 'Dockyard' }; MB = $perf[[int]$id]/1MB; Committed = $g.PrivateMemorySize64/1MB; CPU = ($g.TotalProcessorTime.TotalMilliseconds - $cpu[$id])/120 } } }
$rows | Group-Object Kind | ForEach-Object { "{0,-18} {1,2} proc. {2,5:n0} MB  committed {3,5:n0} MB  CPU {4,5:n2}% of a core" -f $_.Name, $_.Count, ($_.Group | Measure-Object MB -Sum).Sum, ($_.Group | Measure-Object Committed -Sum).Sum, ($_.Group | Measure-Object CPU -Sum).Sum }
"{0,-18} {1,2} proc. {2,5:n0} MB  committed {3,5:n0} MB  CPU {4,5:n2}% of a core" -f 'TOTAL', @($rows).Count, ($rows | Measure-Object MB -Sum).Sum, ($rows | Measure-Object Committed -Sum).Sum, ($rows | Measure-Object CPU -Sum).Sum
