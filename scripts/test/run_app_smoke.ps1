param(
    [Parameter(Mandatory = $true)]
    [string]$Board,
    [Parameter(Mandatory = $true)]
    [string]$Port,
    [int]$BaudRate = 0,
    [int]$ReadTimeoutMs = 0,
    [int]$StartupWindowMs = 0,
    [ValidateRange(0, 50000)][int]$ProbeSpeed = 100,
    [string]$Probe,
    [switch]$RequireBootBanner,
    [switch]$ResetBeforeCapture,
    [switch]$StartupByteDiagnostic,
    [switch]$Flash,
    [string]$Image,
    [ValidateSet('app','protected-app','protected-reference','protected-reference-rx-latency','protected-reference-timing')][string]$Mode = 'app',
    [string]$BuildMeta,
    [switch]$FramingValidation,
    [switch]$MaxLineValidation,
    [switch]$ControlPinValidation,
    [switch]$ControlPausedFlash,
    [switch]$ControlEndpointsOnly,
    [string]$ControlOpenOcd,
    [string]$ControlOpenOcdScripts,
    [string]$ControlPython,
    [ValidatePattern('^[0-9a-f]{6}$')][string]$FramingNonce,
    [string]$TimingOutputDir
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$ProtocolMode = if ($Mode -in @('protected-reference-rx-latency','protected-reference-timing')) { 'protected-reference' } else { $Mode }
if($ControlPinValidation) {
    if($ControlEndpointsOnly -and !$ControlPausedFlash){throw 'CONTROL_PINS: Remaining endpoints require ControlPausedFlash'}
    if($Board -cne 'f411-nucleo' -or $Mode -cne 'protected-reference' -or $Port -cne 'COM6' -or
       $Probe -cne '0483:374b:02290191523200213638414B' -or !$BuildMeta -or $Image -or
       !$ControlOpenOcd -or !$ControlOpenOcdScripts -or !$ControlPython -or $Flash -or $ResetBeforeCapture -or
       $RequireBootBanner -or $StartupByteDiagnostic -or $FramingValidation -or $MaxLineValidation -or
       $FramingNonce -or $TimingOutputDir -or $BaudRate -notin @(0,115200) -or $ReadTimeoutMs -notin @(0,3000)) {
        throw 'CONTROL_PINS: Explicit D459 normal warm configuration and tools required'
    }
} elseif($ControlEndpointsOnly -or $ControlPausedFlash -or $ControlOpenOcd -or $ControlOpenOcdScripts -or $ControlPython) {throw 'CONTROL_PINS: Options require ControlPinValidation'}
if ($StartupByteDiagnostic -and ($Board -cne 'f411-nucleo' -or $Mode -cne 'protected-reference' -or
    !$ResetBeforeCapture -or !$RequireBootBanner -or $Flash -or !$BuildMeta -or $Image -or
    $FramingValidation -or $MaxLineValidation -or $FramingNonce -or $TimingOutputDir -or
    $Port -cne 'COM6' -or $Probe -cne '0483:374b:02290191523200213638414B' -or
    $BaudRate -notin @(0,115200) -or $ReadTimeoutMs -notin @(0,3000) -or $StartupWindowMs -notin @(0,2500))) {
    throw 'APP_STARTUP_BYTES: Exact D459 strict reset diagnostic selectors required; no flash or mixed modes'
}
if ($MaxLineValidation -and ($FramingValidation -or $Mode -notin @('protected-app','protected-reference'))) {
    throw 'APP_MAXLINE: MaxLineValidation requires ordinary protected-app/reference and cannot be combined with FramingValidation'
}
if ($FramingValidation -and $Mode -notin @('protected-app','protected-reference','protected-reference-timing')) {
    throw 'APP_FRAMING: FramingValidation requires protected-app or protected-reference mode'
}

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = Split-Path -Parent (Split-Path -Parent $scriptDir)
if ($Mode -eq 'protected-reference-timing') {
    if ($Flash -or $ResetBeforeCapture -or $RequireBootBanner -or !$FramingValidation -or !$FramingNonce -or
        !$TimingOutputDir -or $FramingNonce -cnotmatch '^[0-9a-f]{6}$' -or
        $BaudRate -ne 115200 -or $ReadTimeoutMs -ne 3000 -or $StartupWindowMs -ne 2500) {
        throw 'APP_FRAMING: Timing errors load requires fixed parameters, nonce/output and no flash/reset/banner requirement'
    }
    $TimingOutputDir = [IO.Path]::GetFullPath($TimingOutputDir)
    $runsPrefix = [IO.Path]::GetFullPath((Join-Path $repoRoot 'runs')) + [IO.Path]::DirectorySeparatorChar
    if (!$TimingOutputDir.StartsWith($runsPrefix,[StringComparison]::OrdinalIgnoreCase)) {
        throw 'APP_FRAMING: Timing output must be a new directory under runs'
    }
} elseif ($TimingOutputDir) { throw 'APP_FRAMING: TimingOutputDir requires explicit timing mode' }
if ($FramingNonce -and !$FramingValidation -and !$MaxLineValidation) { throw 'APP_FRAMING: FramingNonce requires FramingValidation or MaxLineValidation' }
. (Join-Path (Join-Path (Split-Path -Parent $scriptDir) 'lib') 'board_profiles.ps1')
. (Join-Path (Join-Path (Split-Path -Parent $scriptDir) 'lib') 'app_test_image.ps1')
. (Join-Path (Join-Path (Split-Path -Parent $scriptDir) 'lib') 'app_serial.ps1')
. (Join-Path (Join-Path (Split-Path -Parent $scriptDir) 'lib') 'app_framing.ps1')
if($ControlPinValidation){. (Join-Path (Join-Path (Split-Path -Parent $scriptDir) 'lib') 'app_control_pins.ps1')}
$script:WireLog=$null

function Read-LineWithDeadline {
    param(
        [System.IO.Ports.SerialPort]$Serial,
        [datetime]$Deadline
    )

    while ([datetime]::UtcNow -lt $Deadline) {
        try {
            return (Read-AppSerialLine -Serial $Serial -Path $script:WireLog)
        } catch [System.TimeoutException] {
            continue
        }
    }

    return $null
}

function Normalize-Line {
    param([string]$Line)
    if ($null -eq $Line) {
        return $null
    }
    return (Convert-AppSerialLine -Line $Line -Mode $ProtocolMode -Style smoke)
}

function Send-ExpectLine {
    param(
        [System.IO.Ports.SerialPort]$Serial,
        [string]$Command,
        [scriptblock]$Match,
        [datetime]$Deadline,
        [string]$Label
    )

    Write-AppSerialCommand -Serial $Serial -Path $script:WireLog -Command $Command -Mode $ProtocolMode
    while ([datetime]::UtcNow -lt $Deadline) {
        $rawLine = Read-LineWithDeadline -Serial $Serial -Deadline $Deadline
        if ($null -eq $rawLine) {
            break
        }
        $line = Normalize-Line -Line $rawLine
        Add-Content -Path $script:SessionLog -Value $line
        $matched=if($ProtocolMode -in @('protected-app','protected-reference')){Test-AppSerialReply -Command $Command -Line $line}else{& $Match $line}
        if ($matched) {
            return [ordered]@{ ok = $true; line = $line; label = $Label }
        }
        if ($ProtocolMode -in @('protected-app','protected-reference') -and $line.StartsWith('ERR ')) { throw "APP_SERIAL_PROTOCOL: $line; no command replay" }
    }

    if ($ProtocolMode -in @('protected-app','protected-reference')) { throw "APP_SERIAL_PROTOCOL: $Label reply timeout; stop before another command" }
    return [ordered]@{ ok = $false; line = ''; label = $Label }
}

$boardConfig = Resolve-BoardConfig -Name $Board
$effectiveBaud = if ($BaudRate -gt 0) { $BaudRate } elseif ($boardConfig.PSObject.Properties.Name -contains 'baud') { [int]$boardConfig.baud } else { 115200 }
$effectiveReadTimeoutMs = if ($ReadTimeoutMs -gt 0) { $ReadTimeoutMs } elseif ($boardConfig.PSObject.Properties.Name -contains 'smoke_read_timeout_ms') { [int]$boardConfig.smoke_read_timeout_ms } else { 3000 }
$effectiveStartupWindowMs = if ($StartupWindowMs -gt 0) { $StartupWindowMs } elseif ($boardConfig.PSObject.Properties.Name -contains 'smoke_startup_window_ms') { [int]$boardConfig.smoke_startup_window_ms } else { 2500 }
$effectiveDtrEnable = if ($boardConfig.PSObject.Properties.Name -contains 'serial_dtr_enable') { [bool]$boardConfig.serial_dtr_enable } else { $false }
$effectiveRtsEnable = if ($boardConfig.PSObject.Properties.Name -contains 'serial_rts_enable') { [bool]$boardConfig.serial_rts_enable } else { $false }
$imageSelection = Open-AppTestImage -BoardConfig $boardConfig -Mode $Mode -BuildMeta $BuildMeta -Image $Image -RepoRoot $repoRoot -WillFlash ([bool]$Flash)
try {
if($ControlPinValidation -and $imageSelection.Provenance.firmware_sha256 -cnotin @('D45996856220F592C9F8D5F23347A55F25679712F56C5CBB3EED9F4256621303','3F158DE122D3191DA617557B756A6AF5EE2F2E6B139530F64A51ED2BA7047F92')) {
    throw 'CONTROL_PINS: Unreviewed control image'
}
if ($StartupByteDiagnostic -and $imageSelection.Provenance.firmware_sha256 -cne 'D45996856220F592C9F8D5F23347A55F25679712F56C5CBB3EED9F4256621303') {
    throw 'APP_STARTUP_BYTES: Unreviewed startup diagnostic image'
}
$timestamp = (Get-Date -Format 'yyyyMMdd_HHmmss') + '_' + [guid]::NewGuid().ToString('N').Substring(0,6)
$outDir = if ($TimingOutputDir) { $TimingOutputDir } else { Join-Path (Join-Path $repoRoot 'runs/smoke') ("{0}_{1}" -f $timestamp, $boardConfig.name) }
New-Item -ItemType Directory -Path $outDir | Out-Null
$smokeSources = @((Join-Path $repoRoot 'scripts/lib/app_serial.ps1'), (Join-Path $repoRoot 'scripts/lib/app_framing.ps1'))
if($ControlPinValidation){$smokeSources+=@((Join-Path $repoRoot 'scripts/lib/app_control_pins.ps1'),(Join-Path $repoRoot 'scripts/lib/control_pin_observation.py'))}
if ($StartupByteDiagnostic) { $smokeSources += Join-Path $repoRoot 'scripts/lib/app_serial_bytes.cs' }
Save-AppTestImage -Selection $imageSelection -OutputDir $outDir -EntryScript $MyInvocation.MyCommand.Path -AdditionalSources $smokeSources
$script:SessionLog = Join-Path $outDir 'session.log'
$script:WireLog = Join-Path $outDir 'serial.jsonl'
Open-AppSerialLog $script:WireLog
if ($Flash) {
    $imageToFlash = $imageSelection.Image
    # Keep flash and reset decoupled: open serial first, then reset, so startup banners are observable.
    $flashArgs = @(
        '-NoProfile',
        '-ExecutionPolicy', 'Bypass',
        '-File', (Join-Path $repoRoot 'scripts/build/flash_board.ps1'),
        '-Board', $boardConfig.name,
        '-Image', $imageToFlash,
        '-Speed', $ProbeSpeed
    )
    if ($Probe) {
        $flashArgs += @('-Probe', $Probe)
    }
    Add-Content -LiteralPath $script:SessionLog -Value ('[flash] powershell ' + ($flashArgs -join ' '))
    & powershell @flashArgs
    if ($LASTEXITCODE -ne 0) {
        throw 'APP smoke flash failed'
    }
}

$summaryJson = Join-Path $outDir 'summary.json'
$summaryCsv = Join-Path $outDir 'summary.csv'

$gitSha = (& git -C $repoRoot rev-parse HEAD).Trim()
$startupObservation=if($ProtocolMode -in @('protected-app','protected-reference')){New-AppSerialStartup -Mode $ProtocolMode}else{$null}
$meta = [ordered]@{
    board = $boardConfig.name
    port = $Port
    baud_rate = $effectiveBaud
    read_timeout_ms = $effectiveReadTimeoutMs
    startup_window_ms = $effectiveStartupWindowMs
    probe_speed = $ProbeSpeed
    probe_default_speed = ($ProbeSpeed -eq 0)
    probe = $Probe
    serial_dtr_enable = $effectiveDtrEnable
    serial_rts_enable = $effectiveRtsEnable
    require_boot_banner = [bool]$RequireBootBanner
    reset_before_capture = [bool]($ResetBeforeCapture -or $Flash)
    flash = [bool]$Flash
    framing_validation_requested = [bool]$FramingValidation
    max_line_validation_requested = [bool]$MaxLineValidation
    image = $imageSelection.Image
    mode = $Mode.ToLowerInvariant()
    image_preflight = $imageSelection.Provenance
    startup_observation = $startupObservation
    status = 'incomplete'
    git_sha = $gitSha
}
if ($StartupByteDiagnostic) { $meta['startup_byte_diagnostic'] = 'strict-reset-raw-bytes-v1' }
$meta | ConvertTo-Json -Depth 8 | Set-Content -Path (Join-Path $outDir 'smoke_meta.json') -Encoding UTF8

try {
    [void][System.IO.Ports.SerialPort]
} catch {
    Add-Type -AssemblyName System.IO.Ports
}
$serial = New-Object System.IO.Ports.SerialPort -ArgumentList $Port, $effectiveBaud, 'None', 8, 'One'
$serial.NewLine = "`n"
$serial.ReadTimeout = 200
$serial.WriteTimeout = $effectiveReadTimeoutMs
$serial.DtrEnable = $effectiveDtrEnable
$serial.RtsEnable = $effectiveRtsEnable
if ($ProtocolMode -in @('protected-app','protected-reference')) { $serial.Encoding = [Text.Encoding]::GetEncoding(28591) }

$bootSeen = $false
$taskBannerSeen = $false
$results = New-Object System.Collections.Generic.List[object]
$framingResult=$null
$maxLineResult=$null
$controlPinResult=$null

try {
    $serial.Open()
    if ($ResetBeforeCapture -or $Flash) {
        if($startupObservation) {
            $preResetBytes=Read-AppSerialBeforeReset -Serial $serial -Path $script:WireLog
            Add-Content -Path $script:SessionLog -Value ("[pre-reset] old_epoch_bytes="+$preResetBytes)
        }
        if ($StartupByteDiagnostic) {
            $serial.ReadTimeout = 50
            Open-AppSerialByteCapture $serial $script:WireLog
        }
        $resetArgs = @(
            'reset',
            '--chip', $boardConfig.chip,
            '--protocol', $boardConfig.probe_protocol
        )
        if ($ProbeSpeed -gt 0) { $resetArgs += @('--speed', $ProbeSpeed) }
        if ($Probe) {
            $resetArgs += @('--probe', $Probe)
        }
        Add-Content -Path $script:SessionLog -Value ("[reset] probe-rs " + ($resetArgs -join ' '))
        & probe-rs $resetArgs
        if ($LASTEXITCODE -ne 0) {
            throw 'probe reset failed before serial capture'
        }
        Start-Sleep -Milliseconds 120
    }

    $startupDeadline = [datetime]::UtcNow.AddMilliseconds($effectiveStartupWindowMs)
    while ([datetime]::UtcNow -lt $startupDeadline) {
        $rawLine = Read-LineWithDeadline -Serial $serial -Deadline $startupDeadline
        if ($null -eq $rawLine) {
            break
        }
        $line = if($startupObservation){Receive-AppSerialStartupLine -State $startupObservation -Line $rawLine -Path $script:WireLog}else{Normalize-Line -Line $rawLine}
        if($null -eq $line){continue}
        Add-Content -Path $script:SessionLog -Value $line
        if (Test-AppSerialBootBanner -Line $line -Mode $ProtocolMode) {
            $bootSeen = $true
        }
        if ($line -like '*app tasks created*') {
            $taskBannerSeen = $true
        }
    }

    if ($RequireBootBanner -and -not $bootSeen) {
        throw 'required boot banner not observed'
    }

    if($startupObservation) {
        $challenge=Start-AppSerialAdmission $startupObservation -Serial $serial -Path $script:WireLog
        $admitted=Send-ExpectLine -Serial $serial -Command $challenge -Match {param($line) $false} -Deadline ([datetime]::UtcNow.AddMilliseconds($effectiveReadTimeoutMs)) -Label 'ADMISSION'
        if(!$admitted.ok){throw 'APP_SERIAL_STARTUP: Fresh ECHO admission failed'}
        $startupObservation.ChannelSynchronized=$true
    }
    $commandDeadline = [datetime]::UtcNow.AddMilliseconds($effectiveReadTimeoutMs)
    $results.Add((Send-ExpectLine -Serial $serial -Command 'PING' -Match { param($line) $line -eq 'PONG' } -Deadline $commandDeadline -Label 'PING'))
    $commandDeadline = [datetime]::UtcNow.AddMilliseconds($effectiveReadTimeoutMs)
    $results.Add((Send-ExpectLine -Serial $serial -Command 'ECHO smoke' -Match { param($line) $line -eq 'smoke' } -Deadline $commandDeadline -Label 'ECHO'))
    $commandDeadline = [datetime]::UtcNow.AddMilliseconds($effectiveReadTimeoutMs)
    $results.Add((Send-ExpectLine -Serial $serial -Command 'LED TOGGLE' -Match { param($line) $line -eq 'OK' -or $line -eq 'ERR led_unavailable' } -Deadline $commandDeadline -Label 'LED'))
    $commandDeadline = [datetime]::UtcNow.AddMilliseconds($effectiveReadTimeoutMs)
    $results.Add((Send-ExpectLine -Serial $serial -Command 'PWM 50' -Match { param($line) $line -eq 'OK' -or $line -eq 'ERR pwm_unavailable' } -Deadline $commandDeadline -Label 'PWM'))
    if($ControlPinValidation) {
        $controlPinResult=Invoke-AppControlPinValidation -Serial $serial -OutputDir $outDir -WireLog $script:WireLog `
            -BuildMeta $BuildMeta -ExpectedFirmwareSha256 $imageSelection.Provenance.firmware_sha256 -OpenOcd $ControlOpenOcd -OpenOcdScripts $ControlOpenOcdScripts `
            -Python $ControlPython -Probe $Probe -Port $Port -PausedFlash:$ControlPausedFlash -EndpointsOnly:$ControlEndpointsOnly
    }
    if ($FramingValidation -or $MaxLineValidation) {
        $framingArgs = @{}
        if ($FramingNonce) { $framingArgs.Nonce = $FramingNonce }
        if ($MaxLineValidation) {
            $maxLineResult=Invoke-AppFramingValidation -Serial $serial -OutputDir $outDir -WireLog $script:WireLog -Mode $ProtocolMode -MaxLegalOnly @framingArgs
        } else {
            $framingResult=Invoke-AppFramingValidation -Serial $serial -OutputDir $outDir -WireLog $script:WireLog -Mode $ProtocolMode @framingArgs
        }
    }
    $commandDeadline = [datetime]::UtcNow.AddMilliseconds($effectiveReadTimeoutMs)
    $results.Add((Send-ExpectLine -Serial $serial -Command 'STAT' -Match { param($line) $line -like 'STAT *' } -Deadline $commandDeadline -Label 'STAT'))
}
finally {
    try {
        if ($StartupByteDiagnostic) { Close-AppSerialByteCapture $serial (Join-Path $outDir 'startup-byte-summary.json') }
    } finally {
        if ($serial.IsOpen) { $serial.Close() }
        $serial.Dispose()
    }
}

$passed = @($results | Where-Object { $_.ok }).Count
$summary = [ordered]@{
    board = $boardConfig.name
    mode = $Mode.ToLowerInvariant()
    firmware_sha256 = $imageSelection.Provenance.firmware_sha256
    protocol_passed = ($results.Count -eq 5 -and $passed -eq 5 -and (!$FramingValidation -or ($null -ne $framingResult -and $framingResult.passed)) -and
        (!$MaxLineValidation -or ($null -ne $maxLineResult -and $maxLineResult.passed)) -and
        (!$ControlPinValidation -or ($null -ne $controlPinResult -and $controlPinResult.passed)))
    framing_validation_requested = [bool]$FramingValidation
    framing_validation_passed = ($null -ne $framingResult -and $framingResult.passed)
    max_line_validation_requested = [bool]$MaxLineValidation
    max_line_validation_passed = ($null -ne $maxLineResult -and $maxLineResult.passed)
    runtime_image_attested = $false
    isolation_verified = $false
    resource_budget_verified = $false
    timing_verified = $false
    flash_completed = [bool]$Flash
    boot_seen = $bootSeen
    task_banner_seen = $taskBannerSeen
    startup_channel_synchronized = ($null -ne $startupObservation -and $startupObservation.ChannelSynchronized)
    startup_quarantined_lines = $(if($startupObservation){$startupObservation.QuarantinedLines}else{0})
    commands_sent = $results.Count
    commands_passed = $passed
    commands_failed = $results.Count - $passed
}

if($ControlPinValidation) {
    $summary['control_pin_validation_requested']=$true
    $summary['control_pin_validation_passed']=$controlPinResult.full_suite_passed
    $summary['control_endpoint_validation_passed']=$controlPinResult.endpoint_controls_passed
    $summary['control_pin_coverage']=$controlPinResult.coverage
    $summary['control_pin_commands_sent']=$controlPinResult.commands_sent
    $summary['control_paused_flash_requested']=[bool]$ControlPausedFlash
}
if ($StartupByteDiagnostic) {
    $summary['diagnostic_protocol_observed'] = $summary.protocol_passed
    $summary['diagnostic_only'] = $true
    $summary.protocol_passed = $false
}
$summary | ConvertTo-Json -Depth 4 | Set-Content -Path $summaryJson -Encoding UTF8
$meta.status = 'protocol-completed'
$meta | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $outDir 'smoke_meta.json') -Encoding UTF8
$summary.GetEnumerator() | ForEach-Object {
    [pscustomobject]@{ key = $_.Key; value = $_.Value }
} | Export-Csv -Path $summaryCsv -NoTypeInformation -Encoding UTF8

if ($summary.commands_failed -ne 0) {
    Write-Error "app smoke failed; see $outDir"
    exit 1
}

if ($StartupByteDiagnostic) { Write-Host ("startup byte diagnostic completed: {0}" -f $outDir) }
else { Write-Host ("smoke ok: {0}" -f $outDir) }
} finally {
    try {Close-AppSerialLog $script:WireLog} finally {Close-AppTestImage $imageSelection}
}
