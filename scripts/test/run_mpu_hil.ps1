param(
    [Parameter(Mandatory = $true)][string]$BuildMeta,
    [Parameter(Mandatory = $true)][string]$Port,
    [Parameter(Mandatory = $true)][string]$Probe,
    [switch]$ConfirmF411,
    [switch]$MotionDisconnected,
    [switch]$QueueCostProbe,
    [switch]$QueueCostOfflinePlan,
    [string]$QueueCostCases,
    [string]$QueueCostRestoreBuildMeta,
    [string]$QueueCostGdb,
    [switch]$QueueCostClockStartup,
    [switch]$QueueCostFirstStop,
    [switch]$QueueCostPersistentSession,
    [string]$CoreRestoreBuildMeta,
    [string]$RpcRestoreBuildMeta,
    [switch]$AppIsolationProbe,
    [switch]$ReferenceFaultProbe,
    [switch]$ReferenceEntryObservation,
    [switch]$ReferenceWatchdogObservation,
    [switch]$ReferenceSamplingObservation,
    [switch]$SvcTailObservation,
    [string]$SvcTailRestoreBuildMeta,
    [switch]$SvcSpanObservation,
    [switch]$SvcSpanObserverCost,
    [switch]$SvcSpanFirstPublication,
    [string]$SvcSpanRestoreBuildMeta,
    [switch]$SvcEnvelopeCostObservation,
    [switch]$SvcEnvelopeCostOfflinePlan,
    [string]$SvcEnvelopeCostRestoreBuildMeta,
    [switch]$SvcChannelBodyObservation,
    [string]$SvcChannelRestoreBuildMeta,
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
    [switch]$ReferenceRxLatency,
    [string]$FailureEvidence,
    [switch]$TimingCalibration,
    [switch]$TimingMetrics,
    [switch]$TimingCtsLogSaturation,
    [switch]$TimingNetworkReference,
    [string]$TimingCtsRestoreBuildMeta,
    [switch]$TargetConnectDiagnostic,
    [string]$TimingBudgetEvidence,
    [ValidateSet('none','normal','errors','pressure')][string]$TimingMetricsLoad = 'none',
    [switch]$TimingProbe,
    [switch]$TimingReferenceCapture,
    [switch]$TimingLseLoad,
    [switch]$TimingLseIrqLoad,
    [switch]$TimingLseOfflinePlan,
    [switch]$TimingRetainedSerialSources,
    [switch]$TimingLseReadObservation,
    [switch]$TimingLseTransferObservation,
    [switch]$TimingLseDapObservation,
    [ValidateSet('awake','wfi')][string]$TimingSleepReadDiagnostic,
    [switch]$TimingSleepReadOfflinePlan,
    [string]$TimingSleepReadCubeProgrammer,
    [switch]$TimingLseCapture,
    [string]$TimingRestoreBuildMeta,
    [switch]$TimingReadDiagnostic,
    [ValidateSet('none', 'reset', 'natural-wrap')][string]$TimingBoundary = 'none',
    [ValidateSet('full-v1', 'endpoint-v2')][string]$TimingProtocol = 'full-v1',
    [string]$OpenOcd,
    [string]$OpenOcdScripts,
    [string]$Python
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if ($TimingSleepReadDiagnostic) {
    $allowed=@('BuildMeta','Port','Probe','ConfirmF411','MotionDisconnected','TimingSleepReadDiagnostic',
        'TimingSleepReadOfflinePlan','TimingSleepReadCubeProgrammer','TimingBudgetEvidence','TimingRestoreBuildMeta','OpenOcd','OpenOcdScripts','Python')
    if (@($PSBoundParameters.Keys | Where-Object { $_ -notin $allowed }).Count -ne 0 -or
        !$ConfirmF411 -or !$MotionDisconnected -or !$TimingBudgetEvidence -or !$TimingRestoreBuildMeta -or
        !$OpenOcd -or !$OpenOcdScripts -or !$Python) { throw 'TimingSleepReadDiagnostic requires exclusive diagnostic evidence, restore, tools and board selectors' }
    $root=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
    $probeTool=(Get-Command probe-rs -CommandType Application).Source
    $psTool=(Get-Command powershell.exe -CommandType Application).Source
    $sleepArgs=@()
    if ($TimingSleepReadOfflinePlan) { $sleepArgs+='--offline-plan' }
    if ($TimingSleepReadCubeProgrammer) { $sleepArgs+=@('--cube-programmer',(Resolve-Path -LiteralPath $TimingSleepReadCubeProgrammer).Path) }
    & $Python -B (Join-Path $root 'scripts/lib/timing_sleep_read_hil.py') --build-meta $BuildMeta `
        --restore-meta $TimingRestoreBuildMeta --budget-evidence $TimingBudgetEvidence --probe $Probe --port $Port `
        --openocd $OpenOcd --openocd-scripts $OpenOcdScripts --probe-rs $probeTool --powershell $psTool `
        --sleep-read $TimingSleepReadDiagnostic @sleepArgs
    exit $LASTEXITCODE
} elseif ($TimingSleepReadOfflinePlan -or $TimingSleepReadCubeProgrammer) { throw 'Sleep read options require TimingSleepReadDiagnostic' }
if ($QueueCostProbe) {
    $allowed=@('BuildMeta','Port','Probe','ConfirmF411','MotionDisconnected','QueueCostProbe',
        'QueueCostOfflinePlan','QueueCostCases','QueueCostRestoreBuildMeta','QueueCostGdb','QueueCostClockStartup','QueueCostFirstStop','QueueCostPersistentSession','Python')
    if (@($PSBoundParameters.Keys | Where-Object { $_ -notin $allowed }).Count -ne 0 -or
        !$QueueCostCases -or !$QueueCostRestoreBuildMeta -or !$Python -or
        (!$QueueCostOfflinePlan -and !$QueueCostGdb) -or
        !$ConfirmF411 -or !$MotionDisconnected) {
        throw 'QueueCostProbe requires exclusive mode, cases, restore, Python, board selectors and offline plan or explicit GDB'
    }
    $root=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
    $queueArgs=@()
    if ($QueueCostClockStartup) { $queueArgs+= '--clock-startup' }
    if ($QueueCostFirstStop) { $queueArgs+= '--first-stop' }
    if ($QueueCostPersistentSession) { $queueArgs+= '--persistent-session' }
    if ($QueueCostOfflinePlan) {
        $queueArgs+= '--offline-plan'
    } else {
        $queueArgs+= @('--gdb',(Resolve-Path -LiteralPath $QueueCostGdb).Path,
            '--probe-rs',(Get-Command probe-rs -CommandType Application).Source,
            '--powershell',(Join-Path $PSHOME 'powershell.exe'))
    }
    & $Python -B (Join-Path $root 'scripts/lib/queue_cost_hil.py') --build-meta $BuildMeta `
        --restore-build-meta $QueueCostRestoreBuildMeta --probe $Probe --port $Port --cases $QueueCostCases `
        --confirmed-f411 --motion-disconnected @queueArgs
    exit $LASTEXITCODE
} elseif ($QueueCostOfflinePlan -or $QueueCostCases -or $QueueCostRestoreBuildMeta -or $QueueCostGdb -or $QueueCostClockStartup -or $QueueCostFirstStop -or $QueueCostPersistentSession) {
    throw 'Queue-cost options require QueueCostProbe'
}
if ($SvcEnvelopeCostOfflinePlan -and !$SvcEnvelopeCostObservation) { throw 'SvcEnvelopeCostOfflinePlan requires SvcEnvelopeCostObservation' }
if ($SvcEnvelopeCostObservation) {
    $allowed=@('BuildMeta','Port','Probe','ConfirmF411','MotionDisconnected','SvcEnvelopeCostObservation',
        'SvcEnvelopeCostOfflinePlan','SvcEnvelopeCostRestoreBuildMeta','OpenOcd','OpenOcdScripts','Python')
    if (@($PSBoundParameters.Keys | Where-Object { $_ -notin $allowed }).Count -ne 0 -or
        !$ConfirmF411 -or !$MotionDisconnected -or !$SvcEnvelopeCostRestoreBuildMeta -or
        !$OpenOcd -or !$OpenOcdScripts -or !$Python) { throw 'SvcEnvelopeCostObservation requires exclusive exact restore, tools and board selectors' }
    $root=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
    $probeTool=(Get-Command probe-rs -ErrorAction Stop).Source
    $psTool=(Get-Command powershell.exe -ErrorAction Stop).Source
    $costArgs=@()
    if ($SvcEnvelopeCostOfflinePlan) { $costArgs+='--offline-plan' }
    & $Python -B (Join-Path $root 'scripts/lib/svc_envelope_cost_hil.py') --build-meta $BuildMeta `
        --restore-build-meta $SvcEnvelopeCostRestoreBuildMeta --probe $Probe --port $Port `
        --openocd $OpenOcd --openocd-scripts $OpenOcdScripts --probe-rs $probeTool --powershell $psTool `
        --confirmed-f411 --motion-disconnected @costArgs
    exit $LASTEXITCODE
} elseif ($SvcEnvelopeCostRestoreBuildMeta) { throw 'SvcEnvelopeCostRestoreBuildMeta requires SvcEnvelopeCostObservation' }
if ($TimingLseOfflinePlan -and !$TimingLseIrqLoad) { throw 'TimingLseOfflinePlan requires TimingLseIrqLoad' }
if ($TimingRetainedSerialSources -and !$TimingLseIrqLoad) { throw 'TimingRetainedSerialSources requires TimingLseIrqLoad' }
if ($TimingLseDapObservation -and (!$TimingLseIrqLoad -or $TimingLseReadObservation -or $TimingLseTransferObservation -or $TimingCtsLogSaturation -or $TimingMetricsLoad -cne 'normal')) {
    throw 'TimingLseDapObservation requires exclusive normal IRQ-clock diagnostic'
}
if ($TimingLseTransferObservation -and (!$TimingLseIrqLoad -or $TimingLseReadObservation -or $TimingCtsLogSaturation -or $TimingMetricsLoad -cne 'normal')) {
    throw 'TimingLseTransferObservation requires exclusive normal IRQ-clock diagnostic'
}
if ($TimingLseReadObservation -and (!$TimingLseIrqLoad -or $TimingCtsLogSaturation -or $TimingMetricsLoad -cne 'normal')) {
    throw 'TimingLseReadObservation requires exclusive normal IRQ-clock diagnostic'
}
if ($TimingLseLoad -or $TimingLseIrqLoad) {
    $allowed=@('BuildMeta','Port','Probe','ConfirmF411','MotionDisconnected','TimingMetrics',
        'TimingMetricsLoad','TimingLseLoad','TimingLseIrqLoad','TimingLseOfflinePlan','TimingRetainedSerialSources','TimingBudgetEvidence','TimingRestoreBuildMeta',
        'TimingCtsLogSaturation','TimingLseReadObservation','TimingLseTransferObservation','TimingLseDapObservation',
        'OpenOcd','OpenOcdScripts','Python')
    if (@($PSBoundParameters.Keys | Where-Object { $_ -notin $allowed }).Count -ne 0 -or
        ($TimingLseLoad -and $TimingLseIrqLoad) -or
        !$ConfirmF411 -or !$MotionDisconnected -or !$TimingMetrics -or
        $TimingMetricsLoad -cnotin @('normal','errors','pressure') -or
        ($TimingLseLoad -and $TimingMetricsLoad -cne 'normal') -or
        ($TimingCtsLogSaturation -and (!$TimingLseIrqLoad -or $TimingMetricsLoad -cne 'pressure')) -or
        !$TimingBudgetEvidence -or !$TimingRestoreBuildMeta -or !$OpenOcd -or !$OpenOcdScripts -or !$Python) {
        throw 'TimingLseLoad requires exclusive declared metrics, budget, ordinary restore and explicit tools'
    }
    $root=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
    $probeTool=(Get-Command probe-rs -ErrorAction Stop).Source
    $psTool=(Get-Command powershell.exe -ErrorAction Stop).Source
    $lseArgs=@()
    if ($TimingLseIrqLoad) { $lseArgs+='--irq-capture' }
    if ($TimingCtsLogSaturation) { $lseArgs+='--metrics-cts' }
    $lseArgs+=@('--load',$TimingMetricsLoad)
    if ($TimingLseOfflinePlan) { $lseArgs+='--offline-plan' }
    if ($TimingRetainedSerialSources) { $lseArgs+='--retained-serial-sources' }
    if ($TimingLseReadObservation) { $lseArgs+='--read-observation' }
    if ($TimingLseTransferObservation) { $lseArgs+='--transfer-observation' }
    if ($TimingLseDapObservation) { $lseArgs+='--dap-observation' }
    & $Python -B (Join-Path $root 'scripts/lib/timing_lse_metrics_hil.py') --build-meta $BuildMeta `
        --restore-meta $TimingRestoreBuildMeta --budget-evidence $TimingBudgetEvidence --probe $Probe --port $Port `
        --openocd $OpenOcd --openocd-scripts $OpenOcdScripts --probe-rs $probeTool --powershell $psTool @lseArgs
    exit $LASTEXITCODE
}
if ($TimingLseCapture) {
    $allowed=@('BuildMeta','Port','Probe','ConfirmF411','MotionDisconnected','TimingProbe','TimingLseCapture',
        'TimingRestoreBuildMeta','OpenOcd','OpenOcdScripts','Python')
    if (@($PSBoundParameters.Keys | Where-Object { $_ -notin $allowed }).Count -ne 0 -or
        !$TimingProbe -or !$ConfirmF411 -or !$MotionDisconnected -or !$TimingRestoreBuildMeta -or
        !$OpenOcd -or !$OpenOcdScripts -or !$Python) { throw 'LSE capture requires exclusive explicit tools, board and restore configuration' }
    $root=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
    $probeTool=(Get-Command probe-rs -ErrorAction Stop).Source
    $psTool=(Get-Command powershell.exe -ErrorAction Stop).Source
    & $Python (Join-Path $root 'scripts/lib/timing_lse_hil.py') --build-meta $BuildMeta --restore-build-meta $TimingRestoreBuildMeta `
        --probe $Probe --port $Port --openocd $OpenOcd --openocd-scripts $OpenOcdScripts --probe-rs $probeTool --powershell $psTool
    exit $LASTEXITCODE
}
if ($TimingNetworkReference) {
    $allowed=@('BuildMeta','Port','Probe','ConfirmF411','MotionDisconnected','TimingMetrics',
        'TimingMetricsLoad','TimingBudgetEvidence','TimingNetworkReference','TimingRestoreBuildMeta',
        'OpenOcd','OpenOcdScripts','Python')
    if (@($PSBoundParameters.Keys | Where-Object { $_ -notin $allowed }).Count -ne 0 -or
        !$ConfirmF411 -or !$MotionDisconnected -or !$TimingMetrics -or $TimingMetricsLoad -cne 'none' -or
        !$TimingBudgetEvidence -or !$TimingRestoreBuildMeta -or !$OpenOcd -or !$OpenOcdScripts -or !$Python) {
        throw 'TimingNetworkReference requires exclusive metrics without a load, budget, restore and explicit tools'
    }
    $root=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
    $probeTool=(Get-Command probe-rs -ErrorAction Stop).Source
    $powerShellTool=(Get-Command powershell -ErrorAction Stop).Source
    & $Python -B (Join-Path $root 'scripts/lib/timing_hil.py') --build-meta $BuildMeta --probe $Probe --port $Port `
        --openocd $OpenOcd --openocd-scripts $OpenOcdScripts --probe-rs $probeTool --powershell $powerShellTool `
        --confirmed-f411 --motion-disconnected --metrics --metrics-network --budget-evidence $TimingBudgetEvidence `
        --normal-build-meta $TimingRestoreBuildMeta
    exit $LASTEXITCODE
}
if ($TimingCtsLogSaturation) {
    $allowed=@('BuildMeta','Port','Probe','ConfirmF411','MotionDisconnected','TimingMetrics',
        'TimingMetricsLoad','TimingBudgetEvidence','TimingCtsLogSaturation','TimingCtsRestoreBuildMeta',
        'OpenOcd','OpenOcdScripts','Python')
    if (@($PSBoundParameters.Keys | Where-Object { $_ -notin $allowed }).Count -ne 0 -or
        !$ConfirmF411 -or !$MotionDisconnected -or !$TimingMetrics -or $TimingMetricsLoad -cne 'pressure' -or
        !$TimingBudgetEvidence -or !$TimingCtsRestoreBuildMeta -or !$OpenOcd -or !$OpenOcdScripts -or !$Python) {
        throw 'TimingCtsLogSaturation requires its exclusive pressure metrics, budget, ordinary restore and explicit tools'
    }
    $root=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
    $probeTool=(Get-Command probe-rs -ErrorAction Stop).Source
    $powerShellTool=(Get-Command powershell -ErrorAction Stop).Source
    & $Python -B (Join-Path $root 'scripts/lib/timing_hil.py') --build-meta $BuildMeta --probe $Probe --port $Port `
        --openocd $OpenOcd --openocd-scripts $OpenOcdScripts --probe-rs $probeTool --powershell $powerShellTool `
        --confirmed-f411 --motion-disconnected --metrics --metrics-load pressure --budget-evidence $TimingBudgetEvidence `
        --metrics-cts --normal-build-meta $TimingCtsRestoreBuildMeta
    exit $LASTEXITCODE
} elseif ($TimingCtsRestoreBuildMeta) { throw 'TimingCtsRestoreBuildMeta requires TimingCtsLogSaturation' }
if ($SvcSpanObserverCost -and !$SvcSpanObservation) { throw 'SvcSpanObserverCost requires explicit SvcSpanObservation' }
if ($SvcSpanFirstPublication -and (!$SvcSpanObservation -or !$SvcSpanObserverCost)) { throw 'SvcSpanFirstPublication requires span observer costs' }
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
if ($SvcSpanObservation) {
    $allowed=@('BuildMeta','Port','Probe','ConfirmF411','MotionDisconnected','SvcSpanObservation',
        'SvcSpanRestoreBuildMeta','SvcSpanObserverCost','SvcSpanFirstPublication','OpenOcd','OpenOcdScripts','Python')
    if (@($PSBoundParameters.Keys | Where-Object { $_ -notin $allowed }).Count -ne 0 -or
        !$ConfirmF411 -or !$MotionDisconnected -or !$SvcSpanRestoreBuildMeta -or
        !$OpenOcd -or !$OpenOcdScripts -or !$Python) { throw 'SvcSpanObservation requires its exclusive restore image, tools and board selectors' }
    $root=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
    $probeTool=(Get-Command probe-rs -ErrorAction Stop).Source
    $powerShellTool=(Get-Command powershell -ErrorAction Stop).Source
    $costArgs = @()
    if ($SvcSpanObserverCost) { $costArgs += '--observer-costs' }
    if ($SvcSpanFirstPublication) { $costArgs += '--first-publication' }
    & $Python -B (Join-Path $root 'scripts/lib/svc_span_hil.py') --build-meta $BuildMeta --probe $Probe --port $Port `
        --restore-build-meta $SvcSpanRestoreBuildMeta --openocd $OpenOcd --openocd-scripts $OpenOcdScripts `
        --probe-rs $probeTool --powershell $powerShellTool --confirmed-f411 --motion-disconnected @costArgs
    exit $LASTEXITCODE
} elseif ($SvcSpanRestoreBuildMeta) { throw 'SvcSpanRestoreBuildMeta requires SvcSpanObservation' }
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
if ($SvcChannelBodyObservation) {
    $allowed = @('BuildMeta','Port','Probe','ConfirmF411','MotionDisconnected','SvcChannelBodyObservation',
        'SvcChannelRestoreBuildMeta','OpenOcd','OpenOcdScripts','Python')
    if (!$SvcChannelRestoreBuildMeta -or @($PSBoundParameters.Keys | Where-Object { $_ -notin $allowed }).Count -ne 0) {
        throw 'SvcChannelBodyObservation requires explicit SvcChannelRestoreBuildMeta and no other modes or evidence'
    }
} elseif ($SvcChannelRestoreBuildMeta) { throw 'SvcChannelRestoreBuildMeta requires SvcChannelBodyObservation' }
if ($ReferenceSamplingObservation) {
    $allowed = @('BuildMeta','Port','Probe','ConfirmF411','MotionDisconnected','ReferenceSamplingObservation',
        'OpenOcd','OpenOcdScripts','Python')
    if (@($PSBoundParameters.Keys | Where-Object { $_ -notin $allowed }).Count -ne 0) {
        throw 'ReferenceSamplingObservation is exclusive to ordinary Release sampling reads'
    }
}
if ($RpcRestoreBuildMeta) {
    $allowed = @('BuildMeta','Port','Probe','ConfirmF411','MotionDisconnected','RpcRestoreBuildMeta',
        'OpenOcd','OpenOcdScripts','Python')
    if (@($PSBoundParameters.Keys | Where-Object { $_ -notin $allowed }).Count -ne 0) {
        throw 'RpcRestoreBuildMeta is exclusive to the existing RPC fixture'
    }
}
if ($CoreRestoreBuildMeta) {
    $allowed = @('BuildMeta','Port','Probe','ConfirmF411','MotionDisconnected','CoreRestoreBuildMeta',
        'OpenOcd','OpenOcdScripts','Python')
    if (@($PSBoundParameters.Keys | Where-Object { $_ -notin $allowed }).Count -ne 0) {
        throw 'CoreRestoreBuildMeta is exclusive to the existing core fixture'
    }
}
if ($SvcTailObservation) {
    $allowed = @('BuildMeta','Port','Probe','ConfirmF411','MotionDisconnected','SvcTailObservation',
        'SvcTailRestoreBuildMeta','OpenOcd','OpenOcdScripts','Python')
    if (!$SvcTailRestoreBuildMeta -or @($PSBoundParameters.Keys | Where-Object { $_ -notin $allowed }).Count -ne 0) {
        throw 'SvcTailObservation requires explicit SvcTailRestoreBuildMeta and no other modes or evidence'
    }
} elseif ($SvcTailRestoreBuildMeta) { throw 'SvcTailRestoreBuildMeta requires SvcTailObservation' }
if ($TimingReferenceCapture) {
    $allowed = @('BuildMeta','Port','Probe','ConfirmF411','MotionDisconnected','TimingProbe',
        'TimingReferenceCapture','TimingRestoreBuildMeta','OpenOcd','OpenOcdScripts','Python')
    if (!$TimingProbe -or !$TimingRestoreBuildMeta -or @($PSBoundParameters.Keys | Where-Object { $_ -notin $allowed }).Count -ne 0) {
        throw 'TimingReferenceCapture requires TimingProbe, explicit TimingRestoreBuildMeta and no other modes or evidence'
    }
} elseif ($TimingRestoreBuildMeta) { throw 'TimingRestoreBuildMeta requires TimingReferenceCapture' }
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
if ($ReferenceEntryObservation -and ($AppIsolationProbe -or $ReferenceFaultProbe -or $ContextProbe -or
    $StartupProbe -or $UartDeadlineProbe -or $UartResourceEvidence -or $ReferenceResourceObservation -or
    $ReferenceBackpressureObservation -or $DebugBackpressureStimulus -or $ResourceBudgetEvidence -or $ResourceEvidence -or
    $ReferenceReadDiagnostic -or $ReferenceRxErrors -or $ReferenceRxLatency -or $FailureEvidence -or
    $TimingCalibration -or $TimingMetrics -or $TargetConnectDiagnostic -or $TimingBudgetEvidence -or
    $TimingMetricsLoad -ne 'none' -or $TimingProbe -or $TimingReadDiagnostic -or
    $TimingBoundary -ne 'none' -or $TimingProtocol -ne 'full-v1')) {
    throw 'ReferenceEntryObservation cannot be combined with other modes, evidence or protocols'
}
if ($DebugTxPause -and (!$ReferenceBackpressureObservation -or $DebugBackpressureStimulus)) {
    throw 'DebugTxPause requires ReferenceBackpressureObservation without DebugBackpressureStimulus'
}
if ($DebugBackpressureStimulus -and !$ReferenceBackpressureObservation) {
    throw 'DebugBackpressureStimulus requires ReferenceBackpressureObservation'
}
if ($ReferenceBackpressureObservation -and (!$ResourceBudgetEvidence -or !$ResourceEvidence -or
    $ReferenceResourceObservation -or $UartDeadlineProbe -or $UartResourceEvidence -or $StartupProbe -or $ContextProbe -or
    $ReferenceFaultProbe -or $AppIsolationProbe -or $ReferenceReadDiagnostic -or $ReferenceRxErrors -or $ReferenceRxLatency -or
    $FailureEvidence -or $TimingCalibration -or $TimingMetrics -or $TimingBudgetEvidence -or $TargetConnectDiagnostic -or
    $TimingMetricsLoad -ne 'none' -or $TimingProbe -or $TimingReadDiagnostic -or $TimingBoundary -ne 'none' -or $TimingProtocol -ne 'full-v1')) {
    throw 'ReferenceBackpressureObservation requires resource evidence and cannot be combined with other modes or protocols'
}
if ([bool]$UartDeadlineProbe -ne [bool]$UartResourceEvidence) {
    throw 'UartDeadlineProbe requires explicit UartResourceEvidence and vice versa'
}
if ($UartDeadlineProbe -and ($StartupProbe -or $ContextProbe -or $ReferenceFaultProbe -or $AppIsolationProbe -or
    $ReferenceResourceObservation -or $ResourceBudgetEvidence -or $ResourceEvidence -or $ReferenceReadDiagnostic -or
    $ReferenceRxErrors -or $ReferenceRxLatency -or $FailureEvidence -or $TimingCalibration -or $TimingMetrics -or
    $TimingBudgetEvidence -or $TargetConnectDiagnostic -or $TimingMetricsLoad -ne 'none' -or $TimingProbe -or
    $TimingReadDiagnostic -or $TimingBoundary -ne 'none' -or $TimingProtocol -ne 'full-v1')) {
    throw 'UartDeadlineProbe cannot be combined with other modes or protocols'
}
if ($StartupProbe -and ($ContextProbe -or $ReferenceFaultProbe -or $AppIsolationProbe -or $ReferenceResourceObservation -or
    $ResourceBudgetEvidence -or $ResourceEvidence -or $ReferenceReadDiagnostic -or $ReferenceRxErrors -or
    $ReferenceRxLatency -or $FailureEvidence -or $TimingCalibration -or $TimingMetrics -or $TimingBudgetEvidence -or
    $TargetConnectDiagnostic -or $TimingMetricsLoad -ne 'none' -or $TimingProbe -or $TimingReadDiagnostic -or
    $TimingBoundary -ne 'none' -or $TimingProtocol -ne 'full-v1')) {
    throw 'StartupProbe cannot be combined with other modes or protocols'
}
if ($ContextProbe -and ($ReferenceFaultProbe -or $AppIsolationProbe -or $ReferenceResourceObservation -or
    $ResourceBudgetEvidence -or $ResourceEvidence -or $ReferenceReadDiagnostic -or $ReferenceRxErrors -or
    $ReferenceRxLatency -or $FailureEvidence -or $TimingCalibration -or $TimingMetrics -or $TimingBudgetEvidence -or
    $TargetConnectDiagnostic -or $TimingMetricsLoad -ne 'none' -or $TimingProbe -or $TimingReadDiagnostic -or
    $TimingBoundary -ne 'none' -or $TimingProtocol -ne 'full-v1')) {
    throw 'ContextProbe cannot be combined with other modes or protocols'
}
if (-not $ConfirmF411 -or -not $MotionDisconnected) {
    throw 'Explicit F411 identification and disconnected motion hardware are required'
}
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
if ($ReferenceResourceObservation -or $ReferenceBackpressureObservation -or $ResourceBudgetEvidence -or $ResourceEvidence) {
    if ((!$ReferenceResourceObservation -and !$ReferenceBackpressureObservation) -or !$ResourceBudgetEvidence -or !$ResourceEvidence) {
        throw 'ReferenceResourceObservation requires explicit ResourceBudgetEvidence and ResourceEvidence'
    }
    if ($ReferenceFaultProbe -or $AppIsolationProbe -or $ReferenceReadDiagnostic -or $ReferenceRxErrors -or $ReferenceRxLatency -or
        $FailureEvidence -or $TimingCalibration -or $TimingMetrics -or $TimingBudgetEvidence -or $TargetConnectDiagnostic -or
        $TimingMetricsLoad -ne 'none' -or $TimingProbe -or $TimingReadDiagnostic -or $TimingBoundary -ne 'none' -or $TimingProtocol -ne 'full-v1') {
        throw 'ReferenceResourceObservation cannot be combined with other modes or protocols'
    }
}
if ($ReferenceFaultProbe -and ($AppIsolationProbe -or $ReferenceReadDiagnostic -or $ReferenceRxErrors -or $ReferenceRxLatency -or
    $FailureEvidence -or $TimingCalibration -or $TimingMetrics -or $TargetConnectDiagnostic -or $TimingProbe -or
    $TimingReadDiagnostic -or $TimingBoundary -ne 'none' -or $TimingProtocol -ne 'full-v1')) {
    throw 'ReferenceFaultProbe cannot be combined with other modes or protocols'
}
if ([bool]$TimingMetrics -ne [bool]$TimingBudgetEvidence) { throw 'TimingMetrics and explicit TimingBudgetEvidence are required together' }
if ($TimingMetricsLoad -ne 'none' -and !$TimingMetrics) { throw 'TimingMetricsLoad requires TimingMetrics' }
if ($TargetConnectDiagnostic -and (!$TimingMetrics -or $TimingMetricsLoad -ne 'none')) {
    throw 'TargetConnectDiagnostic requires TimingMetrics without a serial load'
}
if ($TimingMetrics -and ($ReferenceReadDiagnostic -or $ReferenceRxErrors -or $ReferenceRxLatency -or $FailureEvidence -or $AppIsolationProbe -or $TimingCalibration -or $TimingProbe -or $TimingReadDiagnostic -or $TimingBoundary -ne 'none' -or $TimingProtocol -ne 'full-v1')) {
    throw 'TimingMetrics cannot be combined with other modes or timing protocols'
}
if ($ReferenceRxLatency -and (-not $ReferenceReadDiagnostic -or $ReferenceRxErrors -or $FailureEvidence)) { throw 'ReferenceRxLatency requires ReferenceReadDiagnostic without errors/failure evidence' }
if ($ReferenceRxErrors -and -not $ReferenceReadDiagnostic) { throw 'ReferenceRxErrors requires ReferenceReadDiagnostic' }
if ($ReferenceReadDiagnostic -and ($AppIsolationProbe -or $TimingCalibration -or $TimingProbe -or $TimingReadDiagnostic -or $TimingBoundary -ne 'none' -or $TimingProtocol -ne 'full-v1')) {
    throw 'ReferenceReadDiagnostic cannot be combined with fixture or timing modes'
}
if (-not $ReferenceRxLatency -and $ReferenceReadDiagnostic -ne [bool]$FailureEvidence) {
    throw 'ReferenceReadDiagnostic and explicit FailureEvidence are required together'
}
if ($AppIsolationProbe -and ($TimingCalibration -or $TimingProbe -or $TimingReadDiagnostic -or $TimingBoundary -ne 'none' -or $TimingProtocol -ne 'full-v1')) {
    throw 'AppIsolationProbe cannot be combined with timing modes or protocols'
}
if ($TimingBoundary -ne 'none' -and (-not $TimingCalibration -or $TimingProbe -or $TimingReadDiagnostic -or $TimingProtocol -ne 'endpoint-v2')) {
    throw 'TimingBoundary requires explicit endpoint-v2 TimingCalibration without fixture/diagnostic'
}
if ($TimingProbe -and ($TimingCalibration -or $TimingReadDiagnostic -or $TimingProtocol -ne 'full-v1')) {
    throw 'TimingProbe cannot be combined with calibration, diagnostic or endpoint protocols'
}
if ($TimingReadDiagnostic -and -not $TimingCalibration) {
    throw 'TimingReadDiagnostic requires explicit TimingCalibration mode'
}
if ($TimingProtocol -ne 'full-v1' -and -not $TimingCalibration) {
    throw 'Nondefault TimingProtocol requires explicit TimingCalibration mode'
}
if ($TimingReadDiagnostic -and $TimingProtocol -ne 'full-v1') {
    throw 'TimingReadDiagnostic requires full-v1 protocol'
}
. (Join-Path $root 'scripts/lib/board_profiles.ps1')
. (Join-Path $root 'scripts/lib/firmware_identity.ps1')
if ($SvcChannelBodyObservation -or $ReferenceSamplingObservation -or $RpcRestoreBuildMeta -or $CoreRestoreBuildMeta -or $SvcTailObservation -or $ReferenceWatchdogObservation -or $ReferenceEntryObservation -or $UartDeadlineProbe -or $StartupProbe -or $ContextProbe -or $ReferenceBackpressureObservation -or $ReferenceResourceObservation -or $ReferenceFaultProbe -or $ReferenceReadDiagnostic -or $AppIsolationProbe -or $TimingCalibration -or $TimingProbe -or $TimingMetrics) {
    if (!$OpenOcd -or !$OpenOcdScripts -or !$Python) {
        $modeName = if ($SvcChannelBodyObservation) { 'SvcChannelBodyObservation' } elseif ($SvcTailObservation) { 'SvcTailObservation' } elseif ($ReferenceWatchdogObservation) { 'ReferenceWatchdogObservation' } elseif ($UartDeadlineProbe) { 'UartDeadlineProbe' } elseif ($StartupProbe) { 'StartupProbe' } elseif ($ContextProbe) { 'ContextProbe' } elseif ($ReferenceBackpressureObservation) { 'ReferenceBackpressureObservation' } elseif ($ReferenceResourceObservation) { 'ReferenceResourceObservation' } elseif ($ReferenceFaultProbe) { 'ReferenceFaultProbe' } elseif ($TimingMetrics) { 'TimingMetrics' } elseif ($ReferenceReadDiagnostic) { 'ReferenceReadDiagnostic' } elseif ($AppIsolationProbe) { 'AppIsolationProbe' } elseif ($TimingProbe) { 'TimingProbe' } else { 'TimingCalibration' }
        throw "$modeName requires explicit OpenOcd, OpenOcdScripts and Python paths"
    }
    $probeTool = (Get-Command probe-rs -ErrorAction Stop).Source
    $powerShellTool = (Get-Command powershell -ErrorAction Stop).Source
    if ($SvcChannelBodyObservation) {
        & $Python -B (Join-Path $root 'runs/mpu-svc-channel-gated-transaction/20261111-v1/gated_hil.py') --build-meta $BuildMeta --probe $Probe --port $Port `
            --restore-build-meta $SvcChannelRestoreBuildMeta --openocd $OpenOcd --openocd-scripts $OpenOcdScripts `
            --probe-rs $probeTool --powershell $powerShellTool --confirmed-f411 --motion-disconnected
        exit $LASTEXITCODE
    }
    if ($ReferenceSamplingObservation) {
        & $Python -B (Join-Path $root 'scripts/lib/reference_sampling_hil.py') --build-meta $BuildMeta --probe $Probe --port $Port `
            --openocd $OpenOcd --openocd-scripts $OpenOcdScripts --probe-rs $probeTool `
            --powershell $powerShellTool --confirmed-f411 --motion-disconnected
        exit $LASTEXITCODE
    }
    if ($RpcRestoreBuildMeta) {
        & $Python -B (Join-Path $root 'scripts/lib/rpc_probe_hil.py') --build-meta $BuildMeta --probe $Probe --port $Port `
            --restore-build-meta $RpcRestoreBuildMeta --openocd $OpenOcd --openocd-scripts $OpenOcdScripts `
            --probe-rs $probeTool --powershell $powerShellTool --confirmed-f411 --motion-disconnected
        exit $LASTEXITCODE
    }
    if ($CoreRestoreBuildMeta) {
        & $Python -B (Join-Path $root 'scripts/lib/core_probe_hil.py') --build-meta $BuildMeta --probe $Probe --port $Port `
            --restore-build-meta $CoreRestoreBuildMeta --openocd $OpenOcd --openocd-scripts $OpenOcdScripts `
            --probe-rs $probeTool --powershell $powerShellTool --confirmed-f411 --motion-disconnected
        exit $LASTEXITCODE
    }
    if ($SvcTailObservation) {
        & $Python -B (Join-Path $root 'scripts/lib/svc_tail_hil.py') --build-meta $BuildMeta --probe $Probe --port $Port `
            --restore-build-meta $SvcTailRestoreBuildMeta --openocd $OpenOcd --openocd-scripts $OpenOcdScripts `
            --probe-rs $probeTool --powershell $powerShellTool --confirmed-f411 --motion-disconnected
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
        if ($ReferenceRxLatency) { $rxArgs += '--rx-latency' }
        if ($FailureEvidence) { $rxArgs += @('--failure-evidence', $FailureEvidence) }
        & $Python (Join-Path $root 'scripts/lib/reference_diagnostic.py') --build-meta $BuildMeta `
            --probe $Probe --port $Port --openocd $OpenOcd --openocd-scripts $OpenOcdScripts --probe-rs $probeTool `
            --powershell $powerShellTool --confirmed-f411 --motion-disconnected @rxArgs
        exit $LASTEXITCODE
    }
    if ($AppIsolationProbe) {
        & $Python (Join-Path $root 'scripts/lib/app_isolation_hil.py') --build-meta $BuildMeta --probe $Probe --port $Port `
            --openocd $OpenOcd --openocd-scripts $OpenOcdScripts --probe-rs $probeTool `
            --powershell $powerShellTool --confirmed-f411 --motion-disconnected
        exit $LASTEXITCODE
    }
    $backend = Join-Path $root 'scripts/lib/timing_hil.py'
    $diagnosticArgs = @()
    if ($TimingMetrics) { $diagnosticArgs += @('--metrics', '--budget-evidence', $TimingBudgetEvidence) }
    if ($TargetConnectDiagnostic) { $diagnosticArgs += '--target-connect-diagnostic' }
    if ($TimingMetricsLoad -ne 'none') { $diagnosticArgs += @('--metrics-load', $TimingMetricsLoad) }
    if ($TimingProbe) { $diagnosticArgs += '--clock-fixture' }
    if ($TimingReferenceCapture) { $diagnosticArgs += @('--clock-reference', '--normal-build-meta', $TimingRestoreBuildMeta) }
    if ($TimingReadDiagnostic) { $diagnosticArgs += '--read-latency-diagnostic' }
    if ($TimingBoundary -ne 'none') { $diagnosticArgs += @('--boundary', $TimingBoundary) }
    & $Python $backend --build-meta $BuildMeta --probe $Probe --port $Port `
        --openocd $OpenOcd --openocd-scripts $OpenOcdScripts --probe-rs $probeTool `
        --powershell $powerShellTool --confirmed-f411 --motion-disconnected --timing-protocol $TimingProtocol @diagnosticArgs
    exit $LASTEXITCODE
}
$metaPath = (Resolve-Path -LiteralPath $BuildMeta).Path
$build = Get-Content -Raw -Encoding UTF8 -LiteralPath $metaPath | ConvertFrom-Json
if ($build.status -ne 'passed') { throw 'A passed formal build receipt is required' }
if ($build.board -ne 'f411-nucleo' -or $build.mode -ne 'mpu-probe') { throw 'Only dedicated F411 MPU fixtures may be flashed' }
$board = Resolve-BoardConfig -Name $build.board
if ($build.chip -ne $board.chip -or $build.target -ne $board.target) { throw 'Build receipt and board profile disagree' }
if ((Get-FileHash -LiteralPath $build.snapshot -Algorithm SHA256).Hash -ne $build.firmware_sha256) { throw 'Firmware hash mismatch' }
$case = [string]$build.mpu_case
if ($case -notin @('core', 'kernel', 'cross-domain', 'peripheral', 'guard', 'execute', 'stale-region', 'rpc', 'sender')) { throw 'Unknown MPU fixture' }
$identity = Read-FirmwareIdentity -Image $build.snapshot
if ($null -eq $identity) { throw 'MPU acceptance requires an embedded firmware identity, not a legacy image' }
Assert-FirmwareIdentity $identity -Board $board.name -Mode mpu-probe -MpuCase $case -ForFlash
$run = Join-Path $root ("runs/mpu-hil/{0}-{1}-{2}" -f (Get-Date -Format 'yyyyMMdd-HHmmss'), $case, ([guid]::NewGuid().ToString('N').Substring(0, 6)))
$null = New-Item -ItemType Directory -Force -Path $run
Copy-Item -LiteralPath $metaPath -Destination (Join-Path $run 'build_meta.json')
Copy-Item -LiteralPath (Join-Path (Split-Path -Parent $metaPath) 'source_hashes.json') -Destination (Join-Path $run 'source_hashes.json')
Copy-Item -LiteralPath $build.snapshot -Destination (Join-Path $run 'CortexOS.elf')
if ((Get-FileHash -LiteralPath (Join-Path $run 'CortexOS.elf') -Algorithm SHA256).Hash -ne $build.firmware_sha256) { throw 'Copied firmware hash mismatch' }
$result = [ordered]@{ case = $case; board = $build.board; chip = $build.chip; port = $Port; baud = $board.baud;
    probe = $Probe; firmware_sha256 = $build.firmware_sha256; firmware_identity = $identity; confirmed_f411 = $true; motion_disconnected = $true;
    runner_sha256 = (Get-FileHash -LiteralPath $PSCommandPath -Algorithm SHA256).Hash;
    flash_runner_sha256 = (Get-FileHash -LiteralPath (Join-Path $root 'scripts/build/flash_board.ps1') -Algorithm SHA256).Hash;
    started_at = (Get-Date).ToString('o'); status = 'incomplete' }
$serial = New-Object System.IO.Ports.SerialPort($Port, $board.baud, [System.IO.Ports.Parity]::None, 8, [System.IO.Ports.StopBits]::One)
$serial.DtrEnable = $false
$serial.RtsEnable = $false
$serial.ReadTimeout = 200
$serial.ReadBufferSize = 16384
$log = New-Object System.Text.StringBuilder
$code = 2
try {
    $serial.Open()
    $serial.DiscardInBuffer()
    $info = New-Object System.Diagnostics.ProcessStartInfo
    $info.FileName = (Get-Command powershell -ErrorAction Stop).Source
    $flash = Join-Path $root 'scripts/build/flash_board.ps1'
    $info.Arguments = '-NoProfile -ExecutionPolicy Bypass -File "' + $flash + '" -Board ' + $board.name + ' -Image "' + (Join-Path $run 'CortexOS.elf') + '" -Probe "' + $Probe + '" -Speed 0 -ResetAfter'
    $result['flash_command'] = $info.Arguments
    $info.WorkingDirectory = $root
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $p = New-Object System.Diagnostics.Process
    $p.StartInfo = $info
    try {
        $null = $p.Start()
        $outTask = $p.StandardOutput.ReadToEndAsync()
        $errTask = $p.StandardError.ReadToEndAsync()
        if (-not $p.WaitForExit(180000)) { $p.Kill(); $p.WaitForExit(); throw 'Flashing timed out' }
        [IO.File]::WriteAllText((Join-Path $run 'flash.stdout.log'), $outTask.GetAwaiter().GetResult())
        [IO.File]::WriteAllText((Join-Path $run 'flash.stderr.log'), $errTask.GetAwaiter().GetResult())
        $result['flash_exit_code'] = $p.ExitCode
        if ($p.ExitCode -ne 0) { throw 'Flash/verify/reset failed' }
    } finally { $p.Dispose() }
    $watch = [Diagnostics.Stopwatch]::StartNew()
    # Observe the halted firmware for ten seconds, not only its first marker.
    while ($watch.Elapsed.TotalSeconds -lt 10) {
        $null = $log.Append($serial.ReadExisting())
        Start-Sleep -Milliseconds 50
    }
    $text = $log.ToString()
    Write-Host $text.TrimEnd()
    $result['observation_seconds'] = $watch.Elapsed.TotalSeconds
    if ($case -in @('core','rpc','sender')) {
        $passed = ([regex]::Matches($text, 'MPU_PROBE_RESULT 0\b').Count -eq 1) -and $text -notmatch 'MPU_FAULT|panic'
    } else {
        $address = switch ($case) {
            'kernel' { '536870912' } 'cross-domain' { '536969216' } 'peripheral' { '1073741824' }
            'guard' { '536961024' } 'stale-region' { '536936448' } default { '' }
        }
        $expectedPid = if ($case -eq 'stale-region') { 2 } else { 1 }
        $expected = if ($case -eq 'execute') { 'cfsr=0x1 .*address=None' } else { 'cfsr=0x82 .*address=Some\(' + $address + '\)' }
        $passed = ([regex]::Matches($text, 'MPU_FAULT').Count -eq 1) -and $text -match $expected -and $text -match "pid=Some\($expectedPid\).*exception=4" -and $text -notmatch 'MPU_PROBE_RESULT|panic'
    }
    if (-not $passed) { throw 'Unexpected or missing serial result; raw log retained' }
    $result['status'] = 'passed'
    $code = 0
} catch {
    $result['status'] = 'failed'
    $result['error'] = $_.Exception.Message
    Write-Host "ERROR: $($_.Exception.Message)"
} finally {
    [IO.File]::WriteAllText((Join-Path $run 'serial.log'), $log.ToString())
    if ($serial.IsOpen) { $serial.Close() }
    $serial.Dispose()
    $result['finished_at'] = (Get-Date).ToString('o')
    $result | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $run 'result.json') -Encoding UTF8
    Write-Host "Artifacts: $run"
}
exit $code
