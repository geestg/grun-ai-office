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
    [switch] $Probe
)

$ErrorActionPreference = 'Stop'
$offset = [TimeSpan]::FromHours(8)
$started = [DateTimeOffset]::Now.ToOffset($offset)
$logs = Join-Path $PSScriptRoot 'logs'
New-Item -ItemType Directory -Path $logs -Force | Out-Null
$log = Join-Path $logs ($started.ToString('yyyyMMdd-HHmmss-fff') + '-' + $PID + '.log')
function Note([string] $Message) { Add-Content -LiteralPath $log -Value $Message -Encoding UTF8 }
function WslArgument([string] $Value) {
    if ($Value.Contains(' ')) { return ('"' + $Value + '"') }
    return $Value
}
function ReadWslOutput([IO.MemoryStream] $Stream) {
    $bytes = $Stream.ToArray()
    if ($bytes.Length -ge 2 -and ($bytes[1] -eq 0 -or ($bytes[0] -eq 255 -and $bytes[1] -eq 254))) {
        return [Text.Encoding]::Unicode.GetString($bytes).TrimStart([char]0xFEFF)
    }
    return [Text.Encoding]::UTF8.GetString($bytes)
}

$exitCode = 1
try {
    $wsl = Join-Path $env:SystemRoot 'System32\wsl.exe'
    $repo = $Repository.TrimEnd('/')
    $command = if ($Probe) {
        "/usr/bin/test -r $(WslArgument "$repo/scripts/pilot-linkedin-daily.sh")"
    } else {
        "/usr/bin/bash $(WslArgument "$repo/scripts/pilot-linkedin-daily.sh")"
    }
    $launch = New-Object Diagnostics.ProcessStartInfo
    $launch.FileName = $wsl
    $launch.WorkingDirectory = $PSScriptRoot
    $launch.Arguments = "--distribution $(WslArgument $Distribution) --user $LinuxUser --cd $(WslArgument $repo) --exec $command"
    $launch.UseShellExecute = $false
    $launch.CreateNoWindow = $true
    $launch.RedirectStandardOutput = $true
    $launch.RedirectStandardError = $true

    Note ("Mulai WITA " + $started.ToString('o'))
    Note ("Executable " + $launch.FileName)
    Note ("Argumen " + $launch.Arguments)
    Note ("Direktori kerja " + $launch.WorkingDirectory)
    $stdout = New-Object IO.MemoryStream
    $stderr = New-Object IO.MemoryStream
    try {
        $child = [Diagnostics.Process]::Start($launch)
        $outCopy = $child.StandardOutput.BaseStream.CopyToAsync($stdout)
        $errCopy = $child.StandardError.BaseStream.CopyToAsync($stderr)
        $child.WaitForExit()
        $outCopy.GetAwaiter().GetResult() | Out-Null
        $errCopy.GetAwaiter().GetResult() | Out-Null
        $output = ReadWslOutput $stdout
        $errors = ReadWslOutput $stderr
        if ($output) { Note $output }
        if ($errors) { Note $errors }
        $exitCode = $child.ExitCode
    } finally {
        if ($child) { $child.Dispose() }
        $stdout.Dispose()
        $stderr.Dispose()
    }
} catch {
    Note ("Wrapper gagal " + $_.Exception.Message)
} finally {
    Note ("Selesai WITA " + [DateTimeOffset]::Now.ToOffset($offset).ToString('o'))
    Note ("Exit code " + $exitCode)
    Write-Output $log
}
exit $exitCode
