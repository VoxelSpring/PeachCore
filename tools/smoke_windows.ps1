# A live process alone does not prove that the swap chain presented a frame.
$ErrorActionPreference = 'Stop'
$log = Join-Path $env:RUNNER_TEMP 'sprout-stderr.log'
$package = (Resolve-Path -LiteralPath './artifacts/windows-x64').Path
$client = Start-Process -FilePath (Join-Path $package 'sprout.exe') -WorkingDirectory $package -PassThru -WindowStyle Hidden -RedirectStandardError $log
try {
    $deadline = [DateTime]::UtcNow.AddSeconds(60)
    while (!$client.HasExited -and [DateTime]::UtcNow -lt $deadline) {
        $client.Refresh()
        if ($client.MainWindowHandle -ne 0 -and (Select-String -Path $log -Pattern '^PeachCore first frame presented:' -Quiet)) {
            if (!$client.CloseMainWindow() -or !$client.WaitForExit(15000) -or $client.ExitCode -ne 0) {
                throw 'The client failed to shut down cleanly'
            }
            Write-Output 'Windows window opened, presented and closed successfully'
            return
        }
        Start-Sleep -Milliseconds 200
    }
    throw 'The client failed to present a frame in a native window'
} finally {
    if (!$client.HasExited) { $client.Kill() }
    $client.Dispose()
    Get-Content -LiteralPath $log
}
