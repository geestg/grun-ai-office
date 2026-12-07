param(
    [Parameter(Mandatory)]
    [ValidatePattern('^[a-zA-Z0-9 ._-]+$')]
    [string] $Distribution,

    [Parameter(Mandatory)]
    [ValidatePattern('^[a-z_][a-z0-9_-]*$')]
    [string] $LinuxUser,

    [Parameter(Mandatory)]
    [ValidatePattern('^/[a-zA-Z0-9 /._-]+$')]
    [string] $Repository
)

$ErrorActionPreference = 'Stop'
$taskName = 'GRUN LinkedIn Pilot Daily'
$scriptPath = "$($Repository.TrimEnd('/'))/scripts/pilot-linkedin-daily.sh"
$wsl = Join-Path $env:SystemRoot 'System32\wsl.exe'

& $wsl --distribution $Distribution --user $LinuxUser --exec /usr/bin/test -r $scriptPath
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
$command = [Security.SecurityElement]::Escape($wsl)
$arguments = [Security.SecurityElement]::Escape(
    "--distribution `"$Distribution`" --user `"$LinuxUser`" --exec /usr/bin/bash `"$scriptPath`""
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
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable>
    <ExecutionTimeLimit>PT30M</ExecutionTimeLimit>
  </Settings>
  <Actions Context="PilotUser">
    <Exec><Command>$command</Command><Arguments>$arguments</Arguments></Exec>
  </Actions>
</Task>
"@

Register-ScheduledTask -TaskName $taskName -Xml $task | Out-Null
Get-ScheduledTaskInfo -TaskName $taskName | Select-Object TaskName, NextRunTime
