# Run after the cloud build has produced peach.exe.
param([Parameter(Mandatory)][string] $Engine)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$exe = (Resolve-Path -LiteralPath $Engine).Path

npm ci --prefix "$PSScriptRoot/typescript" --ignore-scripts --no-fund --no-audit
npm --prefix "$PSScriptRoot/typescript" run check
node "$PSScriptRoot/typescript/smoke.ts" $exe

dotnet run --project "$PSScriptRoot/csharp/smoke/Smoke.csproj" -- $exe

$deps = Join-Path ($env:RUNNER_TEMP ?? [IO.Path]::GetTempPath()) ('peach-lua-' + [Guid]::NewGuid())
$old = $env:PYTHONPATH
try {
    python -m pip install --no-compile --only-binary=:all: --no-deps --require-hashes --target $deps -r "$PSScriptRoot/lua/requirements.txt"
    $env:PYTHONPATH = $deps
    python -B "$PSScriptRoot/lua/test.py" $exe
} finally {
    $env:PYTHONPATH = $old
}
