# Lists the top-level windows owned by a running Translune process (read-only).
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File tools/check-windows.ps1 [path-to-exe]
param([string]$Exe = (Join-Path $PSScriptRoot '..\src-tauri\target\release\translune.exe'))
$ErrorActionPreference = 'Stop'

Add-Type @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public class WinEnum {
  public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr hWnd, StringBuilder lpString, int nMaxCount);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left; public int Top; public int Right; public int Bottom; }
}
"@

$proc = Start-Process -FilePath $Exe -PassThru
Start-Sleep -Seconds 4
$targetPid = $proc.Id
$rows = New-Object System.Collections.ArrayList

$callback = [WinEnum+EnumWindowsProc]{
  param($hWnd, $lParam)
  $owner = [uint32]0
  [WinEnum]::GetWindowThreadProcessId($hWnd, [ref]$owner) | Out-Null
  if ($owner -eq $targetPid) {
    $sb = New-Object System.Text.StringBuilder 256
    [WinEnum]::GetWindowTextW($hWnd, $sb, 256) | Out-Null
    $rect = New-Object 'WinEnum+RECT'
    [WinEnum]::GetWindowRect($hWnd, [ref]$rect) | Out-Null
    $w = $rect.Right - $rect.Left
    $h = $rect.Bottom - $rect.Top
    [void]$rows.Add([pscustomobject]@{
      Title   = $sb.ToString()
      Visible = [WinEnum]::IsWindowVisible($hWnd)
      Size    = "$w x $h"
      Pos     = "$($rect.Left),$($rect.Top)"
    })
  }
  return $true
}
[WinEnum]::EnumWindows($callback, [IntPtr]::Zero) | Out-Null

Write-Output "process pid=$targetPid"
$rows | Format-Table -AutoSize
Stop-Process -Id $targetPid -Force
