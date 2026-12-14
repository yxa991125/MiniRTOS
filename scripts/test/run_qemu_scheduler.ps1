param(
    [ValidateSet("characterize", "contract")]
    [string]$Mode = "characterize",
    [string]$Qemu = "qemu-system-arm",
    [string]$WslDistribution = "",
    [ValidateRange(5, 600)]
    [int]$TimeoutSeconds = 30,
    [switch]$Release
)

$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$runDir = Join-Path $repoRoot ("runs/qemu-scheduler/{0}-{1}-{2}" -f (Get-Date -Format "yyyyMMdd-HHmmss"), $Mode, ([guid]::NewGuid().ToString("N").Substring(0, 6)))
$null = New-Item -ItemType Directory -Path $runDir -Force

function Quote-Argument([string]$Value) {
    if ($Value -and $Value -notmatch '[\s"]') { return $Value }
    '"' + ($Value -replace '(\\*)"', '$1$1\"' -replace '(\\+)$', '$1$1') + '"'
}

function Invoke-Captured([string]$Executable, [string[]]$Arguments, [string]$Label, [int]$Limit) {
    $info = New-Object System.Diagnostics.ProcessStartInfo
    $info.FileName = $Executable
    $info.Arguments = ($Arguments | ForEach-Object { Quote-Argument $_ }) -join " "
    $info.WorkingDirectory = $repoRoot
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $process = New-Object System.Diagnostics.Process
    $process.StartInfo = $info
    try {
        if (-not $process.Start()) { throw "Could not start $Executable" }
        $stdout = $process.StandardOutput.ReadToEndAsync()
        $stderr = $process.StandardError.ReadToEndAsync()
        $timedOut = -not $process.WaitForExit($Limit * 1000)
        if ($timedOut) {
            $process.Kill()
            $process.WaitForExit()
        }
        $out = $stdout.GetAwaiter().GetResult()
        $err = $stderr.GetAwaiter().GetResult()
        [IO.File]::WriteAllText((Join-Path $runDir "$Label.stdout.log"), $out)
        [IO.File]::WriteAllText((Join-Path $runDir "$Label.stderr.log"), $err)
        if ($out) { Write-Host $out.TrimEnd() }
        if ($err) { Write-Host $err.TrimEnd() }
        return [pscustomobject]@{
            executable = $Executable; arguments = $Arguments
            exit_code = $process.ExitCode; timed_out = $timedOut
            stdout = $out; stderr = $err
        }
    } finally {
        $process.Dispose()
    }
}

$metadata = [ordered]@{
    mode = $Mode
    profile = $(if ($Release) { "release" } else { "debug" })
    machine = "netduinoplus2"
    target = "thumbv7em-none-eabihf"
    started_at = (Get-Date).ToString("o")
    source_commit = (& git -C $repoRoot rev-parse HEAD)
    status = "incomplete"
    wsl_distribution = $WslDistribution
}
$exitCode = 2
try {
    $cargo = (Get-Command cargo -ErrorAction Stop).Source
    $rustc = (Get-Command rustc -ErrorAction Stop).Source
    $metadata.rustc = (Invoke-Captured $rustc @("--version") "rustc-version" 15).stdout.Trim()
    $prefix = @()
    $runner = $Qemu
    if ($WslDistribution) {
        $runner = (Get-Command wsl -ErrorAction Stop).Source
        $prefix = @("-d", $WslDistribution, "--exec")
        $version = Invoke-Captured $runner ($prefix + @($Qemu, "--version")) "qemu-version" 30
    } else {
        $runner = (Get-Command $Qemu -ErrorAction Stop).Source
        $version = Invoke-Captured $runner @("--version") "qemu-version" 15
    }
    if ($version.timed_out -or $version.exit_code -ne 0) { throw "QEMU version probe failed" }
    $metadata.qemu_version = $version.stdout.Trim()

    $targetDir = Join-Path $runDir "build"
    $buildArgs = @("build", "--locked", "--manifest-path", (Join-Path $repoRoot "tests/qemu_scheduler/Cargo.toml"),
        "--target", $metadata.target, "--target-dir", $targetDir)
    if ($Mode -eq "contract") { $buildArgs += @("--features", "contract") }
    if ($Release) { $buildArgs += "--release" }
    $build = Invoke-Captured $cargo $buildArgs "build" 180
    $metadata.build = $build
    if ($build.timed_out -or $build.exit_code -ne 0) { throw "QEMU test firmware build failed" }

    $elf = Join-Path $targetDir "$($metadata.target)/$($metadata.profile)/cortexos-qemu-scheduler"
    $metadata.firmware_sha256 = (Get-FileHash -LiteralPath $elf -Algorithm SHA256).Hash
    $metadata.sources = @(
        "src/task/context.rs",
        "crates/cortexos-core/Cargo.toml", "crates/cortexos-types/Cargo.toml",
        "crates/cortexos-isolation/Cargo.toml", "crates/cortexos-services/Cargo.toml",
        "crates/cortexos-isolation/src/lib.rs", "crates/cortexos-services/src/lib.rs",
        "crates/cortexos-services/src/log.rs", "crates/cortexos-services/src/monitor.rs",
        "crates/cortexos-types/src/backend.rs", "crates/cortexos-types/src/uart.rs",
        "crates/cortexos-core/src/lib.rs", "crates/cortexos-core/src/task/mod.rs",
        "crates/cortexos-core/src/task/scheduler.rs", "crates/cortexos-core/src/task/tcb.rs",
        "crates/cortexos-core/src/task/scheduler/fixture.rs", "crates/cortexos-core/src/timer/mod.rs",
        "crates/cortexos-core/src/timer/systick.rs", "crates/cortexos-core/src/timer/soft_timer.rs",
        "crates/cortexos-types/src/task_state.rs", "crates/cortexos-types/src/domain.rs",
        "crates/cortexos-types/src/diagnostics.rs", "crates/cortexos-types/src/trace.rs",
        "crates/cortexos-arch-cm/Cargo.toml", "crates/cortexos-arch-cm/build.rs",
        "crates/cortexos-arch-cm/asm/boot.S", "crates/cortexos-arch-cm/asm/pendsv.S",
        "crates/cortexos-arch-cm/src/lib.rs", "crates/cortexos-arch-cm/src/critical.rs",
        "crates/cortexos-arch-cm/src/startup.rs", "crates/cortexos-types/src/startup_config.rs",
        "crates/cortexos-types/src/task_frame.rs",
        "crates/cortexos-core/src/sync/mod.rs", "crates/cortexos-core/src/sync/semaphore.rs",
        "crates/cortexos-core/src/sync/mutex.rs", "crates/cortexos-core/src/sync/event.rs",
        "src/arch/cortex_m/startup.rs", "src/arch/cortex_m/startup_config.rs",
        "src/arch/cortex_m/task_frame.rs",
        "tests/qemu_scheduler/src/main.rs", "tests/qemu_scheduler/src/validation.rs",
        "tests/qemu_scheduler/src/trusted_sync.rs",
        "tests/qemu_scheduler/Cargo.toml", "tests/qemu_scheduler/Cargo.lock",
        "tests/qemu_scheduler/build.rs", "tests/qemu_scheduler/memory.x",
        ".cargo/config.toml", "scripts/test/run_qemu_scheduler.ps1"
    ) | ForEach-Object {
        [pscustomobject]@{ path = $_; sha256 = (Get-FileHash -LiteralPath (Join-Path $repoRoot $_) -Algorithm SHA256).Hash }
    }
    if ($WslDistribution) {
        $pathResult = Invoke-Captured $runner ($prefix + @("wslpath", "-a", "-u", $elf.Replace('\', '/'))) "wslpath" 15
        if ($pathResult.exit_code -ne 0) { throw "Could not translate firmware path" }
        $elf = $pathResult.stdout.Trim()
    }
    $qemuArgs = @("-M", $metadata.machine, "-nographic", "-monitor", "none", "-serial", "none",
        "-semihosting-config", "enable=on,target=native", "-kernel", $elf)
    if ($WslDistribution) {
        # Linux timeout also terminates QEMU if the Windows WSL launcher is interrupted.
        $qemuArgs = $prefix + @("timeout", "--signal=KILL", "${TimeoutSeconds}s", $Qemu) + $qemuArgs
    }
    $result = Invoke-Captured $runner $qemuArgs "qemu" ($TimeoutSeconds + 10)
    $metadata.execution = $result
    $output = $result.stdout + "`n" + $result.stderr
    $summary = [regex]::Match($output, "SUMMARY mode=$Mode deterministic=(\d+) live=1 contract_gaps=(\d+)")
    if ($result.timed_out -or -not $summary.Success -or $output -match "FAIL panic:|fault:") {
        throw "Firmware did not complete cleanly; see QEMU logs"
    }
    if ([regex]::Matches($output, '(?m)^PASS soft-timer-queue fifo=32 reentrant=2\r?$').Count -ne 1) {
        throw 'Production soft-timer queue callback validation did not complete'
    }
    $metadata.soft_timer_callback_cases = 1
    if ([regex]::Matches($output, '(?m)^PASS live-soft-timer systick=1 thread-callback=1\r?$').Count -ne 1) {
        throw 'Production SysTick-to-thread soft-timer validation did not complete'
    }
    $metadata.live_soft_timer_cases = 1
    $trustedCases = @('semaphore-poll-capacity', 'semaphore-blocked-grant', 'semaphore-expired-before-grant',
        'semaphore-timeout-removes-waiter', 'event-manual-reset-capacity', 'event-set-clear-before-resume',
        'event-expired-before-set', 'event-timeout-removes-waiter', 'mutex-ownership-and-irq-lock',
        'mutex-priority-inheritance-handoff', 'mutex-expired-before-handoff', 'mutex-timeout-removes-boost')
    foreach ($name in $trustedCases) {
        if ([regex]::Matches($output, ('(?m)^PASS trusted-sync ' + [regex]::Escape($name) + '\r?$')).Count -ne 1) {
            throw "Trusted synchronization case did not complete exactly once: $name"
        }
    }
    if ([regex]::Matches($output, '(?m)^SUMMARY trusted-sync cases=12 completed=12\r?$').Count -ne 1) {
        throw 'Trusted synchronization compatibility summary is missing'
    }
    $metadata.trusted_sync_cases = $trustedCases
    $wakeupCases = @('higher', 'equal-with-peer', 'lower', 'lower-with-peer',
        'equal-existing-pendsv', 'lower-existing-pendsv')
    foreach ($name in $wakeupCases) {
        if ([regex]::Matches($output, ('(?m)^PASS trusted-wakeup ' + [regex]::Escape($name) + '\r?$')).Count -ne 1) {
            throw "Trusted wakeup case did not pass exactly once: $name"
        }
    }
    $metadata.trusted_wakeup_cases = $wakeupCases
    $metadata.deterministic_cases = [int]$summary.Groups[1].Value
    if ($metadata.deterministic_cases -ne 13) { throw "Unexpected deterministic test count" }
    $metadata.contract_gaps = [int]$summary.Groups[2].Value
    $expectedCode = if ($Mode -eq "contract" -and $metadata.contract_gaps -gt 0) { 1 } else { 0 }
    if ($result.exit_code -ne $expectedCode) { throw "Unexpected QEMU exit code: $($result.exit_code)" }
    $metadata.status = if ($expectedCode -eq 1) { "contract-not-satisfied" } else { "passed" }
    $exitCode = $expectedCode
} catch {
    $metadata.status = "error"
    $metadata.error = $_.Exception.Message
    Write-Host "ERROR: $($_.Exception.Message)"
} finally {
    $metadata.finished_at = (Get-Date).ToString("o")
    $metadata | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $runDir "result.json") -Encoding UTF8
    Write-Host "Artifacts: $runDir"
}
exit $exitCode
