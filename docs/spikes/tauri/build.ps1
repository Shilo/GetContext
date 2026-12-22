#Requires -Version 7.0
param()

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

$cargo = Join-Path $env:USERPROFILE '.cargo/bin'
if (Test-Path -LiteralPath $cargo) {
    $env:Path = "$cargo;$env:Path"
}

$buildRoot = Join-Path ([IO.Path]::GetTempPath()) ("getcontext-tauri-" + [guid]::NewGuid().ToString('N'))
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'sample') -Destination $buildRoot -Recurse
Push-Location -LiteralPath $buildRoot
try {
    Write-Host "Build directory: $buildRoot"
    rustc -Vv
    node.exe --version
    npm.cmd ci
    npm.cmd exec -- tauri build --bundles nsis --ci -- --locked
    Get-ChildItem -LiteralPath 'src-tauri/target/release', 'src-tauri/target/release/bundle/nsis' -Filter '*.exe' |
        ForEach-Object { Write-Host "$($_.Length) bytes  $($_.FullName)" }
} finally {
    Pop-Location
}
