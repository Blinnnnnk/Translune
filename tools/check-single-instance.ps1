# Verifies single-instance behaviour: the first instance starts hidden, a second launch must
# exit immediately and make the first instance show its main window.
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File tools/check-single-instance.ps1 [path-to-exe]
param([string]$Exe = (Join-Path $PSScriptRoot '..\src-tauri\target\release\translune.exe'))
$ErrorActionPreference = 'Stop'

Add-Type @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public class WinEnum2 {
  public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr hWnd, StringBuilder lpString, int nMaxCount);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);
}
"@

function Get-Windows([int]$TargetPid) {
  $rows = New-Object System.Collections.ArrayList
  $callback = [WinEnum2+EnumWindowsProc]{
    param($hWnd, $lParam)
    $owner = [uint32]0
    [WinEnum2]::GetWindowThreadProcessId($hWnd, [ref]$owner) | Out-Null
    if ($owner -eq $TargetPid) {
      $sb = New-Object System.Text.StringBuilder 256
      [WinEnum2]::GetWindowTextW($hWnd, $sb, 256) | Out-Null
      $title = $sb.ToString()
      if ($title) { [void]$rows.Add([pscustomobject]@{ Title = $title; Visible = [WinEnum2]::IsWindowVisible($hWnd) }) }
    }
    return $true
  }
  [WinEnum2]::EnumWindows($callback, [IntPtr]::Zero) | Out-Null
  return $rows
}

$first = Start-Process -FilePath $Exe -ArgumentList '--hidden' -PassThru
Start-Sleep -Seconds 4
Write-Output "first instance pid=$($first.Id)"
Write-Output 'windows of first instance (started hidden):'
Get-Windows $first.Id | Format-Table -AutoSize

$second = Start-Process -FilePath $Exe -PassThru
Start-Sleep -Seconds 4
$secondAlive = -not $second.HasExited
Write-Output "second launch: pid=$($second.Id) still running=$secondAlive exit code=$(if ($second.HasExited) { $second.ExitCode } else { 'n/a' })"
$procName = [System.IO.Path]::GetFileNameWithoutExtension($Exe)
$all = @(Get-Process -Name $procName -ErrorAction SilentlyContinue)
Write-Output "processes named like the exe: $($all.Count)"
Write-Output 'windows of first instance (after second launch):'
Get-Windows $first.Id | Format-Table -AutoSize

Get-Process -Name $procName -ErrorAction SilentlyContinue | Stop-Process -Force
