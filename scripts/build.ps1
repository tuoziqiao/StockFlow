param([switch]$StaticCrt)
$ErrorActionPreference='Stop'
$root=(Resolve-Path "$PSScriptRoot/..").Path
function Invoke-StockFlowTool([string]$Program,[string[]]$Arguments) {
    & $Program @Arguments
    $code=$LASTEXITCODE
    Write-Output "$Program $Arguments => $code"
    if ($code -ne 0) { throw "$Program failed ($code)" }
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
    New-Item -ItemType Directory -Force "$root/release/p1" | Out-Null
    Copy-Item -LiteralPath 'target/x86_64-pc-windows-msvc/release/stockflow.exe' -Destination "$root/release/p1/StockFlow.exe" -Force
    Get-FileHash "$root/release/p1/StockFlow.exe"
} finally {
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS=$previous
    Pop-Location
}

