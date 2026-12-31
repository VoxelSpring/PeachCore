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

Test-PeachPreviewWindow -Name 'peach' -Arguments @('preview', 'demo.json')
Test-PeachPreviewWindow -Name 'peach' -Arguments @('preview', 'demo.json', '--pack', 'candy')
Push-Location -LiteralPath $package
try {
    ./peach.exe check demo.json
    ./peach.exe pack list
    $info = ./peach.exe describe | ConvertFrom-Json
    if ($info.commit -ne $env:GITHUB_SHA -or $info.schema -ne 'peach.editor/1') { throw 'Unexpected editor build' }
    if ($info.default_render_fps -ne 120 -or ($info.render_fps -join ',') -ne '60,120') { throw 'Missing high refresh support' }
    $executables = @(Get-ChildItem -LiteralPath . -Recurse -Filter '*.exe')
    if ($executables.Count -ne 1 -or $executables[0].Name -ne 'peach.exe') { throw 'Package contains a standalone application' }
    if (!(Test-Path -LiteralPath 'index.html') -or !(Test-Path -LiteralPath 'packs.js')) { throw 'Editor entry or pack script missing' }
    foreach ($entry in Get-Content -LiteralPath 'SHA256SUMS.txt') {
        $expected, $file = $entry -split '  ', 2
        if ((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ne $expected) { throw "Package checksum mismatch for $file" }
    }
} finally { Pop-Location }
