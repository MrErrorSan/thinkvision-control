# Tries a draft release of ThinkVision Control on this PC before it is published: installs its setup the way the updater does.
#   scripts\release.ps1 0.0.11
# Optional. GitHub builds, signs and publishes (.github/workflows/release.yml). Needs gh, signed in.
param(
    [Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$repo = 'MrErrorSan/thinkvision-control'
$tag = "v$Version"
$name = "ThinkVisionControl-Setup-$Version.exe"
$work = "$root\build\release-$Version"
$setup = "$work\$name"
$keys = @(Get-Content "$root\crates\tvc-app\update-keys.txt" | ForEach-Object Trim | Where-Object { $_ -and -not $_.StartsWith('#') })
if (-not $keys) { throw 'No keys in crates\tvc-app\update-keys.txt: apps would accept nothing.' }

$release = gh release view $tag --repo $repo --json isDraft | ConvertFrom-Json
if ($LASTEXITCODE) { throw "No release $tag. Push the tag first." }
if (-not $release.isDraft) { throw "$tag is already published. Use a new version number." }
New-Item -ItemType Directory -Force $work | Out-Null
gh release download $tag --repo $repo --pattern $name --dir $work --clobber
if ($LASTEXITCODE) { throw "Couldn't download $name" }

# The kind of copy that is there, or else this user only. Windows asks for an administrator for the first kind.
$entry = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{C040F988-B1EE-407E-AAC8-81D5912B5E47}_is1'
$everyone, $me = "HKLM:\$entry", "HKCU:\$entry"
if ((Test-Path $everyone) -and (Test-Path $me)) {
    throw 'ThinkVision Control is installed twice: for everyone and for you. Uninstall one in Settings > Apps first.'
}
$scope, $record = if (Test-Path $everyone) { '/ALLUSERS', $everyone } else { '/CURRENTUSER', $me }
# Not -Wait: that would also wait for the app, which the setup starts.
$run = Start-Process $setup "$scope /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /UPDATE=1" -PassThru
$null = $run.Handle
$run.WaitForExit()
if ($run.ExitCode) { throw "The setup ended with $($run.ExitCode): it failed, or $Version didn't start and the old version was put back." }
$exe = Join-Path (Get-ItemProperty $record).InstallLocation 'thinkvision-control.exe'
$installed = (Get-Item $exe).VersionInfo.ProductVersion
if ($installed -notin $Version, "$Version.0") { throw "The app is $installed after the setup." }
# A test build has other keys and another address in it, and could never update again.
$text = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($exe))
foreach ($k in $keys) { if (-not $text.Contains($k)) { throw 'This build does not have the keys from update-keys.txt.' } }
if ($text -match 'http://(127\.0\.0\.1|localhost)') { throw 'This is a test build.' }
"ThinkVision Control $Version is installed. Test it. To publish it, approve the waiting run: https://github.com/$repo/actions"
