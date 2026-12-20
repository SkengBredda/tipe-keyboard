# Removes Tipe: takes it off your keyboard list, unregisters it and deletes its files.
param([switch]$Elevated)
$ErrorActionPreference = 'Continue'
$target = Join-Path $env:ProgramFiles 'Tipe'

if ($Elevated) {
    Get-Process tipe-tray -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Process "$env:SystemRoot\System32\regsvr32.exe" -Wait -ArgumentList '/u', '/s', ('"' + (Join-Path $target 'tipe.dll') + '"')
    $wow = "$env:SystemRoot\SysWOW64\regsvr32.exe"
    if (Test-Path $wow) {
        Start-Process $wow -Wait -ArgumentList '/u', '/s', ('"' + (Join-Path $target 'tipe32.dll') + '"')
    }
    # Files still loaded by open apps are left and can be deleted after a restart.
    Remove-Item $target -Recurse -Force -ErrorAction SilentlyContinue
    exit 0
}

Get-Process tipe-tray -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'Tipe' -ErrorAction SilentlyContinue
$dll = Join-Path $target 'tipe.dll'
if (Test-Path $dll) {
    Start-Process "$env:SystemRoot\System32\rundll32.exe" -Wait -ArgumentList ('"' + $dll + '",DisableForUser')
}
$self = $MyInvocation.MyCommand.Path
$copy = Join-Path $env:TEMP 'tipe-uninstall.ps1'
Copy-Item $self $copy -Force
Start-Process powershell -Verb RunAs -Wait -ArgumentList @(
    '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$copy`"", '-Elevated')
Write-Host 'Tipe has been removed. Restart open apps (or sign out) to unload it fully.'
