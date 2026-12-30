# Run after the cloud build has produced peach.exe.
param([Parameter(Mandatory)][string] $Engine)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$exe = (Resolve-Path -LiteralPath $Engine).Path

$failures = [Collections.Generic.List[string]]::new()
Push-Location -LiteralPath (Join-Path $PSScriptRoot 'typescript')
try {
    npm ci --ignore-scripts --no-fund --no-audit
    npm run check
    node ./smoke.ts $exe
} catch {
    $failures.Add("TypeScript $($_.Exception.Message)")
} finally {
    Pop-Location
}

try {
    dotnet run --project "$PSScriptRoot/csharp/smoke/Smoke.csproj" -- $exe
} catch {
    $failures.Add("C# $($_.Exception.Message)")
}

$deps = Join-Path ($env:RUNNER_TEMP ?? [IO.Path]::GetTempPath()) ('peach-lua-' + [Guid]::NewGuid())
$old = $env:PYTHONPATH
try {
    python -m pip install --no-compile --only-binary=:all: --no-deps --require-hashes --target $deps -r "$PSScriptRoot/lua/requirements.txt"
    $env:PYTHONPATH = $deps
    python -B "$PSScriptRoot/lua/test.py" $exe
} catch {
    $failures.Add("Lua $($_.Exception.Message)")
} finally {
    $env:PYTHONPATH = $old
}
if ($failures.Count) { throw ($failures -join [Environment]::NewLine) }
