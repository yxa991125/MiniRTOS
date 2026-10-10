param(
    [Parameter(Mandatory = $true)]
    [string]$Port,
    [string]$Board = "f411-nucleo",
    [string]$Chip,
    [int]$Baud = 0,
    [string]$Binary,
    [string]$OutputRoot = "",
    [int]$Speed = 100,
    [string]$Probe,
    [int]$DurationSec = 60,
    [int]$ResetDelayMs = 200,
    [int]$ReadSliceMs = 0,
    [int]$PauseMs = 0,
    [int]$StatEvery = -1,
    [int]$RetryLimit = 2,
    [string]$RunId,
    [switch]$NoFlash,
    [switch]$NoReset
)

$ErrorActionPreference = "Stop"

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = Split-Path -Parent (Split-Path -Parent $scriptDir)
. (Join-Path (Join-Path (Split-Path -Parent $scriptDir) 'lib') "board_profiles.ps1")

$boardConfig = Resolve-BoardConfig -Name $Board
if ([string]::IsNullOrWhiteSpace($Chip)) {
    $Chip = $boardConfig.chip
}
if ($Baud -le 0) {
    if ($boardConfig.PSObject.Properties.Name -contains 'baud') {
        $Baud = [int]$boardConfig.baud
    } else {
        $Baud = 115200
    }
}
$effectiveDtrEnable = if ($boardConfig.PSObject.Properties.Name -contains 'serial_dtr_enable') { [bool]$boardConfig.serial_dtr_enable } else { $false }
$effectiveRtsEnable = if ($boardConfig.PSObject.Properties.Name -contains 'serial_rts_enable') { [bool]$boardConfig.serial_rts_enable } else { $false }
if ($ReadSliceMs -le 0) {
    if ($boardConfig.PSObject.Properties.Name -contains 'soak_read_slice_ms') {
        $ReadSliceMs = [int]$boardConfig.soak_read_slice_ms
    } else {
        $ReadSliceMs = 1800
    }
}
if ($PauseMs -le 0) {
    if ($boardConfig.PSObject.Properties.Name -contains 'soak_pause_ms') {
        $PauseMs = [int]$boardConfig.soak_pause_ms
    } else {
        $PauseMs = 100
    }
}
if ($StatEvery -lt 0) {
    if ($boardConfig.PSObject.Properties.Name -contains 'soak_stat_every') {
        $StatEvery = [int]$boardConfig.soak_stat_every
    } else {
        $StatEvery = 5
    }
}
if ([string]::IsNullOrWhiteSpace($Binary)) {
    $Binary = Join-Path (Join-Path (Join-Path "target" $boardConfig.target) "release") "CortexOS"
}
if ([string]::IsNullOrWhiteSpace($OutputRoot)) {
    $OutputRoot = Join-Path $repoRoot "runs/soak"
}

$timestamp = if ($RunId) { $RunId } else { Get-Date -Format "yyyyMMdd_HHmmss" }
$outputDir = Join-Path $OutputRoot $timestamp
New-Item -ItemType Directory -Force -Path $outputDir | Out-Null
$logPath = Join-Path $outputDir "session.log"
$summaryCsv = Join-Path $outputDir "summary.csv"
$summaryJson = Join-Path $outputDir "summary.json"

$logLines = New-Object System.Collections.Generic.List[string]
$commandFailures = New-Object System.Collections.Generic.List[string]
$logWriter = $null

function Add-LogLine {
    param([string]$Line)
    $script:logLines.Add($Line) | Out-Null
    if ($null -ne $script:logWriter) {
        $script:logWriter.WriteLine($Line)
        $script:logWriter.Flush()
    }
}

function Normalize-Line {
    param([string]$RawLine)
    if ($null -eq $RawLine) {
        return ""
    }
    # Keep protocol text stable by dropping control characters introduced by line noise.
    $line = $RawLine -replace "[\u0000-\u0008\u000B\u000C\u000E-\u001F\u007F]", ""
    return $line.Trim()
}

function Read-Lines {
    param(
        [System.IO.Ports.SerialPort]$Serial,
        [int]$WindowMs
    )

    $end = (Get-Date).AddMilliseconds($WindowMs)
    $items = New-Object System.Collections.Generic.List[string]
    while ((Get-Date) -lt $end) {
        try {
            $line = Normalize-Line -RawLine ($Serial.ReadLine().TrimEnd("`r", "`n"))
            if ([string]::IsNullOrWhiteSpace($line)) {
                continue
            }
            $items.Add($line) | Out-Null
            Add-LogLine $line
        }
        catch [System.TimeoutException] {
        }
    }
    return $items
}

function Invoke-CommandAndAwait {
    param(
        [System.IO.Ports.SerialPort]$Serial,
        [string]$Command,
        [string]$ExpectPattern,
        [int]$TimeoutMs,
        [int]$QuietAfterMatchMs = 0
    )

    $Serial.Write($Command + "`r`n")
    $deadline = (Get-Date).AddMilliseconds($TimeoutMs)
    $matched = $false
    $quietUntil = $null
    $retryable = $false
    $lastError = ""
    while ((Get-Date) -lt $deadline) {
        if ($matched -and $null -ne $quietUntil -and (Get-Date) -ge $quietUntil) {
            break
        }
        try {
            $line = Normalize-Line -RawLine ($Serial.ReadLine().TrimEnd("`r", "`n"))
            if ([string]::IsNullOrWhiteSpace($line)) {
                continue
            }
            Add-LogLine $line
            if ($line -match $ExpectPattern) {
                $matched = $true
                if ($QuietAfterMatchMs -gt 0) {
                    $quietUntil = (Get-Date).AddMilliseconds($QuietAfterMatchMs)
                }
            } elseif ($line -match '^ERR ') {
                $retryable = $true
                $lastError = $line
                break
            } elseif ($matched -and $QuietAfterMatchMs -gt 0) {
                # Keep extending quiet window while trailing lines from the same command are flowing.
                $quietUntil = (Get-Date).AddMilliseconds($QuietAfterMatchMs)
            }
        }
        catch [System.TimeoutException] {
            # After a match, a read timeout indicates line burst is drained.
            if ($matched -and $QuietAfterMatchMs -le 0) {
                break
            }
        }
    }

    if (-not $matched -and [string]::IsNullOrWhiteSpace($lastError)) {
        $lastError = "timeout"
    }

    return [pscustomobject]@{
        matched = $matched
        retryable = (-not $matched)
        reason = if ($matched) { "" } elseif ($retryable -and -not [string]::IsNullOrWhiteSpace($lastError)) { $lastError } else { "timeout" }
    }
}

$commandPlan = @(
    @{ name = "PING"; cmd = "PING"; expect = '^PONG$' },
    @{ name = "ECHO"; cmd = "ECHO soak"; expect = '^soak$' },
    @{ name = "LED"; cmd = "LED TOGGLE"; expect = '^OK$|^ERR led_unavailable$' },
    @{ name = "PWM"; cmd = "PWM 50"; expect = '^OK$|^ERR pwm_unavailable$' }
)
$statEntry = @{ name = "STAT"; cmd = "STAT"; expect = '^STAT ' }

$serial = $null
try {
    $logWriter = New-Object System.IO.StreamWriter($logPath, $false, [System.Text.UTF8Encoding]::new($false))

    if (-not $NoFlash) {
        Write-Host "flashing $Binary"
        $downloadArgs = @(
            'download',
            '--chip', $Chip,
            '--protocol', $boardConfig.probe_protocol,
            '--speed', $Speed,
            '--verify',
            $Binary
        )
        if ($Probe) {
            $downloadArgs += @('--probe', $Probe)
        }
        & probe-rs $downloadArgs
        if ($LASTEXITCODE -ne 0) {
            throw "probe-rs download failed"
        }
    }

    $serial = New-Object System.IO.Ports.SerialPort $Port, $Baud, "None", 8, "One"
    $serial.NewLine = "`n"
    $serial.ReadTimeout = 200
    $serial.DtrEnable = $effectiveDtrEnable
    $serial.RtsEnable = $effectiveRtsEnable
    $serial.Open()
    $serial.DiscardInBuffer()
    $serial.DiscardOutBuffer()

    if (-not $NoReset) {
        Write-Host "resetting target"
        $resetArgs = @(
            'reset',
            '--chip', $Chip,
            '--protocol', $boardConfig.probe_protocol,
            '--speed', $Speed
        )
        if ($Probe) {
            $resetArgs += @('--probe', $Probe)
        }
        & probe-rs $resetArgs
        if ($LASTEXITCODE -ne 0) {
            throw "probe-rs reset failed"
        }

        Start-Sleep -Milliseconds $ResetDelayMs
    }

    $bootLines = Read-Lines -Serial $serial -WindowMs 2500

    $bootSeen = @($bootLines | Where-Object { $_ -match 'boot ok \(' }).Count -gt 0
    $taskBannerSeen = @($bootLines | Where-Object { $_ -match 'app tasks created:' }).Count -gt 0

    $syncOk = $false
    for ($i = 0; $i -lt 6 -and -not $syncOk; $i++) {
        $syncResult = Invoke-CommandAndAwait -Serial $serial -Command "PING" -ExpectPattern '^PONG$' -TimeoutMs 1500 -QuietAfterMatchMs 120
        $syncOk = [bool]$syncResult.matched
        if (-not $syncOk) {
            Add-LogLine ("soak_sync_retry attempt={0} reason={1}" -f ($i + 1), $syncResult.reason)
            Start-Sleep -Milliseconds 200
        }
    }
    if (-not $syncOk) {
        throw "failed to synchronize command channel (PING/PONG timeout)"
    }

    $commandsSent = 0
    $commandsPassed = 0
    $commandsFailed = 0
    $commandRetries = 0
    $deadline = (Get-Date).AddSeconds($DurationSec)
    $planIndex = 0
    $commandsSinceStat = 0

    while ((Get-Date) -lt $deadline) {
        if ($StatEvery -gt 0 -and $commandsSinceStat -ge $StatEvery) {
            $entry = $statEntry
            $commandsSinceStat = 0
        }
        else {
            $entry = $commandPlan[$planIndex % $commandPlan.Count]
            $planIndex++
            $commandsSinceStat++
        }

        $commandsSent++
        $quietAfterMatchMs = if ($entry.name -eq 'STAT') { 700 } else { 120 }
        $attempt = 0
        $result = $null
        do {
            $attempt++
            $result = Invoke-CommandAndAwait -Serial $serial -Command $entry.cmd -ExpectPattern $entry.expect -TimeoutMs $ReadSliceMs -QuietAfterMatchMs $quietAfterMatchMs
            if (-not $result.matched -and $attempt -le $RetryLimit) {
                $commandRetries++
                Add-LogLine ("soak_retry name={0} attempt={1} reason={2}" -f $entry.name, $attempt, $result.reason)
            }
        } while (-not $result.matched -and $attempt -le $RetryLimit)

        Add-LogLine ("soak_cmd name={0} matched={1} attempts={2} reason={3}" -f $entry.name, $result.matched, $attempt, $result.reason)
        if ($result.matched) {
            $commandsPassed++
        }
        else {
            $commandsFailed++
            $commandFailures.Add($entry.name) | Out-Null
        }
        Start-Sleep -Milliseconds $PauseMs
    }

    $null = Read-Lines -Serial $serial -WindowMs 1500
}
finally {
    if ($null -ne $serial) {
        if ($serial.IsOpen) {
            $serial.Close()
        }
        $serial.Dispose()
    }
    if ($null -ne $logWriter) {
        $logWriter.Dispose()
    }
}

$faultLines = @($logLines | Where-Object { $_ -match '^fault:' })
$errorLines = @($logLines | Where-Object { $_ -match '^ERR' })
$healthLines = @($logLines | Where-Object { $_ -match '^(health:|STAT )' })

$maxFeeds = 0
$maxStale = 0
$maxRxOv = 0
$maxTxOv = 0
$maxRxErr = 0
$maxTxErr = 0
$maxTxRecover = 0
$maxLineDrop = 0
$maxCmdDrop = 0
foreach ($line in $healthLines) {
    if ($line -match 'feeds=(\d+)') { $maxFeeds = [Math]::Max($maxFeeds, [int]$Matches[1]) }
    if ($line -match 'stale=(\d+)') { $maxStale = [Math]::Max($maxStale, [int]$Matches[1]) }
    if ($line -match 'rxov=(\d+)') { $maxRxOv = [Math]::Max($maxRxOv, [int]$Matches[1]) }
    if ($line -match 'txov=(\d+)') { $maxTxOv = [Math]::Max($maxTxOv, [int]$Matches[1]) }
    if ($line -match 'rxerr=(\d+)') { $maxRxErr = [Math]::Max($maxRxErr, [int]$Matches[1]) }
    if ($line -match 'txerr=(\d+)') { $maxTxErr = [Math]::Max($maxTxErr, [int]$Matches[1]) }
    if ($line -match 'txrec=(\d+)') { $maxTxRecover = [Math]::Max($maxTxRecover, [int]$Matches[1]) }
    if ($line -match 'line_drop=(\d+)') { $maxLineDrop = [Math]::Max($maxLineDrop, [int]$Matches[1]) }
    if ($line -match 'cmd_drop=(\d+)') { $maxCmdDrop = [Math]::Max($maxCmdDrop, [int]$Matches[1]) }
}

$summary = [pscustomobject]@{
    timestamp = $timestamp
    board = $boardConfig.name
    chip = $Chip
    probe = if ($Probe) { $Probe } else { '' }
    port = $Port
    serial_dtr_enable = $effectiveDtrEnable
    serial_rts_enable = $effectiveRtsEnable
    duration_sec = $DurationSec
    flashed = (-not $NoFlash)
    reset = (-not $NoReset)
    boot_seen = $bootSeen
    task_banner_seen = $taskBannerSeen
    commands_sent = $commandsSent
    commands_passed = $commandsPassed
    commands_failed = $commandsFailed
    command_retries = $commandRetries
    health_lines = $healthLines.Count
    max_feeds = $maxFeeds
    max_stale = $maxStale
    max_rx_overflow = $maxRxOv
    max_tx_overflow = $maxTxOv
    max_rx_errors = $maxRxErr
    max_tx_errors = $maxTxErr
    max_tx_recovers = $maxTxRecover
    max_line_drop = $maxLineDrop
    max_cmd_drop = $maxCmdDrop
    fault_lines = $faultLines.Count
    error_lines = $errorLines.Count
    command_failures = if ($commandFailures.Count -gt 0) { ($commandFailures -join ';') } else { '' }
    log = $logPath
}

$summary | Export-Csv -Path $summaryCsv -NoTypeInformation -Encoding UTF8
$summary | ConvertTo-Json | Set-Content -Path $summaryJson -Encoding UTF8

Write-Host "log:      $logPath"
Write-Host "summary:  $summaryCsv"
Write-Host "summaryj: $summaryJson"
$summary
