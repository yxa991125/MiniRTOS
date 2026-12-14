param(
    [string]$Target = "x86_64-pc-windows-msvc",
    [string]$StackAuditPython,
    [switch]$ReferenceStartup
)

$ErrorActionPreference = "Stop"

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = Split-Path -Parent (Split-Path -Parent $scriptDir)
$manifest = Join-Path $repoRoot "host_tests/Cargo.toml"
if ($ReferenceStartup -and $StackAuditPython) { throw 'ReferenceStartup is an exclusive focused host-double suite' }
$run = Join-Path $repoRoot ("runs/host-tests/{0}-{1}" -f (Get-Date -Format 'yyyyMMdd-HHmmss'), ([guid]::NewGuid().ToString('N').Substring(0, 6)))
$null = New-Item -ItemType Directory -Force -Path $run
$info = New-Object System.Diagnostics.ProcessStartInfo
$info.FileName = (Get-Command cargo -ErrorAction Stop).Source
$info.Arguments = 'test --locked --manifest-path "' + $manifest + '" --target ' + $Target
if ($ReferenceStartup) { $info.Arguments += ' --features mpu-reference --test protected_startup' }
$info.WorkingDirectory = $repoRoot
$info.UseShellExecute = $false
$info.CreateNoWindow = $true
$info.RedirectStandardOutput = $true
$info.RedirectStandardError = $true
$info.EnvironmentVariables['CARGO_TARGET_DIR'] = Join-Path $repoRoot 'runs/host-tests-build'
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
    $sources = @(
        'host_tests/Cargo.toml', 'host_tests/Cargo.lock', 'scripts/test/run_host_tests.ps1'
        'crates/cortexos-arch-cm/Cargo.toml', 'crates/cortexos-types/Cargo.toml', 'crates/cortexos-core/Cargo.toml'
        'crates/cortexos-isolation/Cargo.toml', 'crates/cortexos-services/Cargo.toml'
        foreach ($dir in @('apps','crates','host_tests/tests','tests/qemu_mpu/src','tests/fixtures/context_probe/src','tests/fixtures/app_isolation_probe/src','tests/fixtures/startup_probe/src','tests/fixtures/uart_deadline_probe/src')) {
            Get-ChildItem -LiteralPath (Join-Path $repoRoot $dir) -Recurse -File |
                Where-Object { $_.Extension -in @('.rs','.S') } |
                ForEach-Object { $_.FullName.Substring($repoRoot.Length + 1).Replace('\','/') }
        }
        'tests/fixtures/app_isolation_probe/build.rs'
    )
    $metadata = [ordered]@{ command = $info.FileName + ' ' + $info.Arguments; target = $Target; exit_code = $code;
        suite = $(if ($ReferenceStartup) { 'reference-startup-host-doubles' } else { 'full-host' }); hardware_access = $false;
        stack_audit=$stackAudit;
        rustc = (& rustc --version); commit = (& git -C $repoRoot rev-parse HEAD);
        sources = @(($sources + @('scripts/lib/stack_audit.py','scripts/lib/stack_audit_requirements.txt','tests/stack_audit/test_stack_audit.py','tests/stack_audit/fixture.S','tests/stack_audit/noreturn.c')) | ForEach-Object { [ordered]@{ path = $_; sha256 = (Get-FileHash -LiteralPath (Join-Path $repoRoot $_) -Algorithm SHA256).Hash } }) }
    $metadata | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $run 'result.json') -Encoding UTF8
    $process.Dispose()
    Write-Host "Artifacts: $run"
}
exit $code
