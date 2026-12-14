param(
    [Parameter(Mandatory = $true)]
    [string]$Board,
    [switch]$F407168MHz,
    [ValidateSet('debug', 'release')]
    [string]$Profile = 'debug',
    [ValidateSet('app', 'bench', 'protected-reference', 'protected-bench', 'reference-fault-probe', 'context-probe', 'startup-probe', 'uart-deadline-probe')]
    [string]$Mode = 'app',
    [ValidateSet('command','rx','tx','health')][string]$AppActor = 'command',
    [ValidateSet('peer-read','peer-write','kernel','peripheral','guard','execute','stale-addresses','guard-stack','table-held','logger-held','uart-disabled')][string]$FaultCase = 'peer-read',
    [ValidateSet('disabled','enabled')][string]$WatchdogPolicy,
    [ValidateSet('fp-context','fp-denied','fp-revoked','irq-policy','irq-basic-aligned','irq-basic-padded','irq-fp-aligned','irq-fp-padded','pendsv-legal','pendsv-outside-stack')][string]$ContextCase,
    [ValidateSet('normal','late-primask','late-faultmask','late-basepri','late-svc','late-counter','late-interrupt','late-reload','late-source','late-irq')][string]$StartupCase,
    [ValidateSet('read-before','read-at','read-after','write-before','write-at','write-after','rx-ready-before','rx-ready-at','rx-ready-after','tx-ready-before','tx-ready-at','tx-ready-after')][string]$UartDeadlineCase
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = Split-Path -Parent (Split-Path -Parent $scriptDir)
. (Join-Path (Join-Path (Split-Path -Parent $scriptDir) 'lib') 'board_profiles.ps1')
. (Join-Path (Join-Path (Split-Path -Parent $scriptDir) 'lib') 'firmware_identity.ps1')

$boardConfig = Resolve-BoardConfig -Name $Board
$package = @{
    'app' = 'app-default'
    'bench' = 'app-bench'
    'protected-reference' = 'app-protected-ref'
    'protected-bench' = 'app-protected-bench'
}[$Mode]
$features = @($boardConfig.cargo_feature)
if ($F407168MHz) {
    if ($boardConfig.cargo_feature -ne 'f407') { throw 'F407168MHz requires F407' }
    $features += 'f407-168mhz'
}
if (($Mode -eq 'context-probe') -ne $PSBoundParameters.ContainsKey('ContextCase')) { throw 'context-probe requires an explicit ContextCase; other modes reject ContextCase' }
if (($Mode -eq 'startup-probe') -ne $PSBoundParameters.ContainsKey('StartupCase')) { throw 'startup-probe requires an explicit StartupCase; other modes reject StartupCase' }
if (($Mode -eq 'uart-deadline-probe') -ne $PSBoundParameters.ContainsKey('UartDeadlineCase')) { throw 'uart-deadline-probe requires an explicit UartDeadlineCase; other modes reject UartDeadlineCase' }
if ($Mode -ne 'reference-fault-probe' -and ($PSBoundParameters.ContainsKey('AppActor') -or $PSBoundParameters.ContainsKey('FaultCase'))) {
    throw 'AppActor/FaultCase require mode reference-fault-probe'
}
if ($Mode -eq 'reference-fault-probe') {
    if (!$PSBoundParameters.ContainsKey('WatchdogPolicy')) {
        throw 'reference-fault-probe requires explicit WatchdogPolicy and a reference actor'
    }
} elseif ($PSBoundParameters.ContainsKey('WatchdogPolicy')) {
    throw 'WatchdogPolicy requires mode reference-fault-probe'
}
if ($Mode -eq 'reference-fault-probe' -and $FaultCase -in @('table-held','logger-held','uart-disabled') -and
    ($AppActor -ne 'command' -or ($FaultCase -eq 'uart-disabled' -and $WatchdogPolicy -eq 'enabled'))) {
    throw 'Trusted boundary requires command; uart-disabled requires disabled watchdog'
}
if ($Mode -in @('bench','protected-reference','protected-bench')) {
    $capability = $Mode.Replace('-', '_')
    if ($boardConfig.supports.$capability -ne $true) {
        throw "board '$($boardConfig.name)' does not support mode '$Mode'"
    }
} elseif ($Mode -in @('reference-fault-probe','context-probe','startup-probe','uart-deadline-probe')) {
    if ($boardConfig.name -ne 'f411-nucleo' -or -not [bool]$boardConfig.supports.protected_reference) {
        throw "$Mode requires the supported F411 protection platform"
    }
    $features = @($boardConfig.feature, 'mpu-reference')
}

$cargoArgs = @(
    'build',
    '--locked',
    '--target', $boardConfig.target,
    '--no-default-features',
    '--features', ($features -join ',')
)
if ($package) { $cargoArgs += @('-p', $package) }
if ($Profile -eq 'release') {
    $cargoArgs += '--release'
}
if ($Mode -eq 'reference-fault-probe') {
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
if ($package) {
    $imagePath = Join-Path (Join-Path (Join-Path 'target' $boardConfig.target) $Profile) $package
}
if ($Mode -eq 'reference-fault-probe') {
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
    # Preserve the receipt schema consumed by the reference image validators.
    timing_case = $null
    timing_stage = $null
    timing_verified = $false
    runnable = $true
    flash_allowed = $true
    status = 'incomplete'
    mpu_case = $null
    app_actor = $(if ($Mode -eq 'reference-fault-probe') { $AppActor } else { $null })
    fault_case = $(if ($Mode -eq 'reference-fault-probe') { $FaultCase } else { $null })
    git_sha = $gitSha
    command = ('cargo ' + ($cargoArgs -join ' '))
    image = $imagePath
    output_dir = $outDir
}
if ($Mode -eq 'reference-fault-probe') { $meta['watchdog_policy'] = $WatchdogPolicy }
if ($Mode -eq 'context-probe') { $meta['context_case'] = $ContextCase }
if ($Mode -eq 'startup-probe') { $meta['startup_case'] = $StartupCase }
if ($Mode -eq 'uart-deadline-probe') { $meta['uart_deadline_case'] = $UartDeadlineCase }
$meta | ConvertTo-Json -Depth 4 | Set-Content -Path $metaPath -Encoding UTF8

Write-Host ("building board={0} profile={1} mode={2}" -f $boardConfig.name, $Profile, $Mode)
$stdoutPath = Join-Path $outDir 'build.stdout.log'
$stderrPath = Join-Path $outDir 'build.stderr.log'
$previousAppActor = $env:CORTEXOS_APP_PROBE_ACTOR
$previousAppCase = $env:CORTEXOS_APP_PROBE_CASE
$previousWatchdog = $env:CORTEXOS_APP_PROBE_WATCHDOG
$previousMap = $env:CORTEXOS_MAP_PATH
$previousContextCase = $env:CORTEXOS_CONTEXT_CASE
$previousStartupCase = $env:CORTEXOS_STARTUP_CASE
$previousUartDeadlineCase = $env:CORTEXOS_UART_DEADLINE_CASE
$mapPath = Join-Path $outDir 'CortexOS.map'
$inputs = @('Cargo.toml', 'Cargo.lock', '.cargo/config.toml', 'scripts/config/board_profiles.json', 'scripts/lib/board_profiles.ps1', 'scripts/build/build_board.ps1', 'scripts/lib/firmware_identity.ps1')
$inputs += @('scripts/lib/stack_audit.py','scripts/lib/stack_audit_requirements.txt')
if ($Mode -in @('reference-fault-probe','context-probe','uart-deadline-probe')) {
    $inputs += 'tests/fixtures/f411_memory.rs'
}
foreach ($dir in @('apps', 'crates')) {
    $inputs += @(Get-ChildItem -LiteralPath (Join-Path $repoRoot $dir) -Recurse -File | ForEach-Object { $_.FullName.Substring($repoRoot.Length + 1) })
}
$inputs += @(Get-ChildItem -LiteralPath (Join-Path $repoRoot 'memory') -File | ForEach-Object { $_.FullName.Substring($repoRoot.Length + 1) })
if ($Mode -eq 'reference-fault-probe') {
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
    if ($Mode -eq 'context-probe') { $env:CORTEXOS_CONTEXT_CASE = $ContextCase }
    else { Remove-Item Env:CORTEXOS_CONTEXT_CASE -ErrorAction SilentlyContinue }
    if ($Mode -eq 'startup-probe') { $env:CORTEXOS_STARTUP_CASE = $StartupCase }
    else { Remove-Item Env:CORTEXOS_STARTUP_CASE -ErrorAction SilentlyContinue }
    if ($Mode -eq 'uart-deadline-probe') { $env:CORTEXOS_UART_DEADLINE_CASE = $UartDeadlineCase }
    else { Remove-Item Env:CORTEXOS_UART_DEADLINE_CASE -ErrorAction SilentlyContinue }
    if ($Mode -eq 'reference-fault-probe') {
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
    if ($null -eq $previousMap) { Remove-Item Env:CORTEXOS_MAP_PATH -ErrorAction SilentlyContinue }
    else { $env:CORTEXOS_MAP_PATH = $previousMap }
    if ($null -eq $previousContextCase) { Remove-Item Env:CORTEXOS_CONTEXT_CASE -ErrorAction SilentlyContinue }
    else { $env:CORTEXOS_CONTEXT_CASE = $previousContextCase }
    if ($null -eq $previousStartupCase) { Remove-Item Env:CORTEXOS_STARTUP_CASE -ErrorAction SilentlyContinue }
    else { $env:CORTEXOS_STARTUP_CASE = $previousStartupCase }
    if ($null -eq $previousUartDeadlineCase) { Remove-Item Env:CORTEXOS_UART_DEADLINE_CASE -ErrorAction SilentlyContinue }
    else { $env:CORTEXOS_UART_DEADLINE_CASE = $previousUartDeadlineCase }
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
        -AppActor $(if($Mode -eq 'reference-fault-probe'){$AppActor}else{''}) `
        -FaultCase $(if($Mode -eq 'reference-fault-probe'){$FaultCase}else{''}) `
        -WatchdogPolicy $(if($Mode -eq 'reference-fault-probe'){$WatchdogPolicy}else{''}) `
        -ContextCase $(if($Mode -eq 'context-probe'){$ContextCase}else{''}) `
        -StartupCase $(if($Mode -eq 'startup-probe'){$StartupCase}else{''}) `
        -UartDeadlineCase $(if($Mode -eq 'uart-deadline-probe'){$UartDeadlineCase}else{''})
    $meta['firmware_identity'] = $identity
} catch {
    $meta['status'] = 'failed'; $meta['error'] = $_.Exception.Message
    $meta | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $metaPath -Encoding UTF8
    throw
}
if (-not (Test-Path -LiteralPath $mapPath)) { throw 'Linker did not produce the requested map file' }
$meta['map'] = $mapPath
$meta['map_sha256'] = (Get-FileHash -Algorithm SHA256 -LiteralPath $mapPath).Hash
$meta['status'] = 'passed'
$meta['exit_code'] = 0
$meta | ConvertTo-Json -Depth 4 | Set-Content -Path $metaPath -Encoding UTF8

Write-Host ("image: {0}" -f $imagePath)
Write-Host ("meta:  {0}" -f $metaPath)
Write-Host ("snapshot: {0}" -f $snapshot)
