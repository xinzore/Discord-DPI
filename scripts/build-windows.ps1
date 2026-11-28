#Requires -Version 5.1
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)

& rustup target add x86_64-pc-windows-msvc
if ($LASTEXITCODE -ne 0) { throw 'Rust hedefi hazirlanamadi.' }
& cargo build --locked --release --target x86_64-pc-windows-msvc
if ($LASTEXITCODE -ne 0) { throw 'Windows derlemesi basarisiz.' }

$package = Join-Path (Get-Location) 'dist\discord-dpi-windows-x64'
New-Item -ItemType Directory -Path $package -Force | Out-Null
Copy-Item 'target\x86_64-pc-windows-msvc\release\discord-dpi.exe' $package -Force
Copy-Item 'README.md', 'LICENSE', 'THIRD_PARTY.md' $package -Force
$archive = Join-Path (Get-Location) 'dist\discord-dpi-windows-x64.zip'
Compress-Archive -Path (Join-Path $package '*') -DestinationPath $archive -Force
Get-FileHash -Algorithm SHA256 $archive
Write-Output "Paket: $archive"
