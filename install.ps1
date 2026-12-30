# Installs or updates ThinkVision Control on Windows: downloads the newest setup, checks it and starts it.
#
#   irm https://raw.githubusercontent.com/MrErrorSan/thinkvision-control/main/install.ps1 | iex
#
# Another version than the newest: set $env:TVC_VERSION = '0.0.8' first.

# In a script block, so nothing leaks into the session that runs this, and a cut-off download runs nothing.
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'   # Windows PowerShell downloads far slower with its progress bar
    $repo = 'MrErrorSan/thinkvision-control'

    $version = $env:TVC_VERSION
    if (-not $version) {
        # Leaves out pre-releases, and so a bad release that was marked as one.
        $version = (Invoke-RestMethod "https://api.github.com/repos/$repo/releases/latest").tag_name
    }
    if (-not $version) { throw "Couldn't find the newest release. See https://github.com/$repo/releases" }
    $version = $version -replace '^v', ''

    $name = "ThinkVisionControl-Setup-$version.exe"
    $folder = Join-Path ([IO.Path]::GetTempPath()) "thinkvision-control-$([guid]::NewGuid())"
    New-Item -ItemType Directory $folder | Out-Null
    try {
        Write-Host "Downloading ThinkVision Control $version"
        foreach ($file in $name, 'SHA256SUMS.txt') {
            try {
                Invoke-WebRequest -UseBasicParsing "https://github.com/$repo/releases/download/v$version/$file" -OutFile "$folder\$file"
            } catch {
                # Not its own text, which can be GitHub's whole error page.
                throw "Couldn't download $file for version $version. Nothing was installed."
            }
        }

        $line = Get-Content "$folder\SHA256SUMS.txt" | Where-Object { $_ -match "^[0-9a-f]{64} [ *]$([regex]::Escape($name))$" }
        if (-not $line) { throw "The release has no checksum for $name. Nothing was installed." }
        if ((Get-FileHash -Algorithm SHA256 "$folder\$name").Hash -ne $line.Substring(0, 64)) {
            throw "The download doesn't match its checksum. Nothing was installed; try again."
        }

        # The kind of copy that is there, or else this user only: another kind would leave two copies.
        $entry = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{C040F988-B1EE-407E-AAC8-81D5912B5E47}_is1'
        $scope = if (Test-Path "HKLM:\$entry") { '/ALLUSERS' } else { '/CURRENTUSER' }
        if ($scope -eq '/ALLUSERS') {
            Write-Host 'Starting the setup. It updates the copy installed for everyone, so Windows asks for permission first.'
        } else {
            Write-Host 'Starting the setup. It installs for your account only.'
        }
        # Not -Wait: that would also wait for the app the setup starts.
        $setup = Start-Process "$folder\$name" $scope -PassThru
        $setup.WaitForExit()
        if ($setup.ExitCode) { throw "The setup didn't finish (code $($setup.ExitCode))." }
        Write-Host 'ThinkVision Control is installed.'
    } finally {
        Remove-Item -Recurse -Force $folder -ErrorAction Ignore
    }
}
