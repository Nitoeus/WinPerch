# Builds the program and the release files: releases\WinPerch-<version>-Setup.exe, -Portable.zip, SHA256SUMS.txt
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$version = (Select-String -Path "$root\Cargo.toml" -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root "target" }
$exe = Join-Path $target "release\winperch.exe"
$stage = Join-Path $target "package"
$out = Join-Path $root "releases"

# Panic messages hold source paths: keeps the name of this computer's user out of the program.
if ($env:USERPROFILE -notmatch ' ') { $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=~" }
cargo build --release --locked --manifest-path "$root\Cargo.toml"
if ($LASTEXITCODE -ne 0) { throw "Build failed" }
$built = (Get-Item $exe).VersionInfo.ProductVersion
if ($built -ne $version) { throw "The program says $built, Cargo.toml says $version" }
$iscc = @(
    (Get-Command iscc -ErrorAction SilentlyContinue).Source
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $iscc) { throw "Inno Setup 6 not found: https://jrsoftware.org/isinfo.php" }

if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force $stage, $out | Out-Null
Copy-Item $exe $stage
Copy-Item "$root\LICENSE" "$stage\LICENSE.txt"

$zip = Join-Path $out "WinPerch-$version-Portable.zip"
$setup = Join-Path $out "WinPerch-$version-Setup.exe"
Compress-Archive -Path "$stage\*" -DestinationPath $zip -Force
& $iscc /Qp "/DAppVersion=$version" "/DSourceDir=$((Resolve-Path $stage).Path)" "$root\installer.iss"
if ($LASTEXITCODE -ne 0) { throw "Could not build the installer ($LASTEXITCODE)" }

Get-FileHash -Path $setup, $zip -Algorithm SHA256 |
    ForEach-Object { "$($_.Hash.ToLower())  $(Split-Path -Leaf $_.Path)" } |
    Set-Content "$out\SHA256SUMS.txt" -Encoding ascii
Write-Host "Done: $out"
Get-Content "$out\SHA256SUMS.txt"
