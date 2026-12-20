# Installs Tipe for Windows: copies the DLLs to Program Files, registers them (needs
# administrator rights, Windows will ask), then adds Tipe to your keyboard list.
# A log is written to %TEMP%\tipe-install.log.
param([switch]$Elevated, [string]$Log)
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$target = Join-Path $env:ProgramFiles 'Tipe'
if (-not $Log) { $Log = Join-Path $env:TEMP 'tipe-install.log' }

function Write-Log($text) {
    $line = "$(Get-Date -Format 'HH:mm:ss') $text"
    Add-Content -Path $Log -Value $line
    Write-Host $text
}

# regsvr32 is a windowed program, so it must be started and waited for explicitly.
function Register-Dll($regsvr, $dll) {
    $p = Start-Process $regsvr -ArgumentList '/s', "`"$dll`"" -Wait -PassThru
    if ($p.ExitCode -ne 0) {
        throw "Registering $dll failed (regsvr32 code $($p.ExitCode)). Windows Security or Smart App Control may have blocked it."
    }
    Write-Log "Registered $dll"
}

function Copy-Dll($name) {
    $src = Join-Path $here $name
    if (-not (Test-Path $src)) { throw "$name is missing next to install.ps1. Extract the whole zip first." }
    $dest = Join-Path $target $name
    if (Test-Path $dest) {
        # A running app may still have the old copy loaded: move it aside, it is removed later.
        Rename-Item $dest ("$name.old-" + [guid]::NewGuid().ToString('N')) -ErrorAction SilentlyContinue
    }
    Copy-Item $src $dest -Force
    Unblock-File $dest -ErrorAction SilentlyContinue
    Write-Log "Copied $name"
}

if ($Elevated) {
    try {
        New-Item -ItemType Directory -Force -Path $target | Out-Null
        Get-ChildItem $target -Filter '*.old-*' -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
        Copy-Dll 'tipe.dll'
        Copy-Dll 'tipe32.dll'
        Get-Process tipe-tray -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
        Start-Sleep -Milliseconds 300
        Copy-Dll 'tipe-tray.exe'
        Copy-Item (Join-Path $here 'uninstall.ps1') $target -Force
        Copy-Item (Join-Path $here 'Uninstall.cmd') $target -Force -ErrorAction SilentlyContinue
        Register-Dll "$env:SystemRoot\System32\regsvr32.exe" (Join-Path $target 'tipe.dll')
        $wow = "$env:SystemRoot\SysWOW64\regsvr32.exe"
        if (Test-Path $wow) { Register-Dll $wow (Join-Path $target 'tipe32.dll') }
        exit 0
    } catch {
        Write-Log "ERROR: $($_.Exception.Message)"
        exit 1
    }
}

Remove-Item $Log -ErrorAction SilentlyContinue
Get-ChildItem $here -File | Unblock-File -ErrorAction SilentlyContinue

# Apps that have the old Tipe loaded keep it until they are closed: note which ones,
# so the tray can say which to reopen.
$skip = 'tipe-tray', 'powershell', 'pwsh', 'rundll32', 'WindowsTerminal', 'OpenConsole', 'conhost', 'cmd'
# Parts of Windows itself: these can't simply be reopened, so they need a sign-out.
$system = 'explorer', 'SearchHost', 'SearchApp', 'StartMenuExperienceHost', 'ShellExperienceHost', 'TextInputHost', 'sihost', 'ctfmon'
$friendly = @{ explorer = 'File Explorer'; SearchHost = 'Windows Search'; SearchApp = 'Windows Search'; msedge = 'Edge';
    steamwebhelper = 'Steam'; steam = 'Steam'; chrome = 'Chrome'; firefox = 'Firefox'; notepad = 'Notepad' }
$procs = foreach ($dll in 'tipe.dll', 'tipe32.dll') {
    tasklist /m $dll /fo csv /nh 2>$null | ConvertFrom-Csv -Header Image, Id, Modules |
        Where-Object { $_.Image -like '*.exe' } |
        ForEach-Object { [pscustomobject]@{ Name = ($_.Image -replace '\.exe$', ''); Id = [int]$_.Id } }
}
$procs = @($procs | Where-Object { $_.Name -notin $skip })
$needsSignOut = @($procs | Where-Object { $_.Name -in $system }).Count -gt 0
$open = @($procs | Where-Object { $_.Name -notin $system -or $friendly.ContainsKey($_.Name) } | ForEach-Object {
    if ($friendly.ContainsKey($_.Name)) { $friendly[$_.Name] }
    else {
        $d = (Get-Process -Id $_.Id -ErrorAction SilentlyContinue).Description
        if ($d) { $d } else { $_.Name }
    }
} | Sort-Object -Unique)
$restartFile = Join-Path $env:LOCALAPPDATA 'Tipe\restart-apps.txt'
if ($open.Count -gt 0) {
    New-Item -ItemType Directory -Force -Path (Split-Path $restartFile) | Out-Null
    $lines = @($open)
    if ($needsSignOut) { $lines = @('SIGNOUT') + $lines }
    Set-Content -Path $restartFile -Value $lines -Encoding UTF8
    Write-Log "Apps using the old Tipe: $($open -join ', ')"
} else {
    Remove-Item $restartFile -ErrorAction SilentlyContinue
}
Write-Log 'Installing Tipe (Windows will ask for administrator permission)...'
$p = Start-Process powershell -Verb RunAs -Wait -PassThru -WindowStyle Hidden -ArgumentList @(
    '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$($MyInvocation.MyCommand.Path)`"", '-Elevated', '-Log', "`"$Log`"")
if ($p.ExitCode -ne 0) {
    Write-Host ''
    Write-Host "Install failed. Details are in $Log :"
    Get-Content $Log -ErrorAction SilentlyContinue | Select-Object -Last 5 | ForEach-Object { Write-Host "  $_" }
    exit 1
}

# Add Tipe to this user's keyboards (runs as you, not as administrator).
Start-Process "$env:SystemRoot\System32\rundll32.exe" -Wait -ArgumentList ('"' + (Join-Path $target 'tipe.dll') + '",EnableForUser')
Write-Log 'Added Tipe to your keyboard list'

# Start the tray icon now and whenever you sign in.
$tray = Join-Path $target 'tipe-tray.exe'
if (Test-Path $tray) {
    Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'Tipe' -Value "`"$tray`""
    Start-Process $tray
    Write-Log 'Started the Tipe tray icon'
}
Write-Host ''
Write-Host 'Tipe is installed.'
if ($open.Count -gt 0) {
    Write-Host "These apps still use the old Tipe until you close and reopen them: $($open -join ', ')."
    if ($needsSignOut) { Write-Host 'File Explorer and Windows Search only reload when you sign out and back in (or restart), which does all of them at once.' }
    else { Write-Host 'Signing out and back in does all of them at once.' }
} else {
    Write-Host 'Close and reopen any apps that were open (or sign out and back in), so they pick Tipe up.'
}
Write-Host 'The Tipe icon (a blue square with a Japanese letter) is in the system tray; it may be under the ^ arrow. Click it for settings.'
Write-Host 'Then press Win + Space, pick "Tipe Japanese helper", and type English.'
Write-Host 'If it is not in the list, add it in Settings > Time & language > Language & region > your English language > Language options > Add a keyboard.'
