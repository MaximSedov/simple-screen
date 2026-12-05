$ErrorActionPreference = 'Stop'
$target = 'x86_64-pc-windows-msvc'
Push-Location (Join-Path $PSScriptRoot '../..')
try {
    $metadata = cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Could not read Cargo metadata.' }
    $version = ($metadata.packages | Where-Object name -eq 'simple-screen').version
    cargo build --release --locked --target $target
    if ($LASTEXITCODE) { throw 'Windows x64 build failed.' }

    $binary = Join-Path $metadata.target_directory "$target/release/simple-screen.exe"
    $output = Join-Path $metadata.target_directory "installer/simple-screen-$version-x64.msi"
    $icon = (Resolve-Path 'assets/windows/simple-screen.ico').Path
    wix build (Join-Path $PSScriptRoot 'simple-screen.wxs') -arch x64 -ext WixToolset.UI.wixext `
        -d "AppVersion=$version" -d "AppExe=$binary" -d "AppIcon=$icon" -out $output
    if ($LASTEXITCODE) { throw 'Windows Installer build failed.' }
    Write-Output $output
} finally {
    Pop-Location
}
