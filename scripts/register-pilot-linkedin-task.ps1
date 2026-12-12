param(
    [Parameter(Mandatory)]
    [ValidatePattern('^[a-zA-Z0-9 ._-]+$')]
    [string] $Distribution,

    [Parameter(Mandatory)]
    [ValidatePattern('^[a-z_][a-z0-9_-]*$')]
    [string] $LinuxUser,

    [Parameter(Mandatory)]
    [ValidatePattern('^/[a-zA-Z0-9 /._-]+$')]
    [string] $Repository,
    [switch] $RegisterDisabled,
    [switch] $ReplaceExisting
)

$ErrorActionPreference = 'Stop'
$taskName = 'GRUN LinkedIn Pilot Daily'
$installDir = Join-Path $env:LOCALAPPDATA 'GRUN-LinkedIn-Pilot-Daily'
$launcher = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
$wrapper = Join-Path $installDir 'run-pilot-linkedin-task.ps1'
$pilotTasks = @(Get-ScheduledTask | Where-Object {
    $_.TaskName -eq $taskName -or ($_.Actions.Arguments -join ' ') -match '(pilot-linkedin-daily\.sh|run-pilot-linkedin-task\.ps1)'
})
$pilotTasks | Select-Object TaskName, TaskPath, State, @{n='Enabled';e={$_.Settings.Enabled}} | Out-Host

$scriptPath = "$($Repository.TrimEnd('/'))/scripts/pilot-linkedin-daily.sh"
$wsl = Join-Path $env:SystemRoot 'System32\wsl.exe'

& $wsl --distribution $Distribution --user $LinuxUser --cd $Repository --exec /usr/bin/test -r $scriptPath
if ($LASTEXITCODE -ne 0) {
    throw 'Periksa distribusi WSL, pengguna Linux, dan lokasi skrip pilot.'
}

$offset = [TimeSpan]::FromHours(8)
$inWita = [DateTimeOffset]::UtcNow.ToOffset($offset)
$firstRun = [DateTimeOffset]::new($inWita.Date.AddHours(8), $offset)
if ($firstRun -le $inWita) {
    $firstRun = $firstRun.AddDays(1)
}
$boundary = $firstRun.UtcDateTime.ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", [Globalization.CultureInfo]::InvariantCulture)
$userSid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$command = [Security.SecurityElement]::Escape($launcher)
$directory = [Security.SecurityElement]::Escape($installDir)
$arguments = [Security.SecurityElement]::Escape(
    "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$wrapper`" -Distribution `"$Distribution`" -LinuxUser $LinuxUser -Repository `"$Repository`""
)

$task = @"
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers>
    <CalendarTrigger>
      <StartBoundary>$boundary</StartBoundary>
      <Enabled>true</Enabled>
      <ScheduleByDay><DaysInterval>1</DaysInterval></ScheduleByDay>
    </CalendarTrigger>
  </Triggers>
  <Principals>
    <Principal id="PilotUser">
      <UserId>$userSid</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <Enabled>false</Enabled>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable>
    <ExecutionTimeLimit>PT30M</ExecutionTimeLimit>
  </Settings>
  <Actions Context="PilotUser">
    <Exec><Command>$command</Command><Arguments>$arguments</Arguments><WorkingDirectory>$directory</WorkingDirectory></Exec>
  </Actions>
</Task>
"@

if (-not $RegisterDisabled) {
    [xml]$task | Out-Null
    $task
    return
}

if ($pilotTasks | Where-Object { $_.Settings.Enabled -or $_.State -eq 'Running' }) {
    throw 'Nonaktifkan tugas harian pilot lama dan tunggu prosesnya selesai sebelum memasang pengganti.'
}
$other = @($pilotTasks | Where-Object { $_.TaskName -ne $taskName -or $_.TaskPath -ne '\' })
if ($other.Count -gt 0) { throw 'Ada tugas pilot lain. Tinjau daftar tugas sebelum memasang pengganti.' }
if ($pilotTasks.Count -gt 0 -and -not $ReplaceExisting) {
    throw 'Gunakan -ReplaceExisting untuk mengganti konfigurasi tugas lama yang sudah dinonaktifkan.'
}

New-Item -ItemType Directory -Path $installDir -Force | Out-Null
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'run-pilot-linkedin-task.ps1') -Destination $wrapper
Register-ScheduledTask -TaskName $taskName -TaskPath '\' -Xml $task -Force:$ReplaceExisting | Out-Null
Get-ScheduledTask -TaskName $taskName -TaskPath '\' | Select-Object TaskName, State
