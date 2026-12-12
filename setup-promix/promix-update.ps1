& {
# promix-update: update Promix to the latest stable release (Windows)
$ErrorActionPreference = "Stop"

$Url = "https://github.com/0exu/promix/releases/latest/download/promix.exe"
$Dir = Join-Path $env:LOCALAPPDATA "Promix"
$File = "promix.exe"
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
    $req.UserAgent = "promix-updater"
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
        Say "!" "Download failed, old file kept."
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
