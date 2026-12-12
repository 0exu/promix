& {
# promix-update: update Promix to the latest stable release (Windows)
$ErrorActionPreference = "Stop"

$Url = "https://github.com/0exu/promix/releases/latest/download/promix.exe"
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

function Get-RemoteSize {
    param([string]$TargetUrl)
    $curlCmd = Get-Command "curl.exe" -ErrorAction SilentlyContinue
    if ($null -eq $curlCmd) {
        $curlCmd = Get-Command "curl" -CommandType Application -ErrorAction SilentlyContinue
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
    param([string]$DownloadUrl, [string]$DestPath, [long]$KnownTotal = 0)

    $script:LastDownloadError = ""
    $total = $KnownTotal
    if ($total -le 0) {
        $total = Get-RemoteSize -TargetUrl $DownloadUrl
    }

    $curlCmd = Get-Command "curl.exe" -ErrorAction SilentlyContinue
    if ($null -eq $curlCmd) {
        $curlCmd = Get-Command "curl" -CommandType Application -ErrorAction SilentlyContinue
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

$Tmp = [System.IO.Path]::GetTempFileName()
try {
    Say "+" "Starting download..."
    $ok = Download-WithProgress -DownloadUrl $Url -DestPath $Tmp
    if (-not $ok -or -not (Test-Path $Tmp) -or ((Get-Item $Tmp).Length -le 2)) {
        if (-not [string]::IsNullOrWhiteSpace($LastDownloadError)) {
            Say "!" "Download failed ($LastDownloadError), old file kept."
        } else {
            Say "!" "Download failed, old file kept."
        }
        [Environment]::ExitCode = 1
        return
    }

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

    Say "=" "I am done..."
} finally {
    if (Test-Path $Tmp) { Remove-Item -Force -Path $Tmp -ErrorAction SilentlyContinue }
}
}
