# How many seconds ago someone last used the computer.
Add-Type @"
using System; using System.Runtime.InteropServices;
public class I { [StructLayout(LayoutKind.Sequential)] public struct L { public uint s; public uint t; } [DllImport("user32.dll")] public static extern bool GetLastInputInfo(ref L l); }
"@
$l = New-Object I+L; $l.s = 8; [void][I]::GetLastInputInfo([ref]$l); [int](([Environment]::TickCount - $l.t)/1000)
