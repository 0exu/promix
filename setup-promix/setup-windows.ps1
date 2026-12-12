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

function Download-WithProgress {
    param([string]$DownloadUrl, [string]$DestPath, [long]$KnownTotal = 0)

    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    $req = [System.Net.HttpWebRequest]::Create($DownloadUrl)
    $req.UserAgent = "promix-setup"
    $req.AllowAutoRedirect = $true
    $req.Timeout = 15000
    $req.ReadWriteTimeout = 30000

    $resp = $null
    $inStream = $null
    $outStream = $null
    try {
        $resp = $req.GetResponse()
        $total = $KnownTotal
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
            if (($now - $lastTick) -ge 50) {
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
    try {
        $Release = Invoke-RestMethod -Uri $ReleaseUrl -Headers @{ "User-Agent" = "promix-setup" } -TimeoutSec 20
    } catch {
        $Release = $null
    }

    $MatchAsset = $null
    if ($null -ne $Release -and $null -ne $Release.assets) {
        $MatchAsset = $Release.assets | Where-Object { $_.name -eq $Asset } | Select-Object -First 1
    }
    if ($null -eq $MatchAsset -or [string]::IsNullOrWhiteSpace($MatchAsset.browser_download_url)) {
        Say "!" "No stable release with an asset named '$Asset' found"
        [Environment]::ExitCode = 1
    return
    }

    $DownloadUrl = [string]$MatchAsset.browser_download_url
    [long]$TotalSize = 0
    if ($null -ne $MatchAsset.size) {
        $TotalSize = [long]$MatchAsset.size
    }

    Say "+" "Setting up the place..."
    New-Item -ItemType Directory -Force -Path $Dir | Out-Null

    Say "+" "Starting the download..."
    $ok = Download-WithProgress -DownloadUrl $DownloadUrl -DestPath $Tmp -KnownTotal $TotalSize
    if (-not $ok -or -not (Test-Path $Tmp) -or ((Get-Item $Tmp).Length -le 2)) {
        Say "!" "Download failed, nothing was changed."
        [Environment]::ExitCode = 1
    return
    }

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

    Say "+" "Downloading the logo..."
    $IconDest = Join-Path $Dir "promix.ico"
    $HaveIcon = $false
    if ((Download-WithProgress -DownloadUrl $LogoUrl -DestPath $LogoTmp) -and ((Get-Item $LogoTmp).Length -gt 0)) {
        Copy-Item -Force -Path $LogoTmp -Destination $IconDest
        $HaveIcon = $true
    } else {
        Say "!" "Could not fetch the logo (continuing without it)"
    }

    Say "+" "Downloading the update script..."
    $HaveUpdater = $false
    if ((Download-WithProgress -DownloadUrl $UpdateFileUrl -DestPath $UpdateTmp) -and ((Get-Item $UpdateTmp).Length -gt 0)) {
        $UpdatePs1 = Join-Path $Dir "promix-update.ps1"
        $UpdateCmd = Join-Path $Dir "promix-update.cmd"
        Copy-Item -Force -Path $UpdateTmp -Destination $UpdatePs1
        $CmdBody = "@echo off`r`npowershell -NoProfile -ExecutionPolicy Bypass -File `"%~dp0promix-update.ps1`" %*`r`n"
        [System.IO.File]::WriteAllText($UpdateCmd, $CmdBody, [System.Text.Encoding]::ASCII)
        $HaveUpdater = $true
    } else {
        Say "!" "Could not fetch promix-update.ps1 (update command skipped)"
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
            $Shell = New-Object -ComObject WScript.Shell
            $Shortcut = $Shell.CreateShortcut((Join-Path $ProgramsDir "Promix.lnk"))
            $Shortcut.TargetPath = $ExeDest
            $Shortcut.Description = "A lightweight, fast terminal-based text editor with TUI"
            if ($HaveIcon) {
                $Shortcut.IconLocation = "$IconDest,0"
            }
            $Shortcut.Save()
        }
    } catch {
        Say "!" "Could not create Start Menu shortcut (skipped)"
    }

    if ($HaveUpdater) {
        Say "=" "I am done... open a new terminal and run 'promix' to start, 'promix-update' to update."
    } else {
        Say "=" "I am done... open a new terminal and run 'promix' to start."
    }
} finally {
    foreach ($f in @($Tmp, $LogoTmp, $UpdateTmp)) {
        if (Test-Path $f) { Remove-Item -Force -Path $f -ErrorAction SilentlyContinue }
    }
}
}
