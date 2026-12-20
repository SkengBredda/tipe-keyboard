# Installs Tipe for Windows: copies the DLLs to Program Files, registers them (needs
# administrator rights, Windows will ask), then adds Tipe to your keyboard list.
param([switch]$Elevated)
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$target = Join-Path $env:ProgramFiles 'Tipe'

function Copy-Dll($name) {
    $dest = Join-Path $target $name
    if (Test-Path $dest) {
        # A running app may still have the old copy loaded: move it aside, it is removed later.
        Rename-Item $dest ("$name.old-" + [guid]::NewGuid().ToString('N')) -ErrorAction SilentlyContinue
    }
    Copy-Item (Join-Path $here $name) $dest -Force
}

if ($Elevated) {
    New-Item -ItemType Directory -Force -Path $target | Out-Null
    Get-ChildItem $target -Filter '*.old-*' -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
    Copy-Dll 'tipe.dll'
    Copy-Dll 'tipe32.dll'
    Copy-Item (Join-Path $here 'uninstall.ps1') $target -Force
    & "$env:SystemRoot\System32\regsvr32.exe" /s (Join-Path $target 'tipe.dll')
    if ($LASTEXITCODE -ne 0) { throw "Registering tipe.dll failed ($LASTEXITCODE)" }
    $wow = "$env:SystemRoot\SysWOW64\regsvr32.exe"
    if (Test-Path $wow) {
        & $wow /s (Join-Path $target 'tipe32.dll')
        if ($LASTEXITCODE -ne 0) { throw "Registering tipe32.dll failed ($LASTEXITCODE)" }
    }
    exit 0
}

Write-Host 'Installing Tipe (Windows will ask for administrator permission)...'
$p = Start-Process powershell -Verb RunAs -Wait -PassThru -ArgumentList @(
    '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$($MyInvocation.MyCommand.Path)`"", '-Elevated')
if ($p.ExitCode -ne 0) { Write-Host "Install failed (code $($p.ExitCode))."; exit 1 }

# Add Tipe to this user's keyboards (runs as you, not as administrator).
Start-Process "$env:SystemRoot\System32\rundll32.exe" -Wait -ArgumentList ('"' + (Join-Path $target 'tipe.dll') + '",EnableForUser')
Write-Host ''
Write-Host 'Tipe is installed. Press Win + Space and pick "Tipe Japanese helper", then type English in any app.'
Write-Host 'If it is not in the list, add it in Settings > Time & language > Language & region > your English language > Language options > Add a keyboard.'
