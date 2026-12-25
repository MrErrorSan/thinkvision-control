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
        # Not releases/latest: that leaves out previews.
        $newest = Invoke-RestMethod "https://api.github.com/repos/$repo/releases?per_page=1"
        $version = @($newest)[0].tag_name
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

        # winget installs for this user only, and the setup on its own for all users: without this, updating a winget
        # copy here would leave two.
        $entry = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{C040F988-B1EE-407E-AAC8-81D5912B5E47}_is1'
        $options = @{}
        if ((Test-Path "HKCU:\$entry") -and -not (Test-Path "HKLM:\$entry")) {
            $options.ArgumentList = '/CURRENTUSER'
            Write-Host 'Starting the setup. It updates the copy installed for your account.'
        } else {
            Write-Host 'Starting the setup. Windows asks for permission first.'
        }
        # Not -Wait: that would also wait for the app the setup starts.
        $setup = Start-Process "$folder\$name" -PassThru @options
        $setup.WaitForExit()
        if ($setup.ExitCode) { throw "The setup didn't finish (code $($setup.ExitCode))." }
        Write-Host 'ThinkVision Control is installed.'
    } finally {
        Remove-Item -Recurse -Force $folder -ErrorAction Ignore
    }
}
