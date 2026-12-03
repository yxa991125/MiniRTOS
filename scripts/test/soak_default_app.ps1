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
    [ValidateRange(-1,100)][int]$RetryLimit = -1,
    [string]$RunId,
    [switch]$NoFlash,
    [switch]$NoReset,
    [ValidateSet('app','protected-app','protected-reference','protected-reference-timing')][string]$Mode = 'app',
    [string]$BuildMeta,
    [switch]$FullHealth,
    [switch]$TimingPressure,
    [switch]$TimingCtsLogSaturation,
    [string]$TimingCtsGate,
    [string]$TimingCtsToken,
    [switch]$ReferencePressure,
    [switch]$CaptureSerialBytes,
    [switch]$DebugBackpressureStimulus,
    [string]$DebugBackpressureGate,
    [string]$DebugBackpressureToken,
    [switch]$DebugTxPause,
    [string]$TxPauseGate,
    [string]$TxPauseToken,
    [switch]$CtsLogSaturation,
    [string]$CtsGate,
    [string]$CtsToken
)

$ErrorActionPreference = "Stop"

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = Split-Path -Parent (Split-Path -Parent $scriptDir)
$protocolMode = if ($Mode -eq 'protected-reference-timing') { 'protected-reference' } else { $Mode }
$protectedMode = $Mode -in @('protected-app','protected-reference','protected-reference-timing')
if ([bool]$TimingCtsLogSaturation -ne [bool]$TimingCtsGate -or
    [bool]$TimingCtsLogSaturation -ne [bool]$TimingCtsToken -or
    ($TimingCtsLogSaturation -and (!$TimingPressure -or $Mode -ne 'protected-reference-timing' -or
     $ReferencePressure -or $CtsLogSaturation -or $DebugTxPause -or $DebugBackpressureStimulus -or
     $CaptureSerialBytes -or $DurationSec -ne 60 -or $TimingCtsToken -cnotmatch '^[0-9a-f]{32}$'))) {
    throw 'APP_PRESSURE_CONFIG: TimingCtsLogSaturation requires its exclusive timing-pressure gate and token'
}
if ([bool]$CtsLogSaturation -ne [bool]$CtsGate -or [bool]$CtsLogSaturation -ne [bool]$CtsToken -or
    ($CtsLogSaturation -and (!$ReferencePressure -or $DebugTxPause -or $DebugBackpressureStimulus -or
     $DurationSec -ne 60 -or $CtsToken -cnotmatch '^[0-9a-f]{32}$'))) {
    throw 'APP_PRESSURE_CONFIG: CtsLogSaturation requires owned gate/token and ordinary 60-second ReferencePressure only'
}
if ([bool]$DebugTxPause -ne [bool]$TxPauseGate -or [bool]$DebugTxPause -ne [bool]$TxPauseToken -or
    ($DebugTxPause -and ($DebugBackpressureStimulus -or !$ReferencePressure -or $DurationSec -ne 60 -or
     $TxPauseToken -cnotmatch '^[0-9a-f]{32}$'))) {
    throw 'APP_PRESSURE_CONFIG: DebugTxPause requires its gate/token and ordinary 60-second ReferencePressure without the old stimulus'
}
if ($DebugBackpressureStimulus) {
    throw 'APP_PRESSURE_CONFIG: DebugBackpressureStimulus is suspended: the 512-byte lossless burst has no admission proof for the F411 256-byte RX ring'
}
if ([bool]$DebugBackpressureStimulus -ne [bool]$DebugBackpressureGate -or
    [bool]$DebugBackpressureStimulus -ne [bool]$DebugBackpressureToken -or
    ($DebugBackpressureStimulus -and $DebugBackpressureToken -cnotmatch '^[0-9a-f]{32}$')) {
    throw 'APP_PRESSURE_CONFIG: Debug stimulus, arm gate and token are required together'
}
if ($DebugBackpressureStimulus -and (!$ReferencePressure -or $DurationSec -ne 60)) {
    throw 'APP_PRESSURE_CONFIG: DebugBackpressureStimulus requires the ordinary 60-second ReferencePressure load'
}
if ($ReferencePressure -and
    ($TimingPressure -or $Mode -ne 'protected-reference' -or !$NoFlash -or !$NoReset -or !$FullHealth -or
     $DurationSec -lt 60 -or $PauseMs -ne 100 -or $StatEvery -ne 1 -or $ReadSliceMs -ne 1800 -or
     $RetryLimit -ne 0 -or $Baud -ne 115200)) {
    throw 'APP_PRESSURE_CONFIG: ReferencePressure requires ordinary protected-reference, NoFlash/NoReset/FullHealth, DurationSec >= 60 and fixed 115200/100/1/1800/0 parameters'
}
$pressureEnabled = $TimingPressure -or $ReferencePressure
if($CaptureSerialBytes -and (!$ReferencePressure -or $DurationSec -ne 60 -or $CtsLogSaturation -or $DebugTxPause -or $DebugBackpressureStimulus)) {
    throw 'APP_SERIAL_BYTES: Explicit ordinary 60-second ReferencePressure only'
}
if ($TimingPressure -and $Mode -ne 'protected-reference-timing') { throw 'APP_IMAGE_PREFLIGHT: TimingPressure requires explicit timing mode' }
if ($Mode -eq 'protected-reference-timing' -and
    (!$NoFlash -or !$NoReset -or !$FullHealth -or $DurationSec -ne 60 -or $PauseMs -ne 100 -or
     $StatEvery -ne 1 -or $ReadSliceMs -ne 1800 -or $RetryLimit -ne 0 -or $Baud -ne 115200)) {
    throw 'APP_IMAGE_PREFLIGHT: Timing load requires NoFlash/NoReset/FullHealth and the frozen normal-load parameters'
}
. (Join-Path (Join-Path (Split-Path -Parent $scriptDir) 'lib') "board_profiles.ps1")
. (Join-Path (Join-Path (Split-Path -Parent $scriptDir) 'lib') 'app_test_image.ps1')
. (Join-Path (Join-Path (Split-Path -Parent $scriptDir) 'lib') 'app_serial.ps1')
. (Join-Path (Join-Path (Split-Path -Parent $scriptDir) 'lib') 'app_health.ps1')
. (Join-Path (Join-Path (Split-Path -Parent $scriptDir) 'lib') 'app_pressure.ps1')
$script:WireLog=$null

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
$imageSelection = Open-AppTestImage -BoardConfig $boardConfig -Mode $Mode -BuildMeta $BuildMeta -Image $Binary -RepoRoot $repoRoot -WillFlash (!$NoFlash) -Chip $Chip
try {
if ($TimingCtsLogSaturation -and ($imageSelection.Provenance.profile -cne 'release' -or
    $imageSelection.Provenance.firmware_sha256 -cnotin @(
        '39FBFD003461936A15B123B401E0A8C7E120E5277E44C8B766A34A05D664491E',
        '11B8353D999BCD42BB4F80B31868F55D39057121F92D400607C8D31A026F61C5',
        'FE45FE19E23F9EF962E53F6028B0DB9C295AC624974F7D342CE0043847094C3E',
        'A71087A368F8D4726F67D80E36ECBBB24A35D1ED2AB6C26CA47392D31386796F',
        '0F14A29F947A98B928C88DA33AE3BF1A8631C541F5BB6CFB204F6ECCB9354FD0',
        'F20F66ED177E066EBC03543A5D55B282C6461D7E7E862E3A3E57D7CE6DD165C5',
        '0D0FE4E3E29BD412FE2922C3960365B1E6AB90F6004BEFBA976C7E4C48815886',
        '6AAA45F0DB7A32132D54EBEA360B7A794FF34062A606758CCE473E548E2ACF77',
        'CD52CC5277AEE25647634F1923460095348158CEEFAD66A82C4DF2EE11180CAB',
        '71F52ACA178E8FF3D1E3480F45883C3FC7F00E13CB60D8C52BC71CF3A4647E4E'))) {
    throw 'APP_PRESSURE_CONFIG: TimingCtsLogSaturation requires an exact admitted measurement Release (including serial-window CD52CC52)'
}
if($CaptureSerialBytes -and $imageSelection.Provenance.firmware_sha256 -cne 'B8F1AF5877A9A28554DBFCB6973834365ADE260EED28AD10E5696B803EE6AE69') {
    throw 'APP_SERIAL_BYTES: Exact current B8F ordinary image required'
}
if ($CtsLogSaturation -and ($imageSelection.Provenance.profile -cne 'release' -or
    $imageSelection.Provenance.firmware_sha256 -cnotin @(
        '43E00BF47343C68BD7D28A03CD3D5F05D4FCEF720B29F7790AE436EFF36E4159',
        'B8F1AF5877A9A28554DBFCB6973834365ADE260EED28AD10E5696B803EE6AE69',
        'D45996856220F592C9F8D5F23347A55F25679712F56C5CBB3EED9F4256621303'))) {
    throw 'APP_PRESSURE_CONFIG: CtsLogSaturation requires an exact bound ordinary Release receipt'
}
if ($DebugBackpressureStimulus -and $imageSelection.Provenance.profile -cne 'debug') {
    throw 'APP_PRESSURE_CONFIG: DebugBackpressureStimulus requires an explicit Debug receipt'
}
if ($DebugTxPause -and ($imageSelection.Provenance.profile -cne 'debug' -or
    $imageSelection.Provenance.firmware_sha256 -cnotin @(
        '569F04B67AEA644C69D243136AFD3BBD3F4CB1D55368B69D747BF1F978DB5D3C',
        'D9A7E8AF1ECE61F555891CB754C600B34269CC034A1D4AFD7A6D58B6311599C9',
        'B50F1EC84D423393E7B044D9832380C8B8B16FB82F412CBDB35BDC7C7E088FD7',
        '86B32458DFAA5D0CB92004072D02A98FFA2A967C9B8419EA81506F3403F5FF4B',
        '033EAEDDF78CF0F3C78C6DF137E6C45EB022CC506D11FE338B8A02A3F46AF880',
        '65E128416E2E74D0697BE29AE1B7B70B2E80F800780752A8F202A6A41C94DC15',
        '886BE69858186D6D15AA348EF1134C1007B808591D04A7585B0FC200364A1906'))) {
    throw 'APP_PRESSURE_CONFIG: DebugTxPause requires the current explicitly bound Debug receipt'
}
if ($FullHealth -and (!$protectedMode -or $StatEvery -le 0 -or $DurationSec -lt 15)) {
    throw 'APP_IMAGE_PREFLIGHT: FullHealth requires protected-app or protected-reference, STAT enabled and DurationSec at least 15'
}
$script:HealthSession=$null
$script:HealthClock=$null
$script:HealthCompleted=$false
$script:PressureState=$null
$script:DebugStimulus=$null
$script:TxPauseGateReceipt=$null
$script:CtsGateReceipt=$null
$script:StartupObservation=if($protectedMode){New-AppSerialStartup -Mode $protocolMode}else{$null}
if ($RetryLimit -lt 0) { $RetryLimit = if ($protectedMode) { 0 } else { 2 } }
if ($protectedMode -and $RetryLimit -ne 0) {
    throw "APP_IMAGE_PREFLIGHT: $Mode requires RetryLimit 0; uncertain side effects must not be replayed"
}
if ([string]::IsNullOrWhiteSpace($OutputRoot)) {
    $OutputRoot = Join-Path $repoRoot "runs/soak"
}

$timestamp = if ($RunId) { $RunId } else { (Get-Date -Format "yyyyMMdd_HHmmss") + '_' + [guid]::NewGuid().ToString('N').Substring(0,6) }
$outputDir = Join-Path $OutputRoot $timestamp
New-Item -ItemType Directory -Force -Path $outputDir | Out-Null
$toolSources=@(
    (Join-Path $repoRoot 'scripts/lib/app_serial.ps1'),(Join-Path $repoRoot 'scripts/lib/app_health.ps1'),
    (Join-Path $repoRoot 'scripts/lib/app_pressure.ps1'),
    (Join-Path $repoRoot 'scripts/lib/bridge_protocol.ps1'))
if($CaptureSerialBytes){$toolSources+=Join-Path $repoRoot 'scripts/lib/app_serial_bytes.cs'}
Save-AppTestImage -Selection $imageSelection -OutputDir $outputDir -EntryScript $MyInvocation.MyCommand.Path -AdditionalSources $toolSources
$Binary = $imageSelection.Image
$script:WireLog = Join-Path $outputDir 'serial.jsonl'
Open-AppSerialLog $script:WireLog
$logPath = Join-Path $outputDir "session.log"
$summaryCsv = Join-Path $outputDir "summary.csv"
$summaryJson = Join-Path $outputDir "summary.json"

$logLines = New-Object System.Collections.Generic.List[string]
$commandFailures = New-Object System.Collections.Generic.List[string]
$logWriter = $null
$flashCompleted = $false
$resetCompleted = $false
$meta = [ordered]@{
    mode = $Mode.ToLowerInvariant(); board = $boardConfig.name; port = $Port
    flash_requested = !$NoFlash; reset_requested = !$NoReset
    image_preflight = $imageSelection.Provenance; status = 'incomplete'
    startup_observation = $script:StartupObservation
    timing_load = $(if($pressureEnabled){'pressure'}else{'normal'})
    reference_pressure_requested = [bool]$ReferencePressure
    debug_backpressure_stimulus_requested = [bool]$DebugBackpressureStimulus
    debug_tx_pause_requested = [bool]$DebugTxPause
    cts_log_saturation_requested = [bool]$CtsLogSaturation
    timing_cts_log_saturation_requested = [bool]$TimingCtsLogSaturation
    duration_sec = $DurationSec
    serial_byte_diagnostic = [bool]$CaptureSerialBytes
    full_health_requested = [bool]$FullHealth; health_warmup_ms = $(if($FullHealth){15000}else{0})
}
$meta | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $outputDir 'soak_meta.json') -Encoding UTF8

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
    return (Convert-AppSerialLine -Line $RawLine -Mode $protocolMode -Style soak)
}

function Receive-SoakHealth([string]$Line,[long]$NowMs) {
    if($script:PressureState){return Receive-AppPressureLine $script:PressureState $Line $NowMs}
    return Receive-AppHealthLine $script:HealthSession $Line $NowMs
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
            $raw=Read-AppSerialLine -Serial $Serial -Path $script:WireLog
            $line=if($script:StartupObservation -and !$script:StartupObservation.Closed){Receive-AppSerialStartupLine $script:StartupObservation $raw $script:WireLog}else{Normalize-Line -RawLine $raw}
            if ([string]::IsNullOrWhiteSpace($line)) {
                continue
            }
            $items.Add($line) | Out-Null
            Add-LogLine $line
            if($script:HealthSession) {
                $kind=Receive-SoakHealth $line $script:HealthClock.ElapsedMilliseconds
                Assert-AppHealth ($kind -ne 'basic-reply') 'Unsolicited basic reply'
            }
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

    if($script:HealthSession) {
        $until=$script:HealthClock.ElapsedMilliseconds+$TimeoutMs
        if($Command -ceq 'STAT'){Start-AppHealthStat $script:HealthSession $script:HealthClock.ElapsedMilliseconds $TimeoutMs}
        Write-AppSerialCommand -Serial $Serial -Path $script:WireLog -Command $Command -Mode $protocolMode
        while($script:HealthClock.ElapsedMilliseconds -lt $until) {
            try {$raw=Read-AppSerialLine -Serial $Serial -Path $script:WireLog}
            catch [System.TimeoutException] {
                Assert-AppHealthTime $script:HealthSession $script:HealthClock.ElapsedMilliseconds
                continue
            }
            Assert-AppHealth ($script:HealthClock.ElapsedMilliseconds -lt $until) 'Command reply reached deadline'
            $line=Normalize-Line $raw;Add-LogLine $line
            $kind=Receive-SoakHealth $line $script:HealthClock.ElapsedMilliseconds
            if($kind -eq 'stat-complete' -or ($Command -cne 'STAT' -and $kind -eq 'basic-reply' -and (Test-AppSerialReply $Command $line))) {
                if($kind -eq 'stat-complete'){
                    $script:HealthSession.LastFrame|ConvertTo-Json -Depth 8 -Compress|Add-Content -LiteralPath (Join-Path $outputDir 'stat_frames.jsonl') -Encoding UTF8
                }
                return [pscustomobject]@{matched=$true;retryable=$false;reason=''}
            }
            Assert-AppHealth ($kind -ne 'basic-reply') 'Unexpected command reply'
        }
        throw 'APP_HEALTH: Command/complete STAT timeout; no replay'
    }
    Write-AppSerialCommand -Serial $Serial -Path $script:WireLog -Command $Command -Mode $protocolMode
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
            $line = Normalize-Line -RawLine (Read-AppSerialLine -Serial $Serial -Path $script:WireLog)
            if ([string]::IsNullOrWhiteSpace($line)) {
                continue
            }
            Add-LogLine $line
            $replyMatched=if($protectedMode){Test-AppSerialReply -Command $Command -Line $line}else{$line -match $ExpectPattern}
            if ($replyMatched) {
                $matched = $true
                if ($QuietAfterMatchMs -gt 0) {
                    $quietUntil = (Get-Date).AddMilliseconds($QuietAfterMatchMs)
                }
            } elseif ($line -match '^ERR ') {
                if ($protectedMode) { throw "APP_SERIAL_PROTOCOL: $line; no command replay" }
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
    if ($protectedMode -and !$matched) { throw 'APP_SERIAL_PROTOCOL: Reply timeout; stop before another command' }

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
        if ($protectedMode) {
            $flashArgs = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File',
                (Join-Path $repoRoot 'scripts/build/flash_board.ps1'),
                '-Board', $boardConfig.name, '-Image', $Binary, '-Speed', $Speed)
            if ($Probe) { $flashArgs += @('-Probe', $Probe) }
            Add-LogLine ('[flash] powershell ' + ($flashArgs -join ' '))
            & powershell @flashArgs
            if ($LASTEXITCODE -ne 0) { throw 'Protected APP flash failed' }
        } else {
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
        Add-LogLine ('[flash] probe-rs ' + ($downloadArgs -join ' '))
        & probe-rs $downloadArgs
        if ($LASTEXITCODE -ne 0) {
            throw "probe-rs download failed"
        }
        }
        $flashCompleted = $true
    }

    $serial = New-Object System.IO.Ports.SerialPort $Port, $Baud, "None", 8, "One"
    $serial.NewLine = "`n"
    $serial.ReadTimeout = 200
    if($pressureEnabled){$serial.ReadTimeout=50;$serial.WriteTimeout=3000}
    $serial.DtrEnable = $effectiveDtrEnable
    $serial.RtsEnable = $effectiveRtsEnable
    if ($protectedMode) { $serial.Encoding = [Text.Encoding]::GetEncoding(28591) }
    $serial.Open()
    if($CaptureSerialBytes){Open-AppSerialByteCapture $serial $script:WireLog}
    if(!$protectedMode) {
        $serial.DiscardInBuffer()
        $serial.DiscardOutBuffer()
    }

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
        Add-LogLine ('[reset] probe-rs ' + ($resetArgs -join ' '))
        & probe-rs $resetArgs
        if ($LASTEXITCODE -ne 0) {
            throw "probe-rs reset failed"
        }
        $resetCompleted = $true

        Start-Sleep -Milliseconds $ResetDelayMs
    }

    $bootLines = Read-Lines -Serial $serial -WindowMs 2500

    $bootSeen = @($bootLines | Where-Object { $_ -match 'boot ok \(' }).Count -gt 0
    $taskBannerSeen = @($bootLines | Where-Object { $_ -match 'app tasks created:' }).Count -gt 0

    $syncOk = $false
    $admission=if($script:StartupObservation){Start-AppSerialAdmission $script:StartupObservation -Serial $serial -Path $script:WireLog}else{$null}
    for ($i = 0; $i -lt 6 -and -not $syncOk; $i++) {
        $syncCommand=if($admission){$admission}else{'PING'}
        $syncResult = Invoke-CommandAndAwait -Serial $serial -Command $syncCommand -ExpectPattern '^PONG$' -TimeoutMs 1500 -QuietAfterMatchMs 120
        $syncOk = [bool]$syncResult.matched
        if (-not $syncOk) {
            Add-LogLine ("soak_sync_retry attempt={0} reason={1}" -f ($i + 1), $syncResult.reason)
            Start-Sleep -Milliseconds 200
        }
    }
    if (-not $syncOk) {
        throw "failed to synchronize command channel (PING/PONG timeout)"
    }
    if($script:StartupObservation){$script:StartupObservation.ChannelSynchronized=$true}
    if($FullHealth) {
        $null=Read-Lines -Serial $serial -WindowMs 15000
        $script:HealthSession=New-AppHealthSession -Mode $protocolMode
        $script:HealthClock=[Diagnostics.Stopwatch]::StartNew()
        if($pressureEnabled){$script:PressureState=New-AppPressureState $script:HealthSession}
    }

    $commandsSent = 0
    $commandsPassed = 0
    $commandsFailed = 0
    $commandRetries = 0
    $deadline = (Get-Date).AddSeconds($DurationSec)
    $planIndex = 0
    $commandsSinceStat = 0

    while ($(if($FullHealth){$script:HealthClock.ElapsedMilliseconds -lt [long]$DurationSec*1000}else{(Get-Date) -lt $deadline})) {
        if($pressureEnabled) {
            if($TimingCtsLogSaturation -and $script:PressureState.Bursts -eq 1 -and $null -eq $script:CtsGateReceipt) {
                $script:CtsGateReceipt=Wait-AppCtsRelease -State $script:PressureState -Clock $script:HealthClock `
                    -Serial $serial -WireLog $script:WireLog -GatePath $TimingCtsGate -GateToken $TimingCtsToken `
                    -LogWriter $script:logWriter -LogLines $script:logLines -RunningTiming
                $script:CtsGateReceipt | ConvertTo-Json -Depth 5 | Set-Content -Encoding UTF8 -LiteralPath (Join-Path $outputDir 'timing-cts-phase.json')
            }
            if($CtsLogSaturation -and $script:PressureState.Bursts -eq 1 -and $null -eq $script:CtsGateReceipt) {
                $script:CtsGateReceipt=Wait-AppCtsRelease -State $script:PressureState -Clock $script:HealthClock `
                    -Serial $serial -WireLog $script:WireLog -GatePath $CtsGate -GateToken $CtsToken `
                    -LogWriter $script:logWriter -LogLines $script:logLines
                $script:CtsGateReceipt | ConvertTo-Json -Depth 5 | Set-Content -Encoding UTF8 -LiteralPath (Join-Path $outputDir 'cts-phase.json')
            }
            if($DebugTxPause -and $script:PressureState.Bursts -eq 1 -and $null -eq $script:TxPauseGateReceipt) {
                $script:TxPauseGateReceipt=Wait-AppTxPauseGate -State $script:PressureState -Clock $script:HealthClock -GatePath $TxPauseGate -GateToken $TxPauseToken
                $script:TxPauseGateReceipt | ConvertTo-Json -Depth 5 | Set-Content -Encoding UTF8 -LiteralPath (Join-Path $outputDir 'debug-tx-pause.json')
            }
            if($DebugBackpressureStimulus -and $script:PressureState.Bursts -eq 1 -and $null -eq $script:DebugStimulus) {
                $script:DebugStimulus=Invoke-AppDebugBackpressureStimulus -State $script:PressureState -Serial $serial -Clock $script:HealthClock `
                    -WireLog $script:WireLog -GatePath $DebugBackpressureGate -GateToken $DebugBackpressureToken -LogWriter $script:logWriter -LogLines $script:logLines
                $script:DebugStimulus | ConvertTo-Json -Depth 5 | Set-Content -Encoding UTF8 -LiteralPath (Join-Path $outputDir 'debug-backpressure-stimulus.json')
            }
            $commandsSent+=4
            $burst=Invoke-AppPressureBurst -State $script:PressureState -Serial $serial -Clock $script:HealthClock -WireLog $script:WireLog `
                -FrameLog (Join-Path $outputDir 'stat_frames.jsonl') -BurstLog (Join-Path $outputDir 'pressure_bursts.jsonl') `
                -LogWriter $script:logWriter -LogLines $script:logLines
            $commandsPassed+=4
            Add-LogLine ('pressure_burst index='+$burst.index+' frames='+$burst.frames)
            $null=Read-Lines -Serial $serial -WindowMs 100
            continue
        }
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
    if($FullHealth) {
        Complete-AppHealthSession $script:HealthSession $script:HealthClock.ElapsedMilliseconds ([long]$DurationSec*1000)
        $script:HealthCompleted=$true
    }
}
catch {
    if($script:HealthSession){$script:HealthSession.Failure=$_.Exception.Message}
    throw
}
finally {
    if($FullHealth -and $script:HealthSession) {
        [ordered]@{mode=$Mode;timing_load=$(if($pressureEnabled){'pressure'}else{'normal'});completed=$script:HealthCompleted;full_stat_observation_passed=$script:HealthCompleted;
            reference_pressure_requested=[bool]$ReferencePressure;
            failure=$script:HealthSession.Failure;observed_ms=$script:HealthClock.ElapsedMilliseconds;
            stat_frames=$script:HealthSession.Frames;periodic_records=$script:HealthSession.Periodic;sample_records=$script:HealthSession.Samples;
            roles=$script:HealthSession.Roles;min_cached_free_words=$script:HealthSession.MinFree;last_tasks=$script:HealthSession.LastTasks;
            first_stat=$script:HealthSession.FirstStat;last_stat=$script:HealthSession.LastStat;
            first_health=$script:HealthSession.FirstHealth;last_health=$script:HealthSession.LastHealth;last_sample=$script:HealthSession.Sample;
            runtime_image_attested=$false;isolation_verified=$false;resource_budget_verified=$false;timing_verified=$false;
            full_watchdog_acceptance=$false;one_hour_accepted=$false} | ConvertTo-Json -Depth 9 |
            Set-Content -LiteralPath (Join-Path $outputDir 'health_summary.json') -Encoding UTF8
    }
    if($script:PressureState) {
        [ordered]@{class='pressure';bursts=$script:PressureState.Bursts;remaining=$script:PressureState.Remaining;
            failure=$script:PressureState.Failure;first_log_drops=$script:PressureState.FirstLogDrops;last_log_drops=$script:PressureState.LastLogDrops;
            diagnostic_drop_delta=$script:PressureState.LogDropDelta;command_queue_peak=$script:PressureState.CommandQueuePeak;
            tx_pending_peak=$script:PressureState.TxPendingPeak;full_goal_complete=$false} | ConvertTo-Json -Depth 5 |
            Set-Content -LiteralPath (Join-Path $outputDir 'pressure_summary.json') -Encoding UTF8
    }
    if($CaptureSerialBytes){Close-AppSerialByteCapture $serial (Join-Path $outputDir 'byte-capture.json')}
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

$maxFeeds = $null
$maxStale = $null
$maxRxOv = $null
$maxTxOv = $null
$maxRxErr = $null
$maxTxErr = $null
$maxTxRecover = $null
$maxLineDrop = $null
$maxCmdDrop = $null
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
    mode = $Mode.ToLowerInvariant()
    timing_load = $(if($pressureEnabled){'pressure'}else{'normal'})
    reference_pressure_requested = [bool]$ReferencePressure
    debug_backpressure_stimulus_requested = [bool]$DebugBackpressureStimulus
    debug_tx_pause_requested = [bool]$DebugTxPause
    cts_log_saturation_requested = [bool]$CtsLogSaturation
    timing_cts_log_saturation_requested = [bool]$TimingCtsLogSaturation
    stimulus_commands_sent = $(if($DebugBackpressureStimulus){256}else{0})
    stimulus_commands_passed = $(if($script:DebugStimulus){$script:DebugStimulus.expected_error_replies}else{0})
    expected_stimulus_error_lines = $(if($script:DebugStimulus){$script:DebugStimulus.expected_error_replies}else{0})
    commands_sent_including_stimulus = $commandsSent+$(if($DebugBackpressureStimulus){256}else{0})
    firmware_sha256 = $imageSelection.Provenance.firmware_sha256
    protocol_passed = (!$CaptureSerialBytes -and $commandsSent -gt 0 -and $commandsFailed -eq 0)
    diagnostic_protocol_observed = ($CaptureSerialBytes -and $commandsSent -gt 0 -and $commandsFailed -eq 0 -and $script:HealthCompleted)
    runtime_image_attested = $false
    isolation_verified = $false
    resource_budget_verified = $false
    timing_verified = $false
    full_health_requested = [bool]$FullHealth
    full_stat_observation_passed = $script:HealthCompleted
    chip = $Chip
    probe = if ($Probe) { $Probe } else { '' }
    port = $Port
    serial_dtr_enable = $effectiveDtrEnable
    serial_rts_enable = $effectiveRtsEnable
    duration_sec = $DurationSec
    serial_byte_diagnostic = [bool]$CaptureSerialBytes
    flashed = $flashCompleted
    reset = $resetCompleted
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
$meta.status = 'protocol-completed'
$meta | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $outputDir 'soak_meta.json') -Encoding UTF8

Write-Host "log:      $logPath"
Write-Host "summary:  $summaryCsv"
Write-Host "summaryj: $summaryJson"
$summary
if ($commandsSent -eq 0 -or $commandsFailed -gt 0 -or $faultLines.Count -gt 0) {
    throw "APP soak protocol/fault checks failed; see $outputDir"
}
} finally {
    try {Close-AppSerialLog $script:WireLog} finally {Close-AppTestImage $imageSelection}
}
