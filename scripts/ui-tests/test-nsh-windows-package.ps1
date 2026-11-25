param(
    [Parameter(Mandatory)]
    [string]$Archive
)

$ErrorActionPreference = 'Stop'
if (-not $IsWindows) {
    throw 'Run this smoke test in a Windows desktop session.'
}
$name = "Ed1th's PvZ Toolkit"
$archivePath = (Resolve-Path -LiteralPath $Archive).ProviderPath
$probe = [System.IO.Directory]::CreateTempSubdirectory('pvz-nsh-windows-')
$process = $null

try {
    Expand-Archive -LiteralPath $archivePath -DestinationPath $probe.FullName
    $exe = Join-Path (Join-Path $probe.FullName $name) "$name.exe"
    # Start outside the application directory: NSH must find its sibling
    # metadata and assets relative to the packaged executable.
    $start = [System.Diagnostics.ProcessStartInfo]::new($exe)
    $start.WorkingDirectory = $probe.FullName
    $start.UseShellExecute = $false
    $start.Environment['PVZ_TOOLKIT_CONFIG_DIR'] = Join-Path $probe.FullName 'app-settings'
    $null = $start.Environment.Remove('NSH_APP_DIR')
    $null = $start.Environment.Remove('NSH_CHUNK_DIR')
    $process = [System.Diagnostics.Process]::Start($start)
    $elapsed = [System.Diagnostics.Stopwatch]::StartNew()
    $ready = 0
    while ($elapsed.Elapsed.TotalSeconds -lt 45) {
        $process.Refresh()
        if ($process.HasExited) {
            throw "The packaged app exited before opening a window (exit $($process.ExitCode))."
        }
        if ($process.MainWindowHandle -ne [IntPtr]::Zero -and
            $process.MainWindowTitle -ceq $name -and $process.Responding) {
            $ready++
            if ($ready -ge 3) {
                Write-Output "The packaged Windows app opened a responsive '$name' window."
                return
            }
        } else {
            $ready = 0
        }
        Start-Sleep -Milliseconds 250
    }
    throw "No responsive '$name' window after 45 seconds. Last window title: '$($process.MainWindowTitle)'."
} finally {
    if ($null -ne $process) {
        if (-not $process.HasExited -and $process.CloseMainWindow()) {
            $null = $process.WaitForExit(3000)
        }
        if (-not $process.HasExited) {
            $process.Kill()
            if (-not $process.WaitForExit(5000)) {
                throw 'The packaged app process did not stop.'
            }
        }
        $process.Dispose()
    }
    Remove-Item -LiteralPath $probe.FullName -Recurse -Force
}
