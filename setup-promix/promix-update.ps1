& {
# promix-update: update Promix to the latest stable release (Windows)
$ErrorActionPreference = "Stop"

$Repo = "0exu/promix"
$Asset = "promix.exe"
$Url = ""
$ExpectedSha = ""
$TargetVersion = ""
$InstalledVersion = ""
[long]$TotalSize = 0
$Dir = Join-Path $env:LOCALAPPDATA "Promix"
$File = "promix.exe"
$Width = 40
$Leaf = [char]::ConvertFromUtf32(0x1F33F)
$LastDownloadError = ""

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

function Get-InstalledVersion {
    param([string]$InstallDir, [string]$ExeName, [string]$RepoName)

    $versionFile = Join-Path $InstallDir "version"
    if (Test-Path $versionFile) {
        try {
            $v = Get-Content -Path $versionFile -TotalCount 1 -ErrorAction Stop
            if (-not [string]::IsNullOrWhiteSpace($v)) { return $v.Trim() }
        } catch {}
    }

    # Existing installs predate the version file. Match the installed binary
    # against release asset digests to recover their version on the first run.
    $exePath = Join-Path $InstallDir $ExeName
    if (-not (Test-Path $exePath)) { return "" }
    try {
        $hash = (Get-FileHash -Algorithm SHA256 -Path $exePath).Hash.ToLowerInvariant()
        $releases = Invoke-RestMethod -Uri "https://api.github.com/repos/$RepoName/releases?per_page=100" -Headers @{ "User-Agent" = "promix-update" } -TimeoutSec 25
        foreach ($r in @($releases)) {
            foreach ($a in @($r.assets)) {
                if ($null -eq $a) { continue }
                if ($a.name -eq $ExeName -and ([string]$a.digest).ToLowerInvariant() -eq "sha256:$hash") {
                    return [string]$r.tag_name
                }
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

function Get-RemoteSize {
    param([string]$TargetUrl)
    $curlCmd = Get-Command "curl.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($null -eq $curlCmd) {
        $curlCmd = Get-Command "curl" -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    }
    if ($null -ne $curlCmd) {
        try {
            $headers = & $curlCmd.Source -sIL4 --connect-timeout 10 --max-time 20 $TargetUrl 2>$null
            $size = 0L
            foreach ($line in $headers) {
                if ($line -match '^\s*content-length:\s*(\d+)') {
                    $size = [long]$Matches[1]
                }
            }
            return $size
        } catch {}
    }
    return 0L
}

function Download-WithProgress {
    param([string]$DownloadUrl, [string]$DestPath, [long]$KnownTotal = 0, [switch]$PreferAria2)

    $script:LastDownloadError = ""
    $total = $KnownTotal
    if ($total -le 0) {
        $total = Get-RemoteSize -TargetUrl $DownloadUrl
    }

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

    $curlCmd = Get-Command "curl.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($null -eq $curlCmd) {
        $curlCmd = Get-Command "curl" -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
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
        $req.UserAgent = "promix-updater"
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
    Say "!" "Promix is currently running. Close it before updating; old file kept."
    [Environment]::ExitCode = 1
    return
}

if (-not (Test-Path $Dir)) {
    New-Item -ItemType Directory -Force -Path $Dir | Out-Null
}

Say "+" "Finding the latest stable release..."
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$ReleaseUrl = "https://api.github.com/repos/$Repo/releases/latest"
$Release = $null
$curlCmd = Get-CurlExe
if ($null -ne $curlCmd) {
    try {
        $apiArgs = @("-fsSL4", "--connect-timeout", "15", "--max-time", "25", "-H", "User-Agent: promix-update")
        if ($env:OS -eq "Windows_NT") {
            $apiArgs += "--ssl-revoke-best-effort"
        }
        $apiArgs += $ReleaseUrl
        $json = & $curlCmd.Source @apiArgs 2>$null
        if ($LASTEXITCODE -eq 2 -and $env:OS -eq "Windows_NT") {
            $json = & $curlCmd.Source -fsSL4 --connect-timeout 15 --max-time 25 -H "User-Agent: promix-update" $ReleaseUrl 2>$null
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
        $Release = Invoke-RestMethod -Uri $ReleaseUrl -Headers @{ "User-Agent" = "promix-update" } -TimeoutSec 25
    } catch {
        $Release = $null
    }
}

if ($null -ne $Release -and $null -ne $Release.assets) {
    $MatchAsset = $Release.assets | Where-Object { $_.name -eq $Asset } | Select-Object -First 1
    if ($null -ne $MatchAsset -and -not [string]::IsNullOrWhiteSpace($MatchAsset.browser_download_url)) {
        $Url = [string]$MatchAsset.browser_download_url
        if ($null -ne $MatchAsset.size) { $TotalSize = [long]$MatchAsset.size }
        if ($null -ne $MatchAsset.digest) {
            $ExpectedSha = (([string]$MatchAsset.digest) -replace '^sha256:', '').Trim()
        }
    }
}
if ($null -ne $Release -and -not [string]::IsNullOrWhiteSpace($Release.tag_name)) {
    $TargetVersion = [string]$Release.tag_name
}
if ([string]::IsNullOrWhiteSpace($Url)) {
    # API rate-limited/down: use the stable latest/download URL instead
    $Url = "https://github.com/$Repo/releases/latest/download/$Asset"
    $ExpectedSha = ""
}
if ([string]::IsNullOrWhiteSpace($TargetVersion)) {
    $TargetVersion = Get-ReleaseTagFromRedirect -TargetUrl $Url
}

if (-not (Test-Path (Join-Path $Dir "version")) -and (Test-Path (Join-Path $Dir $File))) {
    Say "+" "Detecting installed version..."
}
$InstalledVersion = Get-InstalledVersion -InstallDir $Dir -ExeName $File -RepoName $Repo
if ([string]::IsNullOrWhiteSpace($InstalledVersion)) {
    if (Test-Path (Join-Path $Dir $File)) {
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
    Say "=" "Already up to date: $TargetVersion. Nothing to install."
    [Environment]::ExitCode = 0
    return
}

if ([string]::IsNullOrWhiteSpace($ExpectedSha) -or ($ExpectedSha -notmatch '^[0-9a-fA-F]{64}$')) {
    Say "!" "No SHA-256 checksum available; refusing to install unverified binary."
    [Environment]::ExitCode = 1
    return
}

$Tmp = [System.IO.Path]::GetTempFileName()
try {
    Say "+" "Downloading Promix $TargetDisplay..."
    $ok = Download-WithProgress -DownloadUrl $Url -DestPath $Tmp -KnownTotal $TotalSize -PreferAria2
    if (-not $ok -or -not (Test-Path $Tmp) -or ((Get-Item $Tmp).Length -le 2)) {
        if (-not [string]::IsNullOrWhiteSpace($LastDownloadError)) {
            Say "!" "Download failed ($LastDownloadError), old file kept."
        } else {
            Say "!" "Download failed, old file kept."
        }
        [Environment]::ExitCode = 1
        return
    }

    $actualSha = (Get-FileHash -Algorithm SHA256 -Path $Tmp).Hash.ToLowerInvariant()
    if ($actualSha -ne $ExpectedSha.ToLowerInvariant()) {
        Say "!" "Checksum mismatch - download corrupt, old file kept."
        [Environment]::ExitCode = 1
        return
    }
    Say "+" "Checksum OK."

    $magic = [System.IO.File]::ReadAllBytes($Tmp)[0..1]
    if ($magic[0] -ne 0x4D -or $magic[1] -ne 0x5A) {
        Say "!" "Downloaded file is not a valid Windows executable, old file kept."
        [Environment]::ExitCode = 1
        return
    }

    Say "+" "Installing..."
    $dest = Join-Path $Dir $File
    $staging = Join-Path $Dir "$File.new"
    Copy-Item -Force -Path $Tmp -Destination $staging
    Move-Item -Force -Path $staging -Destination $dest

    if (-not [string]::IsNullOrWhiteSpace($TargetVersion)) {
        try {
            [System.IO.File]::WriteAllText((Join-Path $Dir "version"), "$TargetVersion`n", [System.Text.Encoding]::ASCII)
        } catch {
            Say "!" "Could not record version metadata (continuing)."
        }
    }

    $DoneVersion = "Promix $TargetDisplay installed"
    if ($InstalledVersion -ne "not installed" -and $InstalledVersion -ne $TargetDisplay) {
        $DoneVersion = "Promix updated: $InstalledVersion -> $TargetDisplay"
    }
    Say "=" "I am done... $DoneVersion."
} finally {
    if (Test-Path $Tmp) { Remove-Item -Force -Path $Tmp -ErrorAction SilentlyContinue }
}
}
