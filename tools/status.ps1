# Whether Dockyard works, how much it uses and whether the Windows taskbar is hidden.
$p = Get-CimInstance Win32_Process | ? { $_.Name -eq 'dockyard.exe' }
$p | % { "$($_.ProcessId) <- $((Get-Process -Id $_.ParentProcessId -ErrorAction SilentlyContinue).ProcessName) | $($_.CommandLine -replace '^.*Dockyard\.exe','')" }
$m = $p | ? { $_.CommandLine -notmatch '--(mcp|guard|type)' } | select -First 1
$a = Get-Process -Id $m.ProcessId; $c = $a.CPU; Start-Sleep 5; $a.Refresh()
"CPU in 5 s: $([math]::Round($a.CPU-$c,2)) s, memory MB: $([int]($a.WorkingSet64/1MB)), responding: $($a.Responding)"
Add-Type 'using System; using System.Runtime.InteropServices; public static class T { [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string n); [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h); }'
"Windows taskbar visible: $([T]::IsWindowVisible([T]::FindWindow('Shell_TrayWnd',$null)))"
