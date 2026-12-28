$ErrorActionPreference='Stop'
$root=(Resolve-Path "$PSScriptRoot/..").Path
Push-Location $root
try {
    $id=[guid]::NewGuid().ToString('N')
    $run=New-Item -ItemType Directory "release/检查 $id"
    New-Item -ItemType Directory -Force docs | Out-Null
    $exe=Join-Path $run.FullName 'StockFlow.exe'
    Copy-Item -LiteralPath 'backend/target/x86_64-pc-windows-msvc/release/stockflow.exe' -Destination $exe
    $dist=(Resolve-Path 'frontend/dist').Path
    if ($dist -ne (Join-Path $root 'frontend\dist') -or (Get-Item $dist).LinkType) {throw 'Unexpected dist path'}
    Rename-Item -LiteralPath $dist -NewName "dist-$id"
    try {
        $proc=Start-Process -FilePath $exe -ArgumentList '--smoke' -PassThru -WindowStyle Hidden
        try {
            for ($i=0; $i -lt 100 -and !$proc.HasExited -and !(Test-Path "$run/ready"); $i++) {Start-Sleep -Milliseconds 100}
            if (!(Test-Path "$run/ready")) {throw "Tray not ready. Check $run/StockFlow.log"}
            $url=Get-Content "$run/ready" -Raw
            Write-Output "Tray rect OK $url"
            node frontend/tests/smoke.mjs $url
            if ($LASTEXITCODE -ne 0) {throw 'Browser test failed'}
        } finally {
            New-Item -ItemType File "$run/stop" | Out-Null
            if (!$proc.WaitForExit(10000)) {throw 'Shutdown timed out'}
            Write-Output "Process exit $($proc.ExitCode)"
        }
        if ($proc.ExitCode -ne 0 -or !(Test-Path "$run/menu-exit")) {throw 'Menu exit failed'}
        $client=[Net.Sockets.TcpClient]::new()
        try {
            try {$client.Connect('127.0.0.1',([uri]$url).Port); throw 'Still listening'}
            catch [Net.Sockets.SocketException] {if ($_.Exception.SocketErrorCode -ne 'ConnectionRefused') {throw}}
        } finally {$client.Dispose()}
        Write-Output 'Menu event and listener shutdown OK'
    } finally {Rename-Item -LiteralPath "$root/frontend/dist-$id" -NewName 'dist'}
} finally {Pop-Location}
