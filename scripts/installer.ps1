# Creates target\installer\Fosfo-<version>-x64.exe. Downloads NSIS and libmpv, with a fixed hash, if missing.
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$nsis = Join-Path $root 'target\nsis\nsis-3.13\makensis.exe'
if (-not (Test-Path $nsis)) {
    $zip = Join-Path ([IO.Path]::GetTempPath()) 'nsis-3.13.zip'
    Invoke-WebRequest -UseBasicParsing 'https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.13/nsis-3.13.zip' -OutFile $zip
    if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne 'ba63dffc4410ee89193e1cb5a41989991bd77c61068da17e3156d136b7b0b3d8') { Remove-Item $zip; throw 'The NSIS hash does not match' }
    Expand-Archive $zip (Join-Path $root 'target\nsis') -Force
    Remove-Item $zip
}
if (-not (Test-Path (Join-Path $root 'third_party\libmpv\libmpv-2.dll'))) { & (Join-Path $PSScriptRoot 'fetch-libmpv.ps1') }
# With LUMBRA_BRAND=lumbra that brand is built, with its own folder and data, alongside Fosfo.
$id = if ($env:LUMBRA_BRAND) { $env:LUMBRA_BRAND } else { 'fosfo' }
$name = 'Lumbra'; $icon = 'apps\desktop\assets\icon.ico'
# Where the app looks for new versions. Each brand, from its own repository.
if ($id -eq 'lumbra') { if (-not $env:LUMBRA_REPO) { $env:LUMBRA_REPO = 'xrndev/LumbraDesktop' } }
else { $name = (Get-Content (Join-Path $root "brands\$id\name.txt") -Raw).Trim(); $icon = "brands\$id\assets\icon.ico"; if (-not $env:LUMBRA_REPO) { $env:LUMBRA_REPO = (Get-Content (Join-Path $root "brands\$id\repository.txt") -Raw).Trim() }; if (-not $env:LUMBRA_DONATE) { $env:LUMBRA_DONATE = (Get-Content (Join-Path $root "brands\$id\donate.txt") -Raw).Trim() } }
# Without this, the program has the personal folder of whoever builds it written inside.
$env:RUSTFLAGS = $null
$env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=~"
$env:CFLAGS_x86_64_pc_windows_msvc = "/d1trimfile:$env:USERPROFILE\"
& cargo build --release -p lumbra-desktop --manifest-path (Join-Path $root 'Cargo.toml')
if ($LASTEXITCODE -ne 0) { throw 'No compila' }
$version = [regex]::Match((Get-Content (Join-Path $root 'Cargo.toml') -Raw), '(?m)^version = "([^"]+)"').Groups[1].Value
$dir = Join-Path $root 'target\installer'; New-Item -ItemType Directory -Force $dir | Out-Null
$out = Join-Path $dir "$name-$version-x64.exe"
& $nsis /V2 /INPUTCHARSET UTF8 "/DROOT=$root" "/DVERSION=$version" "/DNAME=$name" "/DID=$id" "/DICON=$icon" "/DOUT=$out" (Join-Path $root 'installer\lumbra.nsi')
if ($LASTEXITCODE -ne 0) { throw 'The installer failed' }
Get-Item $out, (Join-Path $root 'target\release\lumbra.exe') | ForEach-Object { '{0}: {1:n1} MB' -f $_.Name, ($_.Length / 1MB) }
