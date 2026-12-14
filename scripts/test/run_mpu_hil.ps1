param(
    [Parameter(Mandatory = $true)][string]$BuildMeta,
    [Parameter(Mandatory = $true)][string]$Port,
    [Parameter(Mandatory = $true)][string]$Probe,
    [switch]$ConfirmF411,
    [switch]$MotionDisconnected,
    [switch]$ReferenceFaultProbe,
    [switch]$ReferenceEntryObservation,
    [switch]$ReferenceWatchdogObservation,
    [switch]$ReferenceSamplingObservation,
    [ValidateSet('none','member-heartbeat-loss','health-worker-stall')][string]$WatchdogLoss = 'none',
    [switch]$ContextProbe,
    [string]$ContextResourceEvidence,
    [switch]$StartupProbe,
    [switch]$UartDeadlineProbe,
    [string]$UartResourceEvidence,
    [switch]$ReferenceResourceObservation,
    [switch]$ReferenceResourceEpochObservation,
    [switch]$ReferenceSerialByteDiagnostic,
    [switch]$ReferenceBackpressureObservation,
    [switch]$CtsLogSaturation,
    [switch]$DebugBackpressureStimulus,
    [switch]$DebugTxPause,
    [string]$ResourceBudgetEvidence,
    [string]$ResourceEvidence,
    [switch]$ReferenceReadDiagnostic,
    [switch]$ReferenceRxErrors,
    [string]$FailureEvidence,
    [string]$OpenOcd,
    [string]$OpenOcdScripts,
    [string]$Python
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$selected = @($ReferenceFaultProbe, $ReferenceEntryObservation, $ReferenceWatchdogObservation,
    $ReferenceSamplingObservation, $ContextProbe, $StartupProbe, $UartDeadlineProbe,
    $ReferenceResourceObservation, $ReferenceResourceEpochObservation, $ReferenceSerialByteDiagnostic,
    $ReferenceBackpressureObservation, $ReferenceReadDiagnostic) | Where-Object { $_ }
if (@($selected).Count -gt 1 -or $args.Count -gt 0) {
    if ($UartDeadlineProbe) { throw 'UartDeadlineProbe cannot be combined with other modes' }
    if ($StartupProbe) { throw 'StartupProbe cannot be combined with other modes' }
    if ($ContextProbe) { throw 'ContextProbe cannot be combined with other modes' }
    if ($ReferenceFaultProbe) { throw 'ReferenceFaultProbe cannot be combined with other modes' }
    throw 'Reference observations cannot be combined with other modes'
}
if (!$selected) { throw 'Select exactly one active reference observation or fixture' }
if ($ReferenceRxErrors -and !$ReferenceReadDiagnostic) { throw 'ReferenceRxErrors requires ReferenceReadDiagnostic' }
if ([bool]$FailureEvidence -ne [bool]$ReferenceReadDiagnostic) { throw 'ReferenceReadDiagnostic requires FailureEvidence and vice versa' }
if ($ReferenceBackpressureObservation -and (!$ResourceBudgetEvidence -or !$ResourceEvidence)) {
    throw 'ReferenceBackpressureObservation requires explicit budget and resource evidence'
}
if ($ReferenceResourceEpochObservation) {
    $allowed=@('BuildMeta','Port','Probe','ConfirmF411','MotionDisconnected','ReferenceResourceEpochObservation',
        'ResourceBudgetEvidence','ResourceEvidence','OpenOcd','OpenOcdScripts','Python')
    if (@($PSBoundParameters.Keys | Where-Object { $_ -notin $allowed }).Count -ne 0 -or
        !$ConfirmF411 -or !$MotionDisconnected -or !$ResourceBudgetEvidence -or !$ResourceEvidence -or
        !$OpenOcd -or !$OpenOcdScripts -or !$Python) { throw 'ReferenceResourceEpochObservation requires its exclusive hour evidence, budget, tools and board selectors' }
    $root=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
    $probeTool=(Get-Command probe-rs -ErrorAction Stop).Source
    $powerShellTool=(Get-Command powershell -ErrorAction Stop).Source
    & $Python -B (Join-Path $root 'scripts/lib/reference_resource_epoch_hil.py') --build-meta $BuildMeta `
        --resource-budget $ResourceBudgetEvidence --resource-evidence $ResourceEvidence --probe $Probe --port $Port `
        --openocd $OpenOcd --openocd-scripts $OpenOcdScripts --probe-rs $probeTool --powershell $powerShellTool `
        --confirmed-f411 --motion-disconnected
    exit $LASTEXITCODE
}
if($ReferenceSerialByteDiagnostic) {
    $allowed=@('BuildMeta','Port','Probe','ConfirmF411','MotionDisconnected','ReferenceSerialByteDiagnostic',
        'ResourceBudgetEvidence','ResourceEvidence','OpenOcd','OpenOcdScripts','Python')
    if(@($PSBoundParameters.Keys | Where-Object {$_ -notin $allowed}).Count -ne 0 -or
       !$ConfirmF411 -or !$MotionDisconnected -or !$ResourceBudgetEvidence -or !$ResourceEvidence -or
       !$OpenOcd -or !$OpenOcdScripts -or !$Python){throw 'ReferenceSerialByteDiagnostic requires its exclusive explicit evidence, tools and board selectors'}
    $root=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
    $probeTool=(Get-Command probe-rs -ErrorAction Stop).Source
    $powerShellTool=(Get-Command powershell -ErrorAction Stop).Source
    & $Python -B (Join-Path $root 'scripts/lib/reference_serial_bytes_hil.py') --build-meta $BuildMeta `
        --resource-budget $ResourceBudgetEvidence --resource-evidence $ResourceEvidence --probe $Probe --port $Port `
        --openocd $OpenOcd --openocd-scripts $OpenOcdScripts --probe-rs $probeTool --powershell $powerShellTool `
        --confirmed-f411 --motion-disconnected
    exit $LASTEXITCODE
}
if ($ReferenceSamplingObservation) {
    $allowed = @('BuildMeta','Port','Probe','ConfirmF411','MotionDisconnected','ReferenceSamplingObservation',
        'OpenOcd','OpenOcdScripts','Python')
    if (@($PSBoundParameters.Keys | Where-Object { $_ -notin $allowed }).Count -ne 0) {
        throw 'ReferenceSamplingObservation is exclusive to ordinary Release sampling reads'
    }
}
if ($ReferenceWatchdogObservation) {
    $allowed = @('BuildMeta','Port','Probe','ConfirmF411','MotionDisconnected','ReferenceWatchdogObservation',
        'WatchdogLoss','OpenOcd','OpenOcdScripts','Python')
    if ($WatchdogLoss -eq 'none' -or @($PSBoundParameters.Keys | Where-Object { $_ -notin $allowed }).Count -ne 0) {
        throw 'ReferenceWatchdogObservation requires one explicit WatchdogLoss and no other mode/evidence/protocol options'
    }
} elseif ($WatchdogLoss -ne 'none') { throw 'WatchdogLoss requires ReferenceWatchdogObservation' }
if ($CtsLogSaturation -and (!$ReferenceBackpressureObservation -or $DebugTxPause -or $DebugBackpressureStimulus)) {
    throw 'CtsLogSaturation requires ReferenceBackpressureObservation without other availability injection'
}
if ($ContextResourceEvidence -and !$ContextProbe) {
    throw 'ContextResourceEvidence requires explicit ContextProbe'
}
if ($DebugTxPause -and (!$ReferenceBackpressureObservation -or $DebugBackpressureStimulus)) {
    throw 'DebugTxPause requires ReferenceBackpressureObservation without DebugBackpressureStimulus'
}
if ($DebugBackpressureStimulus -and !$ReferenceBackpressureObservation) {
    throw 'DebugBackpressureStimulus requires ReferenceBackpressureObservation'
}
if ([bool]$UartDeadlineProbe -ne [bool]$UartResourceEvidence) {
    throw 'UartDeadlineProbe requires explicit UartResourceEvidence and vice versa'
}
if (-not $ConfirmF411 -or -not $MotionDisconnected) {
    throw 'Explicit F411 identification and disconnected motion hardware are required'
}
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
if ($ReferenceResourceObservation -or $ReferenceBackpressureObservation -or $ResourceBudgetEvidence -or $ResourceEvidence) {
    if ((!$ReferenceResourceObservation -and !$ReferenceBackpressureObservation) -or !$ResourceBudgetEvidence -or !$ResourceEvidence) {
        throw 'ReferenceResourceObservation requires explicit ResourceBudgetEvidence and ResourceEvidence'
    }
}
if ($selected) {
    if (!$OpenOcd -or !$OpenOcdScripts -or !$Python) {
        throw "Observation requires explicit OpenOcd, OpenOcdScripts and Python paths"
    }
    $probeTool = (Get-Command probe-rs -ErrorAction Stop).Source
    $powerShellTool = (Get-Command powershell -ErrorAction Stop).Source
    if ($ReferenceSamplingObservation) {
        & $Python -B (Join-Path $root 'scripts/lib/reference_sampling_hil.py') --build-meta $BuildMeta --probe $Probe --port $Port `
            --openocd $OpenOcd --openocd-scripts $OpenOcdScripts --probe-rs $probeTool `
            --powershell $powerShellTool --confirmed-f411 --motion-disconnected
        exit $LASTEXITCODE
    }
    if ($ReferenceWatchdogObservation) {
        & $Python -B (Join-Path $root 'scripts/lib/reference_watchdog_hil.py') --build-meta $BuildMeta --probe $Probe --port $Port `
            --watchdog-loss $WatchdogLoss --openocd $OpenOcd --openocd-scripts $OpenOcdScripts --probe-rs $probeTool `
            --powershell $powerShellTool --confirmed-f411 --motion-disconnected
        exit $LASTEXITCODE
    }
    if ($ReferenceEntryObservation) {
        & $Python (Join-Path $root 'scripts/lib/reference_entry_hil.py') --build-meta $BuildMeta --probe $Probe --port $Port `
            --openocd $OpenOcd --openocd-scripts $OpenOcdScripts --probe-rs $probeTool `
            --powershell $powerShellTool --confirmed-f411 --motion-disconnected
        exit $LASTEXITCODE
    }
    if ($ReferenceBackpressureObservation) {
        if ($CtsLogSaturation) {
            & $Python (Join-Path $root 'scripts/lib/reference_cts_hil.py') --build-meta $BuildMeta `
                --resource-budget $ResourceBudgetEvidence --resource-evidence $ResourceEvidence --probe $Probe --port $Port `
                --openocd $OpenOcd --openocd-scripts $OpenOcdScripts --probe-rs $probeTool `
                --powershell $powerShellTool --confirmed-f411 --motion-disconnected --cts-log-saturation
            exit $LASTEXITCODE
        }
        $stimulusArgs = @()
        if ($DebugBackpressureStimulus) {$stimulusArgs += '--debug-backpressure-stimulus'}
        if ($DebugTxPause) {$stimulusArgs += '--debug-tx-pause'}
        & $Python (Join-Path $root 'scripts/lib/reference_backpressure_hil.py') --build-meta $BuildMeta `
            --resource-budget $ResourceBudgetEvidence --resource-evidence $ResourceEvidence --probe $Probe --port $Port `
            --openocd $OpenOcd --openocd-scripts $OpenOcdScripts --probe-rs $probeTool `
            --powershell $powerShellTool --confirmed-f411 --motion-disconnected @stimulusArgs
        exit $LASTEXITCODE
    }
    if ($UartDeadlineProbe) {
        & $Python (Join-Path $root 'scripts/lib/uart_deadline_probe_hil.py') --build-meta $BuildMeta --probe $Probe --port $Port `
            --uart-resource-evidence $UartResourceEvidence --openocd $OpenOcd --openocd-scripts $OpenOcdScripts `
            --probe-rs $probeTool --powershell $powerShellTool --confirmed-f411 --motion-disconnected
        exit $LASTEXITCODE
    }
    if ($StartupProbe) {
        & $Python (Join-Path $root 'scripts/lib/startup_probe_hil.py') --build-meta $BuildMeta --probe $Probe --port $Port `
            --openocd $OpenOcd --openocd-scripts $OpenOcdScripts --probe-rs $probeTool `
            --powershell $powerShellTool --confirmed-f411 --motion-disconnected
        exit $LASTEXITCODE
    }
    if ($ContextProbe) {
        if ($ContextResourceEvidence) {
            & $Python -B (Join-Path $root 'scripts/lib/context_resource_hil.py') --build-meta $BuildMeta --probe $Probe --port $Port `
                --resource-evidence $ContextResourceEvidence --openocd $OpenOcd --openocd-scripts $OpenOcdScripts `
                --probe-rs $probeTool --powershell $powerShellTool --confirmed-f411 --motion-disconnected
            exit $LASTEXITCODE
        }
        & $Python (Join-Path $root 'scripts/lib/context_probe_hil.py') --build-meta $BuildMeta --probe $Probe --port $Port `
            --openocd $OpenOcd --openocd-scripts $OpenOcdScripts --probe-rs $probeTool `
            --powershell $powerShellTool --confirmed-f411 --motion-disconnected
        exit $LASTEXITCODE
    }
    if ($ReferenceResourceObservation) {
        & $Python (Join-Path $root 'scripts/lib/reference_resource_hil.py') --build-meta $BuildMeta `
            --resource-budget $ResourceBudgetEvidence --resource-evidence $ResourceEvidence --probe $Probe --port $Port `
            --openocd $OpenOcd --openocd-scripts $OpenOcdScripts --probe-rs $probeTool `
            --powershell $powerShellTool --confirmed-f411 --motion-disconnected
        exit $LASTEXITCODE
    }
    if ($ReferenceFaultProbe) {
        & $Python (Join-Path $root 'scripts/lib/reference_fault_hil.py') --build-meta $BuildMeta --probe $Probe --port $Port `
            --openocd $OpenOcd --openocd-scripts $OpenOcdScripts --probe-rs $probeTool `
            --powershell $powerShellTool --confirmed-f411 --motion-disconnected
        exit $LASTEXITCODE
    }
    if ($ReferenceReadDiagnostic) {
        $rxArgs = @()
        if ($ReferenceRxErrors) { $rxArgs += '--rx-errors' }
        if ($FailureEvidence) { $rxArgs += @('--failure-evidence', $FailureEvidence) }
        & $Python (Join-Path $root 'scripts/lib/reference_diagnostic.py') --build-meta $BuildMeta `
            --probe $Probe --port $Port --openocd $OpenOcd --openocd-scripts $OpenOcdScripts --probe-rs $probeTool `
            --powershell $powerShellTool --confirmed-f411 --motion-disconnected @rxArgs
        exit $LASTEXITCODE
    }
}
