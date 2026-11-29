#Requires -Version 5.1
[CmdletBinding()]
param(
    [string]$NsisCompiler = '',
    [switch]$SkipInstaller
)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)

& rustup target add x86_64-pc-windows-msvc
if ($LASTEXITCODE -ne 0) { throw 'Rust hedefi hazirlanamadi.' }
& cargo build --locked --release --target x86_64-pc-windows-msvc
if ($LASTEXITCODE -ne 0) { throw 'Windows derlemesi basarisiz.' }

$metadata = & cargo metadata --locked --no-deps --format-version 1
if ($LASTEXITCODE -ne 0) { throw 'Paket surumu okunamadi.' }
$version = (($metadata | ConvertFrom-Json).packages | Where-Object { $_.name -eq 'discord-dpi' }).version
$package = Join-Path (Get-Location) "dist\discord-dpi-$version-windows-x64"
New-Item -ItemType Directory -Path $package -Force | Out-Null
Copy-Item 'target\x86_64-pc-windows-msvc\release\discord-dpi.exe' $package -Force
Copy-Item 'README.md', 'LICENSE', 'THIRD_PARTY.md' $package -Force
$exeHash = (Get-FileHash -Algorithm SHA256 (Join-Path $package 'discord-dpi.exe')).Hash.ToLowerInvariant()
Set-Content -LiteralPath (Join-Path $package 'SHA256.txt') -Value "$exeHash  discord-dpi.exe" -Encoding Ascii
$archive = Join-Path (Get-Location) "dist\discord-dpi-$version-windows-x64.zip"
$payload = 'discord-dpi.exe', 'README.md', 'LICENSE', 'THIRD_PARTY.md', 'SHA256.txt' |
    ForEach-Object { Join-Path $package $_ }
Compress-Archive -Path $payload -DestinationPath $archive -Force
Copy-Item $archive (Join-Path (Get-Location) 'dist\discord-dpi-windows-x64.zip') -Force
$artifacts = @($archive)
if (-not $SkipInstaller) {
    if (-not $NsisCompiler) {
        $command = Get-Command makensis.exe -ErrorAction SilentlyContinue
        if ($command) { $NsisCompiler = $command.Source }
        else { $NsisCompiler = Join-Path ${env:ProgramFiles(x86)} 'NSIS\makensis.exe' }
    }
    if (-not (Test-Path -LiteralPath $NsisCompiler)) {
        throw 'NSIS 3.11+ bulunamadi. NSIS kur veya yalniz ZIP icin -SkipInstaller kullan.'
    }
    $setup = Join-Path (Get-Location) "dist\discord-dpi-$version-windows-x64-setup.exe"
    & $NsisCompiler '/V2' '/WX' "/DAPP_VERSION=$version" "/DPACKAGE_DIR=$package" "/DOUTPUT_FILE=$setup" 'scripts\installer.nsi'
    if ($LASTEXITCODE -ne 0) { throw 'Kurulum paketi olusturulamadi.' }
    Copy-Item $setup (Join-Path (Get-Location) 'dist\discord-dpi-windows-x64-setup.exe') -Force
    $artifacts += $setup
}
$lines = $artifacts | ForEach-Object {
    $hash = (Get-FileHash -Algorithm SHA256 $_).Hash.ToLowerInvariant()
    "$hash  $(Split-Path -Leaf $_)"
}
$lines | Set-Content -LiteralPath "dist\discord-dpi-$version-SHA256SUMS.txt" -Encoding Ascii
$artifacts | Write-Output
