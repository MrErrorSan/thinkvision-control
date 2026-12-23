# Builds build\ThinkVisionControl-Setup-<version>.exe: builds the app with cargo (target\release\thinkvision-control.exe),
# then compiles the Inno Setup script. Needs Rust (rustup.rs) and Inno Setup 6.5+ (winget install JRSoftware.InnoSetup).
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$cargoToml = Get-Content -Raw "$root\Cargo.toml"
if ($cargoToml -notmatch '(?ms)^\[workspace\.package\][^\[]*?^version\s*=\s*"([^"]+)"') { throw 'No version under [workspace.package] in Cargo.toml' }
$version = $Matches[1]

$iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe") |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 not found. Install it with: winget install JRSoftware.InnoSetup' }

$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
# From the repo root, so cargo picks up .cargo\config.toml (static C runtime) and rust-toolchain.toml.
Push-Location $root
try { cargo build --release --locked -p tvc-app } finally { Pop-Location }
if ($LASTEXITCODE) { throw 'cargo build failed' }
$app = "$root\target\release\thinkvision-control.exe"
# Size target, not a limit (Cargo.toml [profile.release]): warn above 10 MB; the table at the end reports it.
$mb = (Get-Item $app).Length / 1MB
if ($mb -ge 10) { Write-Warning ('thinkvision-control.exe is {0:N2} MB, above the 10 MB target' -f $mb) }
$exe = [IO.File]::ReadAllBytes($app)
if ([Text.Encoding]::ASCII.GetString($exe) -match 'VCRUNTIME140') { throw 'The exe needs VCRUNTIME140.dll; the static C runtime setting did not apply' }

& $iscc /Q "/DAppVersion=$version" "$root\packaging\windows\ThinkVisionControl.iss"
if ($LASTEXITCODE) { throw 'Inno Setup failed' }
Get-Item "$root\target\release\thinkvision-control.exe", "$root\build\ThinkVisionControl-Setup-$version.exe" |
    Select-Object Name, @{ n = 'MB'; e = { [math]::Round($_.Length / 1MB, 2) } }
