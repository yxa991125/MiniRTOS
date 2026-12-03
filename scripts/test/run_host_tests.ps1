param(
    [string]$Target = "x86_64-pc-windows-msvc",
    [string]$StackAuditPython,
    [switch]$TimingStartup,
    [switch]$ReferenceStartup,
    [switch]$TimingReference,
    [switch]$TimingLseBoard,
    [switch]$TimingWindowWitness
)

$ErrorActionPreference = "Stop"

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = Split-Path -Parent (Split-Path -Parent $scriptDir)
$manifest = Join-Path $repoRoot "host_tests/Cargo.toml"
if ($TimingWindowWitness -and ($TimingStartup -or $ReferenceStartup -or $TimingReference -or $TimingLseBoard -or $StackAuditPython)) { throw 'TimingWindowWitness is an exclusive focused session/command suite' }
if ($TimingStartup -and $StackAuditPython) { throw 'TimingStartup is a focused host-double suite; run stack audit with the full suite' }
if ($ReferenceStartup -and ($TimingStartup -or $StackAuditPython)) { throw 'ReferenceStartup is an exclusive focused host-double suite' }
if ($TimingReference -and ($TimingStartup -or $ReferenceStartup -or $StackAuditPython)) { throw 'TimingReference is an exclusive focused capture-contract suite' }
if ($TimingLseBoard -and ($TimingStartup -or $ReferenceStartup -or $TimingReference -or $StackAuditPython)) { throw 'TimingLseBoard is an exclusive focused accounting suite' }
$run = Join-Path $repoRoot ("runs/host-tests/{0}-{1}" -f (Get-Date -Format 'yyyyMMdd-HHmmss'), ([guid]::NewGuid().ToString('N').Substring(0, 6)))
$null = New-Item -ItemType Directory -Force -Path $run
$info = New-Object System.Diagnostics.ProcessStartInfo
$info.FileName = (Get-Command cargo -ErrorAction Stop).Source
$info.Arguments = 'test --locked --manifest-path "' + $manifest + '" --target ' + $Target
if ($TimingStartup) { $info.Arguments += ' --features mpu-timing --test protected_startup' }
if ($ReferenceStartup) { $info.Arguments += ' --features mpu-reference --test protected_startup' }
if ($TimingReference) { $info.Arguments += ' --test timing_reference_contract --test timing_reference_packet --test firmware_identity' }
if ($TimingLseBoard) { $info.Arguments += ' --features lse-reference --test timing_state --test f411_lse_state' }
if ($TimingWindowWitness) { $info.Arguments += ' --features mpu-lse-prepared --test timing_window_witness --test command_worker' }
$info.WorkingDirectory = $repoRoot
$info.UseShellExecute = $false
$info.CreateNoWindow = $true
$info.RedirectStandardOutput = $true
$info.RedirectStandardError = $true
$info.EnvironmentVariables['CARGO_TARGET_DIR'] = Join-Path $repoRoot 'runs/host-tests-build'
if ($TimingReference) { $info.EnvironmentVariables['CORTEXOS_REFERENCE_PACKET_PATH'] = Join-Path $run 'reference-packet.bin' }
$process = New-Object System.Diagnostics.Process
$process.StartInfo = $info
$code = 2
$stackAudit = $null
try {
    $null = $process.Start()
    $outTask = $process.StandardOutput.ReadToEndAsync()
    $errTask = $process.StandardError.ReadToEndAsync()
    if (-not $process.WaitForExit(180000)) { $process.Kill(); $process.WaitForExit(); throw 'Host tests timed out' }
    $out = $outTask.GetAwaiter().GetResult()
    $err = $errTask.GetAwaiter().GetResult()
    [IO.File]::WriteAllText((Join-Path $run 'stdout.log'), $out)
    [IO.File]::WriteAllText((Join-Path $run 'stderr.log'), $err)
    Write-Host $out.TrimEnd()
    Write-Host $err.TrimEnd()
    $code = $process.ExitCode
    if ($code -eq 0 -and $StackAuditPython) {
        $python = (Get-Command $StackAuditPython -CommandType Application -ErrorAction Stop).Source
        $test = Join-Path $repoRoot 'tests/stack_audit/test_stack_audit.py'
        $stackDirectory = Join-Path $run 'stack-audit'
        $args = @('"' + $test + '"', '--output', '"' + $stackDirectory + '"')
        $child = Start-Process -FilePath $python -ArgumentList $args -WorkingDirectory $repoRoot -NoNewWindow -Wait -PassThru -RedirectStandardOutput (Join-Path $run 'stack-audit.stdout.log') -RedirectStandardError (Join-Path $run 'stack-audit.stderr.log')
        $code = $child.ExitCode
        $stackAudit = [ordered]@{python=$python;command=($python + ' ' + ($args -join ' '));exit_code=$code;output=$stackDirectory}
        Write-Host "Stack audit exit=$code output=$stackDirectory"
    }
} finally {
    $sources = @('src/firmware_identity.rs','host_tests/tests/firmware_identity.rs',
        'src/timing_window_witness.rs','host_tests/tests/timing_window_witness.rs',
        'tests/fixtures/context_probe/src/contract.rs','host_tests/tests/context_probe_contract.rs',
        'tests/qemu_mpu/src/reference_case.rs', 'host_tests/tests/reference_cases.rs',
        'tests/qemu_mpu/src/reference_preflight_cases.rs', 'host_tests/tests/reference_preflight_cases.rs',
        'tests/fixtures/timing_probe/src/contract.rs','host_tests/tests/timing_probe_contract.rs',
        'tests/fixtures/timing_probe/src/reference_contract.rs','host_tests/tests/timing_reference_contract.rs',
        'tests/fixtures/timing_probe/src/reference_packet.rs','host_tests/tests/timing_reference_packet.rs',
        'tests/fixtures/app_isolation_probe/src/contract.rs','host_tests/tests/app_isolation_contract.rs',
        'host_tests/tests/reference_boundary_bindings.rs','tests/fixtures/app_isolation_probe/src/main.rs',
        'tests/fixtures/app_isolation_probe/src/task_boundary.rs','tests/fixtures/app_isolation_probe/src/sync_boundary.rs',
        'tests/fixtures/app_isolation_probe/src/log_boundary.rs','tests/fixtures/app_isolation_probe/src/trusted_boundary.rs',
        'tests/fixtures/app_isolation_probe/build.rs',
        'src/task/timing_state.rs','host_tests/tests/timing_state.rs',
        'src/task/timing_window.rs','host_tests/tests/timing_window.rs',
        'src/bsp/f411_timing_config.rs','host_tests/tests/timing_clock.rs',
        'src/bsp/f411_lse_state.rs','host_tests/tests/f411_lse_state.rs',
        'src/bsp/f411_lse_prepare_state.rs','host_tests/tests/f411_lse_prepare.rs',
        'src/arch/cortex_m/timing_epoch.rs','host_tests/tests/timing_epoch.rs',
        'src/task/domain.rs', 'src/task/service_policy.rs', 'src/arch/cortex_m/mpu_region.rs', 'src/app_protocol.rs', 'src/cnc_gcode.rs', 'src/ipc/ringbuf_core.rs',
        'src/ipc/rx_stream.rs', 'host_tests/tests/rx_stream.rs',
        'src/bsp/f411_rx_errors.rs', 'host_tests/tests/f411_rx_errors.rs',
        'src/task/rx_latency_state.rs', 'host_tests/tests/rx_latency.rs',
        'src/ipc/rx_spsc.rs', 'host_tests/tests/rx_spsc.rs', 'host_tests/tests/debug_pressure_capacity.rs',
        'src/task/image.rs', 'src/app_state.rs', 'src/cnc_state.rs', 'host_tests/tests/task_images.rs',
        'src/task/fault.rs', 'src/task/fault_text.rs', 'host_tests/tests/fault_text.rs', 'src/arch/cortex_m/fault_state.rs', 'src/bsp/f411_fault_uart.rs', 'host_tests/tests/fault_records.rs',
        'tests/qemu_mpu/src/fault_case.rs', 'host_tests/tests/fault_cases.rs',
        'tests/qemu_mpu/src/irq_case.rs', 'host_tests/tests/irq_context.rs',
        'tests/qemu_mpu/src/snapshot_context_case.rs','host_tests/tests/snapshot_context_cases.rs',
        'tests/qemu_mpu/src/data_context_case.rs','host_tests/tests/data_context_cases.rs',
        'tests/qemu_mpu/src/data_error_case.rs','host_tests/tests/data_error_cases.rs',
        'src/task/wait.rs', 'host_tests/tests/wait_records.rs',
        'src/task/syscall_abi.rs', 'src/task/user_buffer.rs', 'host_tests/tests/syscall_abi.rs',
        'src/task/message.rs', 'host_tests/tests/message_channels.rs',
        'src/task/rpc.rs', 'host_tests/tests/rpc_routes.rs',
        'src/cnc_engine.rs', 'src/cnc_rpc.rs', 'src/cnc_sender.rs', 'host_tests/tests/sender_business.rs', 'host_tests/tests/sender_legacy.rs',
        'src/task/uart.rs', 'host_tests/tests/uart_services.rs',
        'src/output.rs', 'src/output_services.rs', 'host_tests/tests/output_records.rs',
        'src/task/health.rs', 'host_tests/tests/health_services.rs',
        'src/task/stack_sample.rs', 'host_tests/tests/stack_samples.rs',
        'src/arch/cortex_m/msp_state.rs', 'host_tests/tests/msp_layout.rs',
        'src/rx_stats.rs', 'src/rx_stats_services.rs', 'host_tests/tests/rx_statistics.rs',
        'src/health_worker.rs', 'src/health_worker_services.rs', 'host_tests/tests/health_worker.rs',
        'src/tx_worker.rs', 'src/tx_worker_services.rs', 'host_tests/tests/tx_worker.rs',
        'src/sender_worker.rs', 'src/sender_worker_services.rs', 'host_tests/tests/sender_worker.rs',
        'src/rx_worker.rs', 'src/rx_worker_services.rs', 'host_tests/tests/rx_worker.rs',
        'src/command_worker.rs', 'src/command_worker_services.rs', 'src/command_output.rs', 'host_tests/tests/command_worker.rs',
        'src/protected_app_config.rs', 'host_tests/tests/protected_app_config.rs',
        'src/reference_app_config.rs', 'host_tests/tests/reference_app_config.rs',
        'tests/qemu_mpu/src/reference_authorization_case.rs',
        'src/reference_app.rs', 'src/reference_boot.rs', 'host_tests/tests/reference_boot.rs',
        'src/protected_startup.rs', 'host_tests/tests/protected_startup.rs',
        'src/bsp/f411_boot_banner.rs', 'host_tests/tests/f411_boot_banner.rs',
        'tests/qemu_mpu/src/startup_case.rs', 'host_tests/tests/startup_cases.rs',
        'tests/qemu_mpu/src/joint_load_program.rs','host_tests/tests/joint_load.rs',
        'tests/qemu_mpu/src/baseline_ack_program.rs','host_tests/tests/baseline_ack.rs',
        'tests/qemu_mpu/src/capacity_program.rs', 'host_tests/tests/sender_capacity_program.rs',
        'tests/qemu_mpu/src/bridge_program.rs',
        'tests/qemu_mpu/src/slow_tx_program.rs',
        'tests/qemu_mpu/src/output_fairness_program.rs',
        'tests/qemu_mpu/src/uart_deadline_case.rs',
        'host_tests/tests/uart_wrap_cases.rs',
        'tests/qemu_mpu/src/uart_pressure_case.rs','host_tests/tests/uart_pressure_cases.rs',
        'tests/qemu_mpu/src/queue_pressure_case.rs','host_tests/tests/queue_pressure_cases.rs',
        'tests/qemu_mpu/src/rpc_reply_pressure_case.rs','host_tests/tests/rpc_reply_pressure_cases.rs',
        'tests/qemu_mpu/src/rpc_submit_pressure_case.rs','host_tests/tests/rpc_submit_pressure_cases.rs',
        'tests/qemu_mpu/src/wait_pressure_case.rs','host_tests/tests/wait_pressure_cases.rs',
        'tests/qemu_mpu/src/output_pressure_case.rs','host_tests/tests/output_pressure_cases.rs',
        'tests/qemu_mpu/src/reference_pressure_case.rs','host_tests/tests/reference_pressure_cases.rs',
        'tests/qemu_mpu/src/reference_rpc_late_case.rs','host_tests/tests/reference_rpc_late.rs',
        'tests/qemu_mpu/src/reference_isolation_case.rs','host_tests/tests/reference_isolation_cases.rs',
        'tests/fixtures/uart_deadline_probe/src/contract.rs','tests/fixtures/uart_deadline_probe/src/output.rs',
        'host_tests/tests/native_uart_deadline.rs',
        'tests/qemu_mpu/src/queue_wrap_case.rs', 'host_tests/tests/queue_wrap_cases.rs',
        'tests/qemu_mpu/src/wait_wrap_case.rs', 'host_tests/tests/wait_wrap_cases.rs',
        'tests/qemu_mpu/src/uart_multi_case.rs','host_tests/tests/uart_multi_cases.rs',
        'tests/qemu_mpu/src/normal_abi_cases.rs',
        'tests/qemu_mpu/src/normal_snapshot_cases.rs',
        'tests/qemu_mpu/src/normal_rpc_cases.rs',
        'tests/qemu_mpu/src/normal_io_cases.rs',
        'tests/qemu_mpu/src/normal_scalar_cases.rs',
        'src/timer/systick.rs',
        'tests/qemu_mpu/src/case_kind.rs',
        'tests/qemu_mpu/src/rpc_deadline_case.rs', 'host_tests/tests/rpc_wrap.rs',
        'tests/qemu_mpu/src/rpc_accept_case.rs', 'host_tests/tests/rpc_accept_cases.rs',
        'tests/qemu_mpu/src/rpc_submit_case.rs', 'host_tests/tests/rpc_submit_cases.rs',
        'tests/qemu_mpu/src/trusted_stack.rs', 'host_tests/tests/trusted_fixture_stack.rs',
        'src/arch/cortex_m/startup_config.rs', 'host_tests/tests/startup_config.rs', 'src/bsp/f411_interrupt_policy.rs',
        'src/arch/cortex_m/task_frame.rs', 'host_tests/tests/task_frames.rs', 'host_tests/tests/pendsv_bounds.rs',
        'tests/qemu_mpu/src/domain_case.rs', 'host_tests/tests/domain_matrix_config.rs',
        'src/cnc_output.rs', 'host_tests/tests/cnc_output.rs',
        'host_tests/Cargo.toml', 'host_tests/Cargo.lock', 'host_tests/tests/protection_model.rs', 'host_tests/tests/service_policy.rs', 'host_tests/tests/protocol_and_ringbuf.rs', 'scripts/test/run_host_tests.ps1')
    $sources += @('tests/fixtures/startup_probe/src/contract.rs','host_tests/tests/startup_probe_contract.rs',
        'src/timer/soft_timer.rs','host_tests/tests/soft_timers.rs')
    $metadata = [ordered]@{ command = $info.FileName + ' ' + $info.Arguments; target = $Target; exit_code = $code;
        suite = $(if ($TimingStartup) { 'timing-startup-host-doubles' } elseif ($ReferenceStartup) { 'reference-startup-host-doubles' } elseif ($TimingReference) { 'timing-reference-contract' } elseif ($TimingLseBoard) { 'timing-lse-board-accounting' } elseif ($TimingWindowWitness) { 'timing-window-witness-command' } else { 'full-host' }); hardware_access = $false;
        stack_audit=$stackAudit;
        reference_packet=$(if ($TimingReference -and (Test-Path -LiteralPath (Join-Path $run 'reference-packet.bin'))) { [ordered]@{path=(Join-Path $run 'reference-packet.bin');sha256=(Get-FileHash -LiteralPath (Join-Path $run 'reference-packet.bin') -Algorithm SHA256).Hash;synthetic_host_data=$true} } else { $null });
        rustc = (& rustc --version); commit = (& git -C $repoRoot rev-parse HEAD);
        sources = @(($sources + @('scripts/lib/stack_audit.py','scripts/lib/stack_audit_requirements.txt','tests/stack_audit/test_stack_audit.py','tests/stack_audit/fixture.S','tests/stack_audit/noreturn.c')) | ForEach-Object { [ordered]@{ path = $_; sha256 = (Get-FileHash -LiteralPath (Join-Path $repoRoot $_) -Algorithm SHA256).Hash } }) }
    $metadata | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $run 'result.json') -Encoding UTF8
    $process.Dispose()
    Write-Host "Artifacts: $run"
}
exit $code
