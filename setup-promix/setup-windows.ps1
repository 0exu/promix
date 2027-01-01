& {
# Setup script for Promix (Windows), stable releases only
$ErrorActionPreference = "Stop"

$Repo = "0exu/promix"
$Asset = "promix.exe"
$Dir = Join-Path $env:LOCALAPPDATA "Promix"
$UpdateFileUrl = "https://raw.githubusercontent.com/$Repo/main/setup-promix/promix-update.ps1"
$LogoUrl = "https://raw.githubusercontent.com/$Repo/main/Ui-components/promix.ico"
$Width = 40
$Leaf = [char]::ConvertFromUtf32(0x1F33F)
$LastDownloadError = ""
$ExpectedSha = ""
$TargetVersion = ""
$InstalledVersion = ""

try {
    [Console]::OutputEncoding = [System.Text.Encoding]::UTF8
} catch {}

function Say {
    param([string]$Tag, [string]$Msg)
    Write-Host -NoNewline "[$Tag][$Leaf]: " -ForegroundColor Red
    Write-Host $Msg
}

function Draw-Progress {
    param([int]$Filled, [string]$PctText)
    if ($Filled -lt 0) { $Filled = 0 }
    if ($Filled -gt $Width) { $Filled = $Width }
    $bar = "-" * $Filled
    $pad = " " * ($Width - $Filled)
    Write-Host -NoNewline ("`r[{0}>{1}] {2}%   " -f $bar, $pad, $PctText) -ForegroundColor Red
}

function Get-CurlExe {
    $c = Get-Command "curl.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($null -eq $c) {
        $c = Get-Command "curl" -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    }
    return $c
}

function Get-Aria2Exe {
    $a = Get-Command "aria2c.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($null -eq $a) {
        $a = Get-Command "aria2c" -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    }
    return $a
}

function Get-ReleaseTagFromRedirect {
    param([string]$TargetUrl)
    $curlCmd = Get-CurlExe
    if ($null -eq $curlCmd) { return "" }
    try {
        $headArgs = @("-sI", "--connect-timeout", "10", "--max-time", "20")
        if ($env:OS -eq "Windows_NT") {
            $headArgs += "--ssl-revoke-best-effort"
        }
        $headArgs += $TargetUrl
        $headers = & $curlCmd.Source @headArgs 2>$null
        foreach ($line in $headers) {
            if ($line -match '/releases/download/([^/]+)/') {
                return $Matches[1]
            }
        }
    } catch {}
    return ""
}

function Invoke-Aria2Download {
    param([string]$DownloadUrl, [string]$DestPath)

    $aria2 = Get-Aria2Exe
    if ($null -eq $aria2) { return $false }

    $destDir = Split-Path -Parent $DestPath
    $destName = Split-Path -Leaf $DestPath
    $ariaArgs = @(
        "-x16", "-s16", "-k1M",
        "--file-allocation=none", "--allow-overwrite=true", "--auto-file-renaming=false",
        "--max-tries=3", "--retry-wait=2", "--timeout=30",
        "--console-log-level=warn", "--summary-interval=0",
        "-d", "`"$destDir`"", "-o", "`"$destName`"", "`"$DownloadUrl`""
    )
    try {
        $proc = Start-Process -FilePath $aria2.Source -ArgumentList $ariaArgs -NoNewWindow -Wait -PassThru
        if ($proc.ExitCode -eq 0 -and (Test-Path $DestPath) -and ((Get-Item $DestPath).Length -gt 0)) {
            return $true
        }
        $script:LastDownloadError = "aria2c exited with code $($proc.ExitCode)"
    } catch {
        $script:LastDownloadError = $_.Exception.Message
    }
    return $false
}

function Test-PowerShellSyntax {
    param([string]$Path)
    try {
        $tokens = $null
        $parseErrors = $null
        [System.Management.Automation.Language.Parser]::ParseFile($Path, [ref]$tokens, [ref]$parseErrors) | Out-Null
        return ($parseErrors.Count -eq 0)
    } catch {
        return $false
    }
}

function Download-WithProgress {
    param([string]$DownloadUrl, [string]$DestPath, [long]$KnownTotal = 0, [switch]$PreferAria2)

    $script:LastDownloadError = ""
    $total = $KnownTotal
    $curlCmd = Get-CurlExe

    if ($PreferAria2) {
        if ($null -eq (Get-Aria2Exe)) {
            Say "!" "aria2c not found; using curl (single connection, slower)"
        } elseif (Invoke-Aria2Download -DownloadUrl $DownloadUrl -DestPath $DestPath) {
            Draw-Progress $Width "100"
            Write-Host ""
            return $true
        } else {
            Write-Host ""
            Say "!" "aria2c failed; falling back to curl"
        }
    }

    if ($null -ne $curlCmd) {
        $errTmp = [System.IO.Path]::GetTempFileName()
        try {
            $curlArgs = @("-fsSL4", "--connect-timeout", "15", "--retry", "2")
            if ($env:OS -eq "Windows_NT") {
                $curlArgs += "--ssl-revoke-best-effort"
            }
            $curlArgs += @("-o", "`"$DestPath`"", "`"$DownloadUrl`"")
            $proc = Start-Process -FilePath $curlCmd.Source -ArgumentList $curlArgs -NoNewWindow -PassThru -RedirectStandardError $errTmp
            $step = 0
            while (-not $proc.HasExited) {
                $cur = 0L
                if (Test-Path $DestPath) {
                    $cur = (Get-Item $DestPath -ErrorAction SilentlyContinue).Length
                }
                if ($total -gt 0) {
                    $pct = [int][Math]::Min(100, [Math]::Floor(($cur * 100.0) / $total))
                    $filled = [int][Math]::Floor(($pct * $Width) / 100.0)
                    Draw-Progress $filled "$pct"
                } else {
                    $filled = $step % $Width
                    $step++
                    Draw-Progress $filled ">>"
                }
                Start-Sleep -Milliseconds 60
            }
            $proc.WaitForExit()
            if ($proc.ExitCode -eq 2 -and $env:OS -eq "Windows_NT") {
                $curlArgs = @("-fsSL4", "--connect-timeout", "15", "--retry", "2", "-o", "`"$DestPath`"", "`"$DownloadUrl`"")
                $proc = Start-Process -FilePath $curlCmd.Source -ArgumentList $curlArgs -NoNewWindow -PassThru -RedirectStandardError $errTmp
                $proc.WaitForExit()
            }
            if ($proc.ExitCode -eq 0 -and (Test-Path $DestPath) -and ((Get-Item $DestPath).Length -gt 0)) {
                Draw-Progress $Width "100"
                Write-Host ""
                return $true
            }
            Write-Host ""
            $errMsg = (Get-Content -Path $errTmp -Raw -ErrorAction SilentlyContinue)
            if (-not [string]::IsNullOrWhiteSpace($errMsg)) {
                $script:LastDownloadError = $errMsg.Trim()
            } else {
                $script:LastDownloadError = "curl exited with code $($proc.ExitCode)"
            }
        } catch {
            Write-Host ""
            $script:LastDownloadError = $_.Exception.Message
        } finally {
            if (Test-Path $errTmp) { Remove-Item -Force -Path $errTmp -ErrorAction SilentlyContinue }
        }
    }

    # Fallback: .NET HttpWebRequest
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    $resp = $null
    $inStream = $null
    $outStream = $null
    try {
        $req = [System.Net.HttpWebRequest]::Create($DownloadUrl)
        $req.UserAgent = "promix-setup"
        $req.AllowAutoRedirect = $true
        $req.Timeout = 30000
        $req.ReadWriteTimeout = 60000
        $resp = $req.GetResponse()
        if ($total -le 0 -and $resp.ContentLength -gt 0) {
            $total = [long]$resp.ContentLength
        }
        $inStream = $resp.GetResponseStream()
        $outStream = [System.IO.File]::Open($DestPath, [System.IO.FileMode]::Create, [System.IO.FileAccess]::Write)
        $buffer = New-Object byte[] 32768
        [long]$cur = 0
        $step = 0
        $lastTick = [Environment]::TickCount
        while (($read = $inStream.Read($buffer, 0, $buffer.Length)) -gt 0) {
            $outStream.Write($buffer, 0, $read)
            $cur += $read
            $now = [Environment]::TickCount
            if (($now - $lastTick) -ge 60) {
                if ($total -gt 0) {
                    $pct = [int][Math]::Min(100, [Math]::Floor(($cur * 100.0) / $total))
                    $filled = [int][Math]::Floor(($pct * $Width) / 100.0)
                    Draw-Progress $filled "$pct"
                } else {
                    $filled = $step % $Width
                    $step++
                    Draw-Progress $filled ">>"
                }
                $lastTick = $now
            }
        }
        Draw-Progress $Width "100"
        Write-Host ""
        return $true
    } catch {
        Write-Host ""
        $script:LastDownloadError = $_.Exception.Message
        return $false
    } finally {
        if ($null -ne $outStream) { $outStream.Dispose() }
        if ($null -ne $inStream) { $inStream.Dispose() }
        if ($null -ne $resp) { $resp.Close() }
    }
}

$running = Get-Process -Name "promix" -ErrorAction SilentlyContinue
if ($running) {
    Say "!" "Promix is currently running. Please close it before reinstalling."
    [Environment]::ExitCode = 1
    return
}

$Tmp = [System.IO.Path]::GetTempFileName()
$LogoTmp = [System.IO.Path]::GetTempFileName()
$UpdateTmp = [System.IO.Path]::GetTempFileName()

try {
    Say "+" "Finding the latest stable release..."
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    $ReleaseUrl = "https://api.github.com/repos/$Repo/releases/latest"
    $Release = $null
    $curlCmd = Get-CurlExe
    if ($null -ne $curlCmd) {
        try {
            $apiArgs = @("-fsSL4", "--connect-timeout", "15", "--max-time", "25", "-H", "User-Agent: promix-setup")
            if ($env:OS -eq "Windows_NT") {
                $apiArgs += "--ssl-revoke-best-effort"
            }
            $apiArgs += $ReleaseUrl
            $json = & $curlCmd.Source @apiArgs 2>$null
            if ($LASTEXITCODE -eq 2 -and $env:OS -eq "Windows_NT") {
                $json = & $curlCmd.Source -fsSL4 --connect-timeout 15 --max-time 25 -H "User-Agent: promix-setup" $ReleaseUrl 2>$null
            }
            if ($LASTEXITCODE -eq 0 -and -not [string]::IsNullOrWhiteSpace($json)) {
                $Release = ($json -join "`n") | ConvertFrom-Json
            }
        } catch {
            $Release = $null
        }
    }
    if ($null -eq $Release) {
        try {
            $Release = Invoke-RestMethod -Uri $ReleaseUrl -Headers @{ "User-Agent" = "promix-setup" } -TimeoutSec 25
        } catch {
            $Release = $null
        }
    }

    $MatchAsset = $null
    if ($null -ne $Release -and $null -ne $Release.assets) {
        $MatchAsset = $Release.assets | Where-Object { $_.name -eq $Asset } | Select-Object -First 1
    }

    $DownloadUrl = ""
    [long]$TotalSize = 0
    if ($null -ne $MatchAsset -and -not [string]::IsNullOrWhiteSpace($MatchAsset.browser_download_url)) {
        $DownloadUrl = [string]$MatchAsset.browser_download_url
        if ($null -ne $MatchAsset.size) {
            $TotalSize = [long]$MatchAsset.size
        }
        if ($null -ne $MatchAsset.digest) {
            $ExpectedSha = (([string]$MatchAsset.digest) -replace '^sha256:', '').Trim()
        }
    }
    if ([string]::IsNullOrWhiteSpace($DownloadUrl)) {
        # API rate-limited/down: use the stable latest/download URL instead
        Say "!" "API lookup failed; trying the stable latest download URL..."
        $DownloadUrl = "https://github.com/$Repo/releases/latest/download/$Asset"
        $ExpectedSha = ""
    }
    if ($null -ne $Release -and -not [string]::IsNullOrWhiteSpace($Release.tag_name)) {
        $TargetVersion = [string]$Release.tag_name
    }
    if ([string]::IsNullOrWhiteSpace($TargetVersion)) {
        $TargetVersion = Get-ReleaseTagFromRedirect -TargetUrl $DownloadUrl
    }

    Say "+" "Setting up the place..."
    New-Item -ItemType Directory -Force -Path $Dir | Out-Null

    $VersionFile = Join-Path $Dir "version"
    if (Test-Path $VersionFile) {
        try {
            $v = Get-Content -Path $VersionFile -TotalCount 1 -ErrorAction Stop
            if (-not [string]::IsNullOrWhiteSpace($v)) { $InstalledVersion = $v.Trim() }
        } catch {}
    }
    if ([string]::IsNullOrWhiteSpace($InstalledVersion)) {
        if (Test-Path (Join-Path $Dir $Asset)) {
            $InstalledVersion = "unknown"
        } else {
            $InstalledVersion = "not installed"
        }
    }
    $TargetDisplay = "latest"
    if (-not [string]::IsNullOrWhiteSpace($TargetVersion)) { $TargetDisplay = $TargetVersion }
    Say "+" "Current version: $InstalledVersion"
    Say "+" "Target version:  $TargetDisplay"
    if (-not [string]::IsNullOrWhiteSpace($TargetVersion) -and $InstalledVersion -eq $TargetVersion) {
        Say "+" "Already on $TargetVersion; reinstalling the same release."
    }

    if ([string]::IsNullOrWhiteSpace($ExpectedSha) -or ($ExpectedSha -notmatch '^[0-9a-fA-F]{64}$')) {
        Say "!" "No SHA-256 checksum available; refusing to install unverified binary."
        [Environment]::ExitCode = 1
        return
    }

    Say "+" "Downloading Promix $TargetDisplay..."
    $ok = Download-WithProgress -DownloadUrl $DownloadUrl -DestPath $Tmp -KnownTotal $TotalSize -PreferAria2
    if (-not $ok -or -not (Test-Path $Tmp) -or ((Get-Item $Tmp).Length -le 2)) {
        if (-not [string]::IsNullOrWhiteSpace($LastDownloadError)) {
            Say "!" "Download failed ($LastDownloadError), nothing was changed."
        } else {
            Say "!" "Download failed, nothing was changed."
        }
        [Environment]::ExitCode = 1
        return
    }

    $actualSha = (Get-FileHash -Algorithm SHA256 -Path $Tmp).Hash.ToLowerInvariant()
    if ($actualSha -ne $ExpectedSha.ToLowerInvariant()) {
        Say "!" "Checksum mismatch, nothing was changed."
        [Environment]::ExitCode = 1
        return
    }
    Say "+" "Checksum OK."

    $magic = [System.IO.File]::ReadAllBytes($Tmp)[0..1]
    if ($magic[0] -ne 0x4D -or $magic[1] -ne 0x5A) {
        Say "!" "Downloaded file is not a valid Windows executable, nothing was changed."
        [Environment]::ExitCode = 1
        return
    }

    Say "+" "Installing..."
    $ExeDest = Join-Path $Dir $Asset
    $ExeStaging = Join-Path $Dir "$Asset.new"
    Copy-Item -Force -Path $Tmp -Destination $ExeStaging
    Move-Item -Force -Path $ExeStaging -Destination $ExeDest

    if (-not [string]::IsNullOrWhiteSpace($TargetVersion)) {
        try {
            [System.IO.File]::WriteAllText((Join-Path $Dir "version"), "$TargetVersion`n", [System.Text.Encoding]::ASCII)
        } catch {
            Say "!" "Could not record version metadata (continuing)."
        }
    }

    Say "+" "Downloading the logo..."
    $IconDest = Join-Path $Dir "promix.ico"
    $HaveIcon = $false
    if ((Download-WithProgress -DownloadUrl $LogoUrl -DestPath $LogoTmp) -and ((Get-Item $LogoTmp).Length -gt 6)) {
        $icoMagic = [System.IO.File]::ReadAllBytes($LogoTmp)[0..3]
        if ($icoMagic[0] -eq 0x00 -and $icoMagic[1] -eq 0x00 -and $icoMagic[2] -eq 0x01 -and $icoMagic[3] -eq 0x00) {
            Copy-Item -Force -Path $LogoTmp -Destination $IconDest
            $HaveIcon = $true
        } else {
            Say "!" "Downloaded logo is not a valid ICO file (continuing without it)"
        }
    } else {
        Say "!" "Could not fetch the logo (continuing without it)"
    }

    Say "+" "Updating the update command..."
    $HaveUpdater = $false
    $UpdateOk = $false
    $SelfPath = $PSCommandPath
    if ([string]::IsNullOrWhiteSpace($SelfPath)) { $SelfPath = $MyInvocation.MyCommand.Path }
    if (-not [string]::IsNullOrWhiteSpace($SelfPath)) {
        $SelfDir = Split-Path -Parent $SelfPath
        $LocalUpdate = Join-Path $SelfDir "promix-update.ps1"
        if (Test-Path $LocalUpdate) {
            Copy-Item -Force -Path $LocalUpdate -Destination $UpdateTmp
            if (Test-PowerShellSyntax $UpdateTmp) { $UpdateOk = $true }
        }
    }
    if (-not $UpdateOk) {
        if ((Download-WithProgress -DownloadUrl $UpdateFileUrl -DestPath $UpdateTmp) -and
            (Test-Path $UpdateTmp) -and ((Get-Item $UpdateTmp).Length -gt 0) -and
            (Test-PowerShellSyntax $UpdateTmp)) {
            $UpdateOk = $true
        }
    }
    if ($UpdateOk) {
        $UpdatePs1 = Join-Path $Dir "promix-update.ps1"
        $UpdateCmd = Join-Path $Dir "promix-update.cmd"
        Copy-Item -Force -Path $UpdateTmp -Destination $UpdatePs1
        $CmdBody = "@echo off`r`n`"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe`" -NoProfile -ExecutionPolicy Bypass -File `"%~dp0promix-update.ps1`" %*`r`n"
        [System.IO.File]::WriteAllText($UpdateCmd, $CmdBody, [System.Text.Encoding]::ASCII)
        $HaveUpdater = $true
    } else {
        Say "!" "Could not fetch promix-update.ps1 (old one kept)"
    }

    Say "+" "Linking commands..."
    $UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
    $Parts = @()
    if (-not [string]::IsNullOrWhiteSpace($UserPath)) {
        $Parts = $UserPath -split ";" | Where-Object { -not [string]::IsNullOrWhiteSpace($_) }
    }
    $NormalizedDir = $Dir.TrimEnd("\").ToLowerInvariant()
    $HasDir = $false
    foreach ($p in $Parts) {
        if ($p.TrimEnd("\").ToLowerInvariant() -eq $NormalizedDir) {
            $HasDir = $true
            break
        }
    }
    if (-not $HasDir) {
        $NewUserPath = (($Parts + $Dir) -join ";")
        [Environment]::SetEnvironmentVariable("Path", $NewUserPath, "User")
    }
    if (($env:Path -split ";") -notcontains $Dir) {
        $env:Path = "$Dir;$env:Path"
    }

    Say "+" "Application setup time..."
    try {
        $ProgramsDir = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
        if (Test-Path $ProgramsDir) {
            $LnkPath = Join-Path $ProgramsDir "Promix.lnk"
            if (Test-Path $LnkPath) {
                Remove-Item -Force -Path $LnkPath -ErrorAction SilentlyContinue
            }
            $Shell = New-Object -ComObject WScript.Shell
            $Shortcut = $Shell.CreateShortcut($LnkPath)
            $Shortcut.TargetPath = $ExeDest
            $Shortcut.WorkingDirectory = $env:USERPROFILE
            $Shortcut.Description = "A lightweight, fast terminal-based text editor with TUI"
            if ($HaveIcon) {
                $Shortcut.IconLocation = "$IconDest,0"
            }
            $Shortcut.Save()
            try {
                Start-Process -FilePath "ie4uinit.exe" -ArgumentList "-show" -WindowStyle Hidden -ErrorAction SilentlyContinue
            } catch {}
        }
    } catch {
        Say "!" "Could not create Start Menu shortcut (skipped)"
    }

    $DoneVersion = "Promix $TargetDisplay installed"
    if ($InstalledVersion -eq $TargetDisplay -and $InstalledVersion -ne "not installed") {
        $DoneVersion = "Promix $TargetDisplay reinstalled"
    } elseif ($InstalledVersion -ne "not installed") {
        $DoneVersion = "Promix updated: $InstalledVersion -> $TargetDisplay"
    }
    if ($HaveUpdater) {
        Say "=" "I am done... $DoneVersion. Open a new terminal and run 'promix' to start, 'promix-update' to update."
    } else {
        Say "=" "I am done... $DoneVersion. Open a new terminal and run 'promix' to start."
    }
} finally {
    foreach ($f in @($Tmp, $LogoTmp, $UpdateTmp)) {
        if (Test-Path $f) { Remove-Item -Force -Path $f -ErrorAction SilentlyContinue }
    }
}
}
