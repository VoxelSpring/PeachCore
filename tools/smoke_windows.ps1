# A running process alone does not prove that the swap chain presented a frame.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$package = (Resolve-Path -LiteralPath './artifacts/windows-x64').Path

function Test-PeachPreviewWindow([string]$Name, [string[]]$Arguments = @()) {
    $log = Join-Path $env:RUNNER_TEMP "$Name-stderr.log"
    $options = @{}
    if ($Arguments.Count) { $options.ArgumentList = $Arguments }
    $client = Start-Process -FilePath (Join-Path $package "$Name.exe") -WorkingDirectory $package -PassThru -WindowStyle Hidden -RedirectStandardError $log @options
    try {
        $deadline = [DateTime]::UtcNow.AddSeconds(60)
        while (!$client.HasExited -and [DateTime]::UtcNow -lt $deadline) {
            $client.Refresh()
            if ($client.MainWindowHandle -ne 0 -and (Select-String -LiteralPath $log -Pattern '^PeachCore first frame presented:' -Quiet)) {
                if (!$client.CloseMainWindow() -or !$client.WaitForExit(15000) -or $client.ExitCode -ne 0) {
                    throw "$Name failed to shut down cleanly"
                }
                Write-Output "$Name opened, presented and closed successfully"
                return
            }
            Start-Sleep -Milliseconds 200
        }
        throw "$Name failed to present a frame in a native window"
    } finally {
        if (!$client.HasExited) { $client.Kill() }
        $client.Dispose()
        Get-Content -LiteralPath $log
    }
}

foreach ($name in 'sprout', 'range') { Test-PeachPreviewWindow $name }
Test-PeachPreviewWindow -Name 'peach' -Arguments @('play', 'editor/demo.json')
Test-PeachPreviewWindow -Name 'peach' -Arguments @('play', 'editor/demo.json', '--pack', 'candy')
$serverLog = Join-Path $env:RUNNER_TEMP 'peach-server.log'
$server = Start-Process -FilePath (Join-Path $package 'peach-server.exe') -WorkingDirectory $package -PassThru -WindowStyle Hidden -RedirectStandardOutput $serverLog -ArgumentList '127.0.0.1:0'
try {
    $deadline = [DateTime]::UtcNow.AddSeconds(15)
    do {
        Start-Sleep -Milliseconds 100
        $address = [regex]::Match([string](Get-Content -LiteralPath $serverLog -Raw), '127[.]0[.]0[.]1:[0-9]+').Value
    } until ($address -or $server.HasExited -or [DateTime]::UtcNow -gt $deadline)
    if (!$address) { throw 'No active room address' }
    Test-PeachPreviewWindow -Name 'peach' -Arguments @('join', 'alice', $address)
} finally {
    if (!$server.HasExited) { $server.Kill() }
    $server.Dispose()
}
Push-Location -LiteralPath $package
try {
    ./peach.exe check content
    ./peach.exe replay bridge-lamp.json | Out-Null
    ./peach.exe replay range | Out-Null
    $info = ./peach.exe describe | ConvertFrom-Json
    if ($info.commit -ne $env:GITHUB_SHA) { throw 'The packaged tool was built from another revision' }
    foreach ($entry in Get-Content -LiteralPath 'SHA256SUMS.txt') {
        $expected, $file = $entry -split '  ', 2
        if ((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ne $expected) {
            throw "Package checksum mismatch for $file"
        }
    }
} finally {
    Pop-Location
}
