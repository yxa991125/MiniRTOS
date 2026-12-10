param(
    [Parameter(Mandatory = $true)]
    [string]$Board,
    [ValidateSet('debug', 'release')]
    [string]$Profile = 'debug',
    [ValidateSet('app', 'protected-app', 'protected-reference', 'protected-bench', 'protected-reference-rx-latency', 'protected-reference-timing', 'protected-app-timing', 'timing-probe', 'app-isolation-probe', 'reference-fault-probe', 'context-probe', 'startup-probe', 'uart-deadline-probe', 'queue-cost-probe', 'bench', 'uart-probe', 'mpu-probe', 'mpu-layout', 'mpu-entry-layout')]
    [string]$Mode = 'app',
    [ValidateSet('core', 'kernel', 'cross-domain', 'peripheral', 'guard', 'execute', 'stale-region', 'rpc', 'sender')]
    [string]$MpuCase = 'core',
    [ValidateSet('wfi', 'stopped', 'prescaler', 'sleep-gate', 'reference-capture', 'lse-capture')]
    [string]$TimingCase = 'wfi',
    [ValidateSet('command','rx','tx','health','sender')][string]$AppActor = 'command',
    [ValidateSet('peer-read','peer-write','kernel','peripheral','guard','execute','stale-addresses','guard-stack','table-held','logger-held','uart-disabled')][string]$FaultCase = 'peer-read',
    [ValidateSet('disabled','enabled')][string]$WatchdogPolicy,
    [ValidateSet('fp-context','fp-denied','fp-revoked','irq-policy','irq-basic-aligned','irq-basic-padded','irq-fp-aligned','irq-fp-padded','pendsv-legal','pendsv-outside-stack')][string]$ContextCase,
    [ValidateSet('normal','late-primask','late-faultmask','late-basepri','late-svc','late-counter','late-interrupt','late-reload','late-source','late-irq')][string]$StartupCase,
    [ValidateSet('read-before','read-at','read-after','write-before','write-at','write-after','rx-ready-before','rx-ready-at','rx-ready-after','tx-ready-before','tx-ready-at','tx-ready-after')][string]$UartDeadlineCase,
    [string]$StackAuditPython,
    [switch]$SvcEnvelope,
    [switch]$SvcStages,
    [ValidateSet('coarse','fine','control')][string]$QueueCostVariant,
    [switch]$LseReference,
    [switch]$LsePrepared,
    [ValidateSet('awake','wfi')][string]$IdleReadDiagnostic
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = Split-Path -Parent (Split-Path -Parent $scriptDir)
. (Join-Path (Join-Path (Split-Path -Parent $scriptDir) 'lib') 'board_profiles.ps1')
. (Join-Path (Join-Path (Split-Path -Parent $scriptDir) 'lib') 'firmware_identity.ps1')

$boardConfig = Resolve-BoardConfig -Name $Board
$features = @($boardConfig.feature)
if ($PSBoundParameters.ContainsKey('IdleReadDiagnostic')) {
    if ($boardConfig.name -ne 'f411-nucleo' -or $Profile -ne 'release' -or
        $Mode -ne 'protected-reference-timing' -or !$LsePrepared -or !$LseReference -or
        !$SvcEnvelope -or $SvcStages) {
        throw 'IdleReadDiagnostic requires unsegmented prepared F411 Release reference timing'
    }
    $features += 'mpu-idle-read-diagnostic'
}
if ($LsePrepared -and (!$LseReference -or !$SvcEnvelope -or $SvcStages -or $Mode -ne 'protected-reference-timing' -or $boardConfig.name -ne 'f411-nucleo')) {
    throw 'LsePrepared requires unsegmented F411 protected-reference-timing, SvcEnvelope and LseReference'
}
if ($LsePrepared) { $features += 'mpu-lse-prepared' }
if ($LseReference -and (!$SvcEnvelope -or $Mode -notin @('protected-reference-timing','queue-cost-probe') -or $boardConfig.name -ne 'f411-nucleo')) {
    throw 'LseReference requires F411 protected-reference-timing and SvcEnvelope'
}
if ($SvcEnvelope -and ($Mode -notin @('protected-reference-timing','queue-cost-probe') -or $boardConfig.name -ne 'f411-nucleo')) {
    throw 'SvcEnvelope requires F411 protected-reference-timing'
}
if ($SvcEnvelope) { $features += 'mpu-svc-envelope' }
if ($SvcStages -and !$SvcEnvelope) { throw 'SvcStages requires explicit SvcEnvelope (diagnostic firmware only)' }
if ($SvcStages) { $features += 'mpu-svc-stages' }
if ($LseReference) { $features += 'mpu-lse-reference' }
if (($Mode -eq 'queue-cost-probe') -ne $PSBoundParameters.ContainsKey('QueueCostVariant')) {
    throw 'queue-cost-probe requires explicit QueueCostVariant; other modes reject it'
}
if ($Mode -eq 'queue-cost-probe') {
    if ($boardConfig.name -ne 'f411-nucleo' -or $Profile -ne 'release' -or !$SvcEnvelope -or !$LseReference -or $SvcStages) {
        throw 'queue-cost-probe requires F411 release, SvcEnvelope, LseReference; stages selected by QueueCostVariant'
    }
    $features += 'mpu-queue-cost'
    if ($QueueCostVariant -ne 'control') { $features += 'mpu-svc-stages' }
    if ($QueueCostVariant -eq 'fine') { $features += 'mpu-queue-cost-fine' }
}
if (($Mode -eq 'context-probe') -ne $PSBoundParameters.ContainsKey('ContextCase')) { throw 'context-probe requires an explicit ContextCase; other modes reject ContextCase' }
if (($Mode -eq 'startup-probe') -ne $PSBoundParameters.ContainsKey('StartupCase')) { throw 'startup-probe requires an explicit StartupCase; other modes reject StartupCase' }
if (($Mode -eq 'uart-deadline-probe') -ne $PSBoundParameters.ContainsKey('UartDeadlineCase')) { throw 'uart-deadline-probe requires an explicit UartDeadlineCase; other modes reject UartDeadlineCase' }
if ($Mode -ne 'timing-probe' -and $PSBoundParameters.ContainsKey('TimingCase')) { throw 'TimingCase requires mode timing-probe' }
if ($Mode -notin @('app-isolation-probe','reference-fault-probe') -and ($PSBoundParameters.ContainsKey('AppActor') -or $PSBoundParameters.ContainsKey('FaultCase'))) {
    throw 'AppActor/FaultCase require mode app-isolation-probe'
}
if ($Mode -eq 'reference-fault-probe') {
    if (!$PSBoundParameters.ContainsKey('WatchdogPolicy') -or $AppActor -eq 'sender') {
        throw 'reference-fault-probe requires explicit WatchdogPolicy and a reference actor (no sender)'
    }
} elseif ($PSBoundParameters.ContainsKey('WatchdogPolicy')) {
    throw 'WatchdogPolicy requires mode reference-fault-probe'
}
if ($Mode -eq 'app-isolation-probe' -and $FaultCase -in @('stale-addresses','guard-stack','table-held','logger-held','uart-disabled')) {
    throw 'Diagnostic FaultCase requires mode reference-fault-probe'
}
if ($Mode -eq 'reference-fault-probe' -and $FaultCase -in @('table-held','logger-held','uart-disabled') -and
    ($AppActor -ne 'command' -or ($FaultCase -eq 'uart-disabled' -and $WatchdogPolicy -eq 'enabled'))) {
    throw 'Trusted boundary requires command; uart-disabled requires disabled watchdog'
}
if ($Mode -eq 'bench') {
    if (-not [bool]$boardConfig.supports.bench) {
        throw "board '$($boardConfig.name)' does not support mode 'bench'"
    }
    $features += 'bench'
} elseif ($Mode -eq 'uart-probe') {
    if (-not [bool]$boardConfig.supports.uart_probe) {
        throw "board '$($boardConfig.name)' does not support mode 'uart-probe'"
    }
    $features += 'uart-probe'
} elseif ($Mode -in @('protected-reference','protected-bench','protected-reference-rx-latency','protected-reference-timing','queue-cost-probe')) {
    if ($boardConfig.name -ne 'f411-nucleo' -or $null -eq $boardConfig.supports.PSObject.Properties['protected_reference'] -or -not [bool]$boardConfig.supports.protected_reference) {
        throw 'protected-reference requires the supported F411 protection platform'
    }
    $features += $(if ($Mode -eq 'protected-bench') { 'mpu-bench' } elseif ($Mode -eq 'protected-reference-rx-latency') { 'mpu-rx-latency' } elseif ($Mode -in @('protected-reference-timing','queue-cost-probe')) {'mpu-reference-timing'} else { 'mpu-reference' })
} elseif ($Mode -in @('protected-app', 'protected-app-timing')) {
    $capability = if ($Mode -eq 'protected-app-timing') { 'protected_app_timing' } else { 'protected_app' }
    if ($null -eq $boardConfig.supports.PSObject.Properties[$capability] -or -not [bool]$boardConfig.supports.$capability) {
        throw "board '$($boardConfig.name)' does not support mode '$Mode'"
    }
    $features += $(if ($Mode -eq 'protected-app-timing') { 'mpu-timing' } else { 'mpu' })
} elseif ($Mode -in @('app-isolation-probe','reference-fault-probe')) {
    if ($boardConfig.name -ne 'f411-nucleo' -or $null -eq $boardConfig.supports.PSObject.Properties['app_isolation_probe'] -or -not [bool]$boardConfig.supports.app_isolation_probe) {
        throw 'app-isolation-probe requires the supported F411 protection platform'
    }
    $features += 'mpu'
    if ($Mode -eq 'reference-fault-probe') { $features += 'mpu-reference' }
} elseif ($Mode -in @('context-probe','startup-probe','uart-deadline-probe')) {
    if ($boardConfig.name -ne 'f411-nucleo' -or -not [bool]$boardConfig.supports.protected_reference) {
        throw 'context-probe requires the supported F411 protection platform'
    }
    $features += 'mpu-reference'
} elseif ($Mode -eq 'timing-probe') {
    if ($boardConfig.name -ne 'f411-nucleo' -or -not [bool]$boardConfig.supports.protected_app_timing) {
        throw 'timing-probe requires the supported F411 timing platform'
    }
} elseif ($Mode -eq 'mpu-probe') {
    if ($null -eq $boardConfig.supports.PSObject.Properties['mpu_probe'] -or -not [bool]$boardConfig.supports.mpu_probe) {
        throw "board '$($boardConfig.name)' does not support mode 'mpu-probe'"
    }
    $features += 'mpu-probe'
} elseif ($Mode -eq 'mpu-layout') {
    if ($null -eq $boardConfig.supports.PSObject.Properties['mpu_layout'] -or -not [bool]$boardConfig.supports.mpu_layout) {
        throw "board '$($boardConfig.name)' does not support mode 'mpu-layout'"
    }
    $features += 'mpu-layout'
} elseif ($Mode -eq 'mpu-entry-layout') {
    if ($null -eq $boardConfig.supports.PSObject.Properties['mpu_entry_layout'] -or -not [bool]$boardConfig.supports.mpu_entry_layout) {
        throw "board '$($boardConfig.name)' does not support mode 'mpu-entry-layout'"
    }
    $features += 'mpu-entry-layout'
}
$linkOnly = $Mode -in @('mpu-layout', 'mpu-entry-layout')
if ($Mode -ne 'mpu-probe' -and $MpuCase -ne 'core') { throw 'MpuCase requires mode mpu-probe' }
if ($StackAuditPython -and -not $linkOnly) { throw 'StackAuditPython requires a link-only MPU audit mode' }
if ($StackAuditPython) { $StackAuditPython = (Get-Command $StackAuditPython -CommandType Application -ErrorAction Stop).Source }

$cargoArgs = @(
    'build',
    '--locked',
    '--target', $boardConfig.target,
    '--no-default-features',
    '--features', ($features -join ',')
)
if ($Profile -eq 'release') {
    $cargoArgs += '--release'
}
if ($Mode -eq 'timing-probe') {
    $cargoArgs += @('--manifest-path', 'tests/fixtures/timing_probe/Cargo.toml', '--target-dir', 'target/timing-probe')
}
if ($Mode -in @('app-isolation-probe','reference-fault-probe')) {
    $cargoArgs += @('--manifest-path', 'tests/fixtures/app_isolation_probe/Cargo.toml', '--target-dir', 'target/app-isolation-probe')
}
if ($Mode -eq 'context-probe') {
    $cargoArgs += @('--manifest-path', 'tests/fixtures/context_probe/Cargo.toml', '--target-dir', 'target/context-probe')
}
if ($Mode -eq 'startup-probe') {
    $cargoArgs += @('--manifest-path','tests/fixtures/startup_probe/Cargo.toml','--target-dir','target/startup-probe')
}
if ($Mode -eq 'uart-deadline-probe') {
    $cargoArgs += @('--manifest-path','tests/fixtures/uart_deadline_probe/Cargo.toml','--target-dir','target/uart-deadline-probe')
}

$timestamp = (Get-Date -Format 'yyyyMMdd_HHmmss') + '_' + [guid]::NewGuid().ToString('N').Substring(0, 6)
$outDir = Join-Path (Join-Path $repoRoot 'runs/build') ("{0}_{1}_{2}_{3}" -f $timestamp, $boardConfig.name, $Profile, $Mode)
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$logPath = Join-Path $outDir 'build.log'
$metaPath = Join-Path $outDir 'build_meta.json'
$gitSha = (& git -C $repoRoot rev-parse HEAD).Trim()
$imagePath = if ($Profile -eq 'release') {
    Join-Path (Join-Path (Join-Path 'target' $boardConfig.target) 'release') 'CortexOS'
} else {
    Join-Path (Join-Path (Join-Path 'target' $boardConfig.target) 'debug') 'CortexOS'
}
if ($Mode -eq 'timing-probe') {
    $imagePath = Join-Path (Join-Path (Join-Path 'target/timing-probe' $boardConfig.target) $Profile) 'cortexos-timing-probe'
}
if ($Mode -in @('app-isolation-probe','reference-fault-probe')) {
    $imagePath = Join-Path (Join-Path (Join-Path 'target/app-isolation-probe' $boardConfig.target) $Profile) 'cortexos-app-isolation-probe'
}
if ($Mode -eq 'context-probe') {
    $imagePath = Join-Path (Join-Path (Join-Path 'target/context-probe' $boardConfig.target) $Profile) 'cortexos-context-probe'
}
if ($Mode -eq 'startup-probe') {
    $imagePath = Join-Path (Join-Path (Join-Path 'target/startup-probe' $boardConfig.target) $Profile) 'cortexos-startup-probe'
}
if ($Mode -eq 'uart-deadline-probe') {
    $imagePath = Join-Path (Join-Path (Join-Path 'target/uart-deadline-probe' $boardConfig.target) $Profile) 'cortexos-uart-deadline-probe'
}

$meta = [ordered]@{
    board = $boardConfig.name
    feature = $boardConfig.feature
    target = $boardConfig.target
    chip = $boardConfig.chip
    profile = $Profile
    mode = $Mode
    timing_stage = $(if ($Mode -in @('protected-app-timing','protected-reference-timing')) { 'metric-hooks-experimental-unvalidated' } else { $null })
    timing_verified = $false
    runnable = (-not $linkOnly)
    flash_allowed = (-not $linkOnly)
    status = 'incomplete'
    stack_audit_python = $StackAuditPython
    mpu_case = $(if ($Mode -eq 'mpu-probe') { $MpuCase } else { $null })
    timing_case = $(if ($Mode -eq 'timing-probe') { $TimingCase } else { $null })
    svc_envelope = [bool]$SvcEnvelope
    svc_stages = [bool]$SvcStages
    lse_reference = [bool]$LseReference
    lse_prepared = [bool]$LsePrepared
    idle_read_diagnostic = $IdleReadDiagnostic
    app_actor = $(if ($Mode -in @('app-isolation-probe','reference-fault-probe')) { $AppActor } else { $null })
    fault_case = $(if ($Mode -in @('app-isolation-probe','reference-fault-probe')) { $FaultCase } else { $null })
    git_sha = $gitSha
    command = ('cargo ' + ($cargoArgs -join ' '))
    image = $imagePath
    output_dir = $outDir
}
if ($Mode -eq 'reference-fault-probe') { $meta['watchdog_policy'] = $WatchdogPolicy }
if ($Mode -eq 'context-probe') { $meta['context_case'] = $ContextCase }
if ($Mode -eq 'startup-probe') { $meta['startup_case'] = $StartupCase }
if ($Mode -eq 'uart-deadline-probe') { $meta['uart_deadline_case'] = $UartDeadlineCase }
if ($Mode -eq 'queue-cost-probe') { $meta['queue_cost_variant'] = $QueueCostVariant; $meta['svc_stages'] = $QueueCostVariant -ne 'control' }
$meta | ConvertTo-Json -Depth 4 | Set-Content -Path $metaPath -Encoding UTF8

Write-Host ("building board={0} profile={1} mode={2}" -f $boardConfig.name, $Profile, $Mode)
$stdoutPath = Join-Path $outDir 'build.stdout.log'
$stderrPath = Join-Path $outDir 'build.stderr.log'
$previousCase = $env:CORTEXOS_MPU_CASE
$previousTimingCase = $env:CORTEXOS_TIMING_CASE
$previousAppActor = $env:CORTEXOS_APP_PROBE_ACTOR
$previousAppCase = $env:CORTEXOS_APP_PROBE_CASE
$previousWatchdog = $env:CORTEXOS_APP_PROBE_WATCHDOG
$previousMap = $env:CORTEXOS_MAP_PATH
$previousIdleReadMode = $env:CORTEXOS_IDLE_READ_MODE
$previousContextCase = $env:CORTEXOS_CONTEXT_CASE
$previousStartupCase = $env:CORTEXOS_STARTUP_CASE
$previousUartDeadlineCase = $env:CORTEXOS_UART_DEADLINE_CASE
$mapPath = Join-Path $outDir 'CortexOS.map'
$inputs = @('Cargo.toml', 'Cargo.lock', 'build.rs', '.cargo/config.toml', 'scripts/config/board_profiles.json', 'scripts/lib/board_profiles.ps1', 'scripts/build/build_board.ps1', 'scripts/lib/mpu_layout_report.ps1')
$inputs += @('scripts/lib/stack_audit.py','scripts/lib/stack_audit_requirements.txt')
$inputs += 'scripts/lib/firmware_identity.ps1'
$inputs += @(Get-ChildItem -LiteralPath (Join-Path $repoRoot 'src') -Recurse -File | ForEach-Object { $_.FullName.Substring($repoRoot.Length + 1) })
$inputs += @(Get-ChildItem -LiteralPath (Join-Path $repoRoot 'memory') -File | ForEach-Object { $_.FullName.Substring($repoRoot.Length + 1) })
if ($Mode -eq 'timing-probe') {
    $inputs += @(Get-ChildItem -LiteralPath (Join-Path $repoRoot 'tests/fixtures/timing_probe') -Recurse -File | ForEach-Object { $_.FullName.Substring($repoRoot.Length + 1) })
}
if ($Mode -in @('app-isolation-probe','reference-fault-probe')) {
    $inputs += @(Get-ChildItem -LiteralPath (Join-Path $repoRoot 'tests/fixtures/app_isolation_probe') -Recurse -File | ForEach-Object { $_.FullName.Substring($repoRoot.Length + 1) })
}
if ($Mode -eq 'context-probe') {
    $inputs += @(Get-ChildItem -LiteralPath (Join-Path $repoRoot 'tests/fixtures/context_probe') -Recurse -File | ForEach-Object { $_.FullName.Substring($repoRoot.Length + 1) })
    $inputs += 'tests/qemu_mpu/src/fp_fixture.S'
    $inputs += @('tests/qemu_mpu/src/irq_fixture.S','tests/qemu_mpu/src/irq_case.rs')
}
if ($Mode -eq 'startup-probe') {
    $inputs += @(Get-ChildItem -LiteralPath (Join-Path $repoRoot 'tests/fixtures/startup_probe') -Recurse -File | ForEach-Object { $_.FullName.Substring($repoRoot.Length+1) })
}
if ($Mode -eq 'uart-deadline-probe') {
    $inputs += @(Get-ChildItem -LiteralPath (Join-Path $repoRoot 'tests/fixtures/uart_deadline_probe') -Recurse -File | ForEach-Object { $_.FullName.Substring($repoRoot.Length+1) })
    $inputs += 'tests/qemu_mpu/src/uart_deadline_case.rs'
}
$hashes = @($inputs | Sort-Object -Unique | ForEach-Object {
    [ordered]@{ path = $_; sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $repoRoot $_)).Hash }
})
$hashes | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $outDir 'source_hashes.json') -Encoding UTF8
$buildProcess = [Diagnostics.Process]::new()
$buildInfo = [Diagnostics.ProcessStartInfo]::new()
$buildInfo.FileName = (Get-Command cargo -CommandType Application -ErrorAction Stop).Source
$buildInfo.Arguments = $cargoArgs -join ' '
$buildInfo.WorkingDirectory = $repoRoot
$buildInfo.UseShellExecute = $false
$buildInfo.CreateNoWindow = $true
$buildInfo.RedirectStandardOutput = $true
$buildInfo.RedirectStandardError = $true
$buildProcess.StartInfo = $buildInfo
try {
    $env:CORTEXOS_MAP_PATH = $mapPath
    if ($IdleReadDiagnostic) { $env:CORTEXOS_IDLE_READ_MODE = $IdleReadDiagnostic }
    else { Remove-Item Env:CORTEXOS_IDLE_READ_MODE -ErrorAction SilentlyContinue }
    if ($Mode -eq 'context-probe') { $env:CORTEXOS_CONTEXT_CASE = $ContextCase }
    else { Remove-Item Env:CORTEXOS_CONTEXT_CASE -ErrorAction SilentlyContinue }
    if ($Mode -eq 'startup-probe') { $env:CORTEXOS_STARTUP_CASE = $StartupCase }
    else { Remove-Item Env:CORTEXOS_STARTUP_CASE -ErrorAction SilentlyContinue }
    if ($Mode -eq 'uart-deadline-probe') { $env:CORTEXOS_UART_DEADLINE_CASE = $UartDeadlineCase }
    else { Remove-Item Env:CORTEXOS_UART_DEADLINE_CASE -ErrorAction SilentlyContinue }
    if ($Mode -eq 'mpu-probe') { $env:CORTEXOS_MPU_CASE = $MpuCase }
    else { Remove-Item Env:CORTEXOS_MPU_CASE -ErrorAction SilentlyContinue }
    if ($Mode -eq 'timing-probe') { $env:CORTEXOS_TIMING_CASE = $TimingCase }
    else { Remove-Item Env:CORTEXOS_TIMING_CASE -ErrorAction SilentlyContinue }
    if ($Mode -in @('app-isolation-probe','reference-fault-probe')) {
        $env:CORTEXOS_APP_PROBE_ACTOR = $AppActor
        $env:CORTEXOS_APP_PROBE_CASE = $FaultCase
    } else {
        Remove-Item Env:CORTEXOS_APP_PROBE_ACTOR -ErrorAction SilentlyContinue
        Remove-Item Env:CORTEXOS_APP_PROBE_CASE -ErrorAction SilentlyContinue
    }
    if ($Mode -eq 'reference-fault-probe') { $env:CORTEXOS_APP_PROBE_WATCHDOG = $WatchdogPolicy }
    else { Remove-Item Env:CORTEXOS_APP_PROBE_WATCHDOG -ErrorAction SilentlyContinue }
    [void]$buildProcess.Start()
    $buildOut = $buildProcess.StandardOutput.ReadToEndAsync()
    $buildErr = $buildProcess.StandardError.ReadToEndAsync()
    # Wait for the cargo handle, not a PowerShell descendant-job lifetime.
    $buildProcess.WaitForExit()
    [IO.File]::WriteAllText($stdoutPath, $buildOut.GetAwaiter().GetResult())
    [IO.File]::WriteAllText($stderrPath, $buildErr.GetAwaiter().GetResult())
    $buildExitCode = $buildProcess.ExitCode
} finally {
    $buildProcess.Dispose()
    if ($null -eq $previousIdleReadMode) { Remove-Item Env:CORTEXOS_IDLE_READ_MODE -ErrorAction SilentlyContinue }
    else { $env:CORTEXOS_IDLE_READ_MODE = $previousIdleReadMode }
    if ($null -eq $previousMap) { Remove-Item Env:CORTEXOS_MAP_PATH -ErrorAction SilentlyContinue }
    else { $env:CORTEXOS_MAP_PATH = $previousMap }
    if ($null -eq $previousContextCase) { Remove-Item Env:CORTEXOS_CONTEXT_CASE -ErrorAction SilentlyContinue }
    else { $env:CORTEXOS_CONTEXT_CASE = $previousContextCase }
    if ($null -eq $previousStartupCase) { Remove-Item Env:CORTEXOS_STARTUP_CASE -ErrorAction SilentlyContinue }
    else { $env:CORTEXOS_STARTUP_CASE = $previousStartupCase }
    if ($null -eq $previousUartDeadlineCase) { Remove-Item Env:CORTEXOS_UART_DEADLINE_CASE -ErrorAction SilentlyContinue }
    else { $env:CORTEXOS_UART_DEADLINE_CASE = $previousUartDeadlineCase }
    if ($null -eq $previousCase) { Remove-Item Env:CORTEXOS_MPU_CASE -ErrorAction SilentlyContinue }
    else { $env:CORTEXOS_MPU_CASE = $previousCase }
    if ($null -eq $previousTimingCase) { Remove-Item Env:CORTEXOS_TIMING_CASE -ErrorAction SilentlyContinue }
    else { $env:CORTEXOS_TIMING_CASE = $previousTimingCase }
    if ($null -eq $previousAppActor) { Remove-Item Env:CORTEXOS_APP_PROBE_ACTOR -ErrorAction SilentlyContinue }
    else { $env:CORTEXOS_APP_PROBE_ACTOR = $previousAppActor }
    if ($null -eq $previousAppCase) { Remove-Item Env:CORTEXOS_APP_PROBE_CASE -ErrorAction SilentlyContinue }
    else { $env:CORTEXOS_APP_PROBE_CASE = $previousAppCase }
    if ($null -eq $previousWatchdog) { Remove-Item Env:CORTEXOS_APP_PROBE_WATCHDOG -ErrorAction SilentlyContinue }
    else { $env:CORTEXOS_APP_PROBE_WATCHDOG = $previousWatchdog }
}
if (Test-Path $stdoutPath) { Get-Content $stdoutPath | Tee-Object -FilePath $logPath -Append | Out-Null }
if (Test-Path $stderrPath) { Get-Content $stderrPath | Tee-Object -FilePath $logPath -Append | Out-Null }
if ($buildExitCode -ne 0) {
    $meta['status'] = 'failed'
    $meta['exit_code'] = $buildExitCode
    $meta | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $metaPath -Encoding UTF8
    exit $buildExitCode
}

foreach ($inputHash in $hashes) {
    if ((Get-FileHash -LiteralPath (Join-Path $repoRoot $inputHash.path) -Algorithm SHA256).Hash -ne $inputHash.sha256) {
        $meta['status'] = 'failed'
        $meta['error'] = "Source changed during build: $($inputHash.path)"
        $meta | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $metaPath -Encoding UTF8
        throw $meta.error
    }
}

$snapshot = Join-Path $outDir 'CortexOS.elf'
Copy-Item -LiteralPath (Join-Path $repoRoot $imagePath) -Destination $snapshot
$meta['snapshot'] = $snapshot
$meta['firmware_sha256'] = (Get-FileHash -Algorithm SHA256 -LiteralPath $snapshot).Hash
try {
    $identity = Read-FirmwareIdentity -Image $snapshot
    if ($null -eq $identity) { throw 'New firmware has no embedded identity' }
    Assert-FirmwareIdentity -Identity $identity -Board $boardConfig.name -Mode $Mode `
        -MpuCase $(if($Mode -eq 'mpu-probe'){$MpuCase}else{''}) `
        -TimingCase $(if($Mode -eq 'timing-probe'){$TimingCase}else{''}) `
        -AppActor $(if($Mode -in @('app-isolation-probe','reference-fault-probe')){$AppActor}else{''}) `
        -FaultCase $(if($Mode -in @('app-isolation-probe','reference-fault-probe')){$FaultCase}else{''}) `
        -WatchdogPolicy $(if($Mode -eq 'reference-fault-probe'){$WatchdogPolicy}else{''}) `
        -ContextCase $(if($Mode -eq 'context-probe'){$ContextCase}else{''}) `
        -StartupCase $(if($Mode -eq 'startup-probe'){$StartupCase}else{''}) `
        -UartDeadlineCase $(if($Mode -eq 'uart-deadline-probe'){$UartDeadlineCase}else{''})
    $meta['firmware_identity'] = $identity
    if ($Mode -eq 'queue-cost-probe' -and $identity.queue_cost_variant -ne $QueueCostVariant) { throw 'Queue cost variant identity mismatch' }
} catch {
    $meta['status'] = 'failed'; $meta['error'] = $_.Exception.Message
    $meta | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $metaPath -Encoding UTF8
    throw
}
if (-not (Test-Path -LiteralPath $mapPath)) { throw 'Linker did not produce the requested map file' }
$meta['map'] = $mapPath
$meta['map_sha256'] = (Get-FileHash -Algorithm SHA256 -LiteralPath $mapPath).Hash
if ($linkOnly) {
    . (Join-Path (Join-Path (Split-Path $scriptDir) 'lib') 'mpu_layout_report.ps1')
    try {
        $meta['layout_report'] = New-MpuLayoutReport -Elf $snapshot -Map $mapPath -OutputDirectory $outDir -StackAuditPython $StackAuditPython -Mode $Mode
    } catch {
        $meta['status'] = 'failed'
        $meta['error'] = $_.Exception.Message
        $meta | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $metaPath -Encoding UTF8
        throw
    }
}
$meta['status'] = 'passed'
$meta['exit_code'] = 0
$meta | ConvertTo-Json -Depth 4 | Set-Content -Path $metaPath -Encoding UTF8

Write-Host ("image: {0}" -f $imagePath)
Write-Host ("meta:  {0}" -f $metaPath)
Write-Host ("snapshot: {0}" -f $snapshot)
