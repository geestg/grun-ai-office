# Menyalakan WSL setiap kali pengguna ini masuk ke Windows, supaya :3101, kedua preview, dan jadwal briefing hidup
# tanpa membuka terminal. Tugasnya hanya menjalankan /bin/true di WSL; unit systemd di dalamnya yang menyalakan layanan.
# Membatalkan: Unregister-ScheduledTask -TaskName 'GRUN WSL otomatis' -Confirm:$false
param(
    [Parameter(Mandatory)]
    [ValidatePattern('^[a-zA-Z0-9._-]+$')]
    [string] $Distribution,
    [switch] $Periksa
)

$ErrorActionPreference = 'Stop'
$name = 'GRUN WSL otomatis'
$existing = Get-ScheduledTask -TaskName $name -ErrorAction SilentlyContinue
if ($Periksa) {
    if (-not $existing) { 'belum terpasang'; exit 1 }
    $info = $existing | Get-ScheduledTaskInfo
    '{0}, terakhir {1:yyyy-MM-dd HH:mm}, hasil {2}' -f $existing.State, $info.LastRunTime, $info.LastTaskResult
    exit 0
}

$known = (& wsl.exe --list --quiet) -replace "`0", '' | ForEach-Object { $_.Trim() }
if ($known -notcontains $Distribution) { throw "Distribusi WSL '$Distribution' tidak ditemukan." }

$user = [Security.Principal.WindowsIdentity]::GetCurrent().Name
# conhost --headless: tanpa jendela yang muncul sebentar saat login.
$action = New-ScheduledTaskAction -Execute "$env:SystemRoot\System32\conhost.exe" -Argument "--headless wsl.exe --distribution $Distribution --exec /bin/true"
$trigger = New-ScheduledTaskTrigger -AtLogOn -User $user
$trigger.Delay = 'PT20S'
$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable -MultipleInstances IgnoreNew `
    -ExecutionTimeLimit (New-TimeSpan -Minutes 5) -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1)
$principal = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Limited
Register-ScheduledTask -TaskName $name -Action $action -Trigger $trigger -Settings $settings -Principal $principal -Force | Out-Null
"Tugas '$name' terpasang. Berlaku pada login Windows berikutnya."
