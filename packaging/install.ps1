# MarkDesk 1-line installer for Windows (PowerShell 5.1+ / PowerShell 7+).
# Usage:
#   irm https://raw.githubusercontent.com/YoshidaNakamura/markdesk/main/packaging/install.ps1 | iex
#
# Optional environment variables:
#   $env:MARKDESK_VERSION      Release version/tag to install (e.g. "v0.2.0" or "0.2.0"). Defaults to latest.
#   $env:MARKDESK_INSTALL_DIR  Destination directory (default: $env:LOCALAPPDATA\Programs\MarkDesk).
#   $env:MARKDESK_REPO         GitHub repository in owner/name format (default: YoshidaNakamura/markdesk).

& {
    $ErrorActionPreference = "Stop"
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

    $Repo = if ($env:MARKDESK_REPO) { $env:MARKDESK_REPO.Trim() } else { "YoshidaNakamura/markdesk" }
    $Target = "x86_64-pc-windows-msvc"

    if (-not [Environment]::Is64BitOperatingSystem) {
        throw "MarkDesk pre-built Windows binaries require 64-bit Windows."
    }

    if ($env:MARKDESK_VERSION -and $env:MARKDESK_VERSION.Trim().Length -gt 0) {
        $rawVer = $env:MARKDESK_VERSION.Trim()
        $Tag = if ($rawVer.StartsWith("v")) { $rawVer } else { "v$rawVer" }
    } else {
        Write-Host "Resolving latest MarkDesk release..."
        $headers = @{ "User-Agent" = "markdesk-installer" }
        $release = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/latest" -Headers $headers
        $Tag = $release.tag_name
        if (-not $Tag) {
            throw "Could not determine the latest MarkDesk release tag from https://github.com/$Repo/releases."
        }
    }

    $ArchiveName = "markdesk-$Tag-$Target.zip"
    $BaseUrl = "https://github.com/$Repo/releases/download/$Tag"
    $ArchiveUrl = "$BaseUrl/$ArchiveName"
    $SumsUrl = "$BaseUrl/SHA256SUMS.txt"

    $InstallDir = if ($env:MARKDESK_INSTALL_DIR -and $env:MARKDESK_INSTALL_DIR.Trim().Length -gt 0) {
        $env:MARKDESK_INSTALL_DIR.Trim()
    } else {
        Join-Path $env:LOCALAPPDATA "Programs\MarkDesk"
    }

    $TempDir = Join-Path ([System.IO.Path]::GetTempPath()) ("markdesk-install-" + [Guid]::NewGuid().ToString("N"))
    New-Item -ItemType Directory -Force -Path $TempDir | Out-Null

    try {
        $ArchivePath = Join-Path $TempDir $ArchiveName
        $SumsPath = Join-Path $TempDir "SHA256SUMS.txt"

        Write-Host "Downloading $ArchiveName ($Tag)..."
        Invoke-WebRequest -UseBasicParsing -Uri $ArchiveUrl -OutFile $ArchivePath

        Write-Host "Downloading SHA256SUMS.txt..."
        Invoke-WebRequest -UseBasicParsing -Uri $SumsUrl -OutFile $SumsPath

        $ExpectedHash = $null
        foreach ($line in Get-Content -Path $SumsPath) {
            $trimmed = $line.Trim()
            if (-not $trimmed) { continue }
            if ($trimmed -match '^([0-9a-fA-F]{64})\s+\*?(.+)$') {
                $hash = $Matches[1].ToLowerInvariant()
                $file = $Matches[2].Trim()
                if ($file -eq $ArchiveName) {
                    $ExpectedHash = $hash
                    break
                }
            }
        }

        if (-not $ExpectedHash) {
            throw "Checksum entry for '$ArchiveName' was not found in SHA256SUMS.txt."
        }

        $ActualHash = (Get-FileHash -Path $ArchivePath -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($ActualHash -ne $ExpectedHash) {
            throw "SHA-256 checksum verification failed for $ArchiveName!`n  Expected: $ExpectedHash`n  Actual:   $ActualHash"
        }
        Write-Host "Verified SHA-256 checksum ($ActualHash)."

        $ExtractDir = Join-Path $TempDir "extract"
        Expand-Archive -Path $ArchivePath -DestinationPath $ExtractDir -Force

        $SourceDir = Join-Path $ExtractDir "markdesk-$Tag-$Target"
        if (-not (Test-Path (Join-Path $SourceDir "markdesk.exe"))) {
            if (Test-Path (Join-Path $ExtractDir "markdesk.exe")) {
                $SourceDir = $ExtractDir
            } else {
                $found = Get-ChildItem -Path $ExtractDir -Filter "markdesk.exe" -Recurse | Select-Object -First 1
                if (-not $found) {
                    throw "Could not locate 'markdesk.exe' inside $ArchiveName."
                }
                $SourceDir = $found.DirectoryName
            }
        }

        New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
        Get-ChildItem -Path $SourceDir -Force | ForEach-Object {
            Copy-Item -Path $_.FullName -Destination (Join-Path $InstallDir $_.Name) -Recurse -Force
        }

        # Add install directory to user PATH if not already present.
        $NormalizedInstall = $InstallDir.TrimEnd('\')
        $UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
        $PathEntries = @()
        if ($UserPath) {
            $PathEntries = $UserPath -split ';' | Where-Object { $_.Trim().Length -gt 0 }
        }
        $AlreadyInPath = $false
        foreach ($entry in $PathEntries) {
            if ($entry.Trim().TrimEnd('\') -ieq $NormalizedInstall) {
                $AlreadyInPath = $true
                break
            }
        }
        if (-not $AlreadyInPath) {
            $UpdatedPath = if ($PathEntries.Count -gt 0) {
                ($PathEntries + $InstallDir) -join ';'
            } else {
                $InstallDir
            }
            [Environment]::SetEnvironmentVariable("Path", $UpdatedPath, "User")
            Write-Host "Added '$InstallDir' to your user PATH."
        }

        # Also update the current PowerShell session PATH so `markdesk` works immediately.
        $CurrentEntries = @()
        if ($env:Path) {
            $CurrentEntries = $env:Path -split ';' | Where-Object { $_.Trim().Length -gt 0 }
        }
        $InSessionPath = $false
        foreach ($entry in $CurrentEntries) {
            if ($entry.Trim().TrimEnd('\') -ieq $NormalizedInstall) {
                $InSessionPath = $true
                break
            }
        }
        if (-not $InSessionPath) {
            $env:Path = if ($env:Path) { "$InstallDir;$env:Path" } else { $InstallDir }
        }

        # Create a Start Menu shortcut pointing to markdesk-gui.exe if present, else markdesk.exe.
        $GuiExe = Join-Path $InstallDir "markdesk-gui.exe"
        $CliExe = Join-Path $InstallDir "markdesk.exe"
        $ShortcutTarget = if (Test-Path $GuiExe) { $GuiExe } else { $CliExe }

        try {
            $StartMenuDir = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
            if (Test-Path $StartMenuDir) {
                $ShortcutPath = Join-Path $StartMenuDir "MarkDesk.lnk"
                $WshShell = New-Object -ComObject WScript.Shell
                $Shortcut = $WshShell.CreateShortcut($ShortcutPath)
                $Shortcut.TargetPath = $ShortcutTarget
                $Shortcut.WorkingDirectory = $InstallDir
                $Shortcut.Description = "MarkDesk - Pure-Rust Office & PDF to Markdown Workbench"
                $Shortcut.IconLocation = "$ShortcutTarget,0"
                $Shortcut.Save()
                Write-Host "Created Start Menu shortcut: $ShortcutPath -> $(Split-Path -Leaf $ShortcutTarget)"
            }
        } catch {
            Write-Warning "Installed MarkDesk, but could not create Start Menu shortcut: $($_.Exception.Message)"
        }

        Write-Host ""
        Write-Host "Installed MarkDesk to $InstallDir"
        if (Test-Path $CliExe) {
            try {
                $verOut = & $CliExe --version
                Write-Host "Version: $verOut"
            } catch {
                # Non-fatal if version probe fails.
            }
        }
        Write-Host "Restart your terminal (or use this session) and run 'markdesk' or 'markdesk --help'."
    } finally {
        if (Test-Path $TempDir) {
            Remove-Item -Recurse -Force $TempDir -ErrorAction SilentlyContinue
        }
    }
}
