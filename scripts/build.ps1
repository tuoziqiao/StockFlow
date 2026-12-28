param([switch]$StaticCrt)
$ErrorActionPreference='Stop'
$root=(Resolve-Path "$PSScriptRoot/..").Path
function Invoke-StockFlowTool([string]$Program,[string[]]$Arguments) {
    & $Program @Arguments
    $code=$LASTEXITCODE
    Write-Output "$Program $Arguments => $code"
    if ($code -ne 0) { throw "$Program failed ($code)" }
}
$compiler = $env:MAKENSIS
if (-not $compiler) {
    $compiler = @(
        "${env:ProgramFiles(x86)}\NSIS\makensis.exe"
        "$env:ProgramFiles\NSIS\makensis.exe"
        "$env:LOCALAPPDATA\NSIS\makensis.exe"
        "$env:LOCALAPPDATA\Programs\NSIS\makensis.exe"
    ) | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
}
if (-not $compiler) {
    $compiler = Get-Command makensis.exe -CommandType Application -ErrorAction SilentlyContinue |
        Select-Object -First 1 -ExpandProperty Source
}
if (-not $compiler -or -not (Test-Path -LiteralPath $compiler -PathType Leaf)) {
    throw 'Install NSIS 3 or set MAKENSIS to the full path of makensis.exe.'
}
Push-Location "$root/frontend"
try {
    Invoke-StockFlowTool npm.cmd @('ci','--strict-peer-deps')
    foreach ($task in 'lint','typecheck','test:ci','build') {
        Invoke-StockFlowTool npm.cmd @('run',$task)
    }
} finally { Pop-Location }

Push-Location "$root/backend"
$previous=$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS
try {
    Invoke-StockFlowTool cargo @('fmt','--check')
    Invoke-StockFlowTool cargo @('check','--locked')
    Invoke-StockFlowTool cargo @('clippy','--locked','--all-targets','--all-features','--','-D','warnings')
    Invoke-StockFlowTool cargo @('test','--locked','--','--nocapture')
    if ($StaticCrt) { $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="$previous -C target-feature=+crt-static" }
    Invoke-StockFlowTool cargo @('build','--release','--locked','--target','x86_64-pc-windows-msvc')
    $manifest = Get-Content -LiteralPath Cargo.toml -Raw
    if ($manifest -notmatch '(?m)^version\s*=\s*"([0-9]+\.[0-9]+\.[0-9]+)"') {
        throw 'Missing application version in Cargo.toml'
    }
    $version = $Matches[1]
    New-Item -ItemType Directory -Force "$root/release" | Out-Null
    Invoke-StockFlowTool $compiler @('/V2', "/DAPP_VERSION=$version", "$root/installer/setup.nsi")
    Get-FileHash -LiteralPath "$root/release/StockFlow-Setup.exe"
} finally {
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS=$previous
    Pop-Location
}
