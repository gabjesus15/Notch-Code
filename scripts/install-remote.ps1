<#
.SYNOPSIS
  Prepares THIS PC so the notch of another one can send it files, share the clipboard and see its screen.
.DESCRIPTION
  Run it on the second PC, signed in as the user you connect with over SSH. See docs/remote.md.
  Nothing stays running: the two scheduled tasks have no schedule and only start when the notch asks.
.PARAMETER Inbox
  Shared folder of the main PC where "Send to > Notch" leaves files. Without it that menu isn't added.
.PARAMETER Exe
  Where notch-remote.exe is. By default, next to this script.
.PARAMETER Uninstall
  Removes everything this script added.
#>
param([string]$Inbox, [string]$Exe = (Join-Path $PSScriptRoot 'notch-remote.exe'), [switch]$Uninstall)
$ErrorActionPreference = 'Stop'

$folder = Join-Path $env:LOCALAPPDATA 'Notch'
$target = Join-Path $folder 'notch-remote.exe'
$shortcut = Join-Path ([Environment]::GetFolderPath('SendTo')) 'Notch.lnk'
$parts = 'pantalla', 'portapapeles' # screen, clipboard: the names notch-remote.exe asks for

Get-Process notch-remote -ErrorAction SilentlyContinue | Where-Object Path -EQ $target | Stop-Process -Force
if ($Uninstall) {
    foreach ($p in $parts) { Unregister-ScheduledTask -TaskName "Notch $p" -Confirm:$false -ErrorAction SilentlyContinue }
    Remove-Item $shortcut, $target -ErrorAction SilentlyContinue
    Write-Host 'Removed.'
    return
}
if (-not (Test-Path $Exe)) { throw "Can't find $Exe. Put notch-remote.exe next to this script, or use -Exe." }

New-Item -ItemType Directory -Force $folder | Out-Null
Copy-Item $Exe $target -Force
Unblock-File $target

$user = "$env:USERDOMAIN\$env:USERNAME"
$who = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive
$how = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -MultipleInstances IgnoreNew -ExecutionTimeLimit ([TimeSpan]::Zero)
foreach ($p in $parts) {
    $what = New-ScheduledTaskAction -Execute $target -Argument $p
    Register-ScheduledTask -TaskName "Notch $p" -Action $what -Principal $who -Settings $how -Force | Out-Null
}
if ($Inbox) {
    $l = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
    $l.TargetPath = $target
    $l.Arguments = 'mandar "{0}"' -f $Inbox.TrimEnd('\')
    $l.Save()
    if (-not (Test-Path $Inbox)) { Write-Warning "Can't reach $Inbox right now. Check that it is shared and that you can open it from this PC." }
}
Write-Host "Ready. Now add this PC to config.json on the other one (docs/remote.md, step 3)."
