param(
    [ValidateRange(0,31)][int[]]$Index = @(0,11,14,19,23,29,31),
    [ValidateSet('debug','release')][string]$Profile = 'debug',
    [ValidateRange(10,300)][int]$TimeoutSeconds = 60,
    [string]$WslDistribution = 'Ubuntu-24.04',
    [string]$Python = 'python'
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if ($Index.Count -eq 0 -or @($Index | Select-Object -Unique).Count -ne $Index.Count) { throw 'Unique case indexes required' }
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$run = Join-Path $root ('runs/queue-cost-qemu/{0}-{1}-{2}' -f (Get-Date -Format 'yyyyMMdd-HHmmss'),$Profile,([guid]::NewGuid().ToString('N').Substring(0,6)))
New-Item -ItemType Directory -Path $run | Out-Null
. (Join-Path $root 'scripts/lib/qemu_clock.ps1')
$clock = Get-MpuQemuClock -Mode instruction
$result = [ordered]@{status='incomplete';profile=$Profile;indexes=$Index;clock=$clock;hardware_performance_accepted=$false;steps=@();run=$run}
function Quote([string]$s) {
    if ($s -and $s -notmatch '[\s"]') { return $s }
    '"' + ($s -replace '(\\*)"', '$1$1\"' -replace '(\\+)$', '$1$1') + '"'
}
function Capture([string]$Exe,[string[]]$Arguments,[string]$Label,[int]$Seconds) {
    $info = [Diagnostics.ProcessStartInfo]::new()
    $info.FileName = (Get-Command $Exe -CommandType Application).Source
    $info.Arguments = ($Arguments | ForEach-Object { Quote $_ }) -join ' '
    $info.WorkingDirectory = $root
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $info.EnvironmentVariables['CORTEXOS_MPU_CASE'] = 'reference-app'
    $info.EnvironmentVariables['CORTEXOS_QEMU_MAP_PATH'] = Join-Path $run 'queue-cost.map'
    $p = [Diagnostics.Process]::new(); $p.StartInfo = $info
    try {
        [void]$p.Start()
        $stdout = $p.StandardOutput.ReadToEndAsync(); $stderr = $p.StandardError.ReadToEndAsync()
        $timeout = !$p.WaitForExit($Seconds * 1000)
        if ($timeout) { $p.Kill(); $p.WaitForExit() }
        $out = $stdout.GetAwaiter().GetResult(); $err = $stderr.GetAwaiter().GetResult()
        [IO.File]::WriteAllText((Join-Path $run "$Label.stdout.log"),$out)
        [IO.File]::WriteAllText((Join-Path $run "$Label.stderr.log"),$err)
        $step = [ordered]@{label=$Label;executable=$info.FileName;arguments=$Arguments;exit_code=$p.ExitCode;timed_out=$timeout}
        $result.steps += $step
        if ($out) { Write-Host $out.TrimEnd() }; if ($err) { Write-Host $err.TrimEnd() }
        if ($timeout -or $p.ExitCode -ne 0) { throw "Failed $Label (exit=$($p.ExitCode), timeout=$timeout)" }
        return $out + "`n" + $err
    } finally { $p.Dispose() }
}
try {
    $paths = @('Cargo.toml','Cargo.lock','.cargo/config.toml','scripts/test/run_queue_cost_qemu.ps1','scripts/test/queue_cost_report.py','scripts/lib/qemu_clock.ps1',
        'tests/qemu_mpu/Cargo.toml','tests/qemu_mpu/Cargo.lock','tests/qemu_mpu/build.rs','memory/f411-protected.x')
    $paths += @(Get-ChildItem -LiteralPath (Join-Path $root 'src') -Recurse -File | Where-Object { $_.Extension -in @('.rs','.S','.toml') } | ForEach-Object { $_.FullName.Substring($root.Length+1) })
    $paths += @(Get-ChildItem -LiteralPath (Join-Path $root 'tests/qemu_mpu/src') -File | ForEach-Object { $_.FullName.Substring($root.Length+1) })
    $hashes = @($paths | Sort-Object -Unique | ForEach-Object {
        $source = Join-Path $root $_; $dest = Join-Path $run "inputs/$_"
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $dest) | Out-Null
        Copy-Item -LiteralPath $source -Destination $dest
        [ordered]@{path=$_;sha256=(Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash}
    })
    $hashes | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $run 'source_hashes.json') -Encoding UTF8
    $null = Capture cargo @('--version') 'cargo-version' 15
    $null = Capture rustc @('--version','--verbose') 'rustc-version' 15
    $null = Capture wsl @('-d',$WslDistribution,'--exec','qemu-system-arm','--version') 'qemu-version' 15
    $args = @('build','--locked','--manifest-path','tests/qemu_mpu/Cargo.toml','--target','thumbv7em-none-eabihf',
        '--target-dir','runs/qemu-mpu-build','--bin','cortexos-qemu-reference','--no-default-features','--features','mpu-queue-cost')
    if ($Profile -eq 'release') { $args += '--release' }
    $null = Capture cargo $args 'build' 180
    $elf = Join-Path $run 'queue-cost.elf'
    Copy-Item -LiteralPath (Join-Path $root "runs/qemu-mpu-build/thumbv7em-none-eabihf/$Profile/cortexos-qemu-reference") -Destination $elf
    $result['firmware_sha256'] = (Get-FileHash -LiteralPath $elf -Algorithm SHA256).Hash
    $path = (Capture wsl @('-d',$WslDistribution,'--exec','wslpath','-u',$elf.Replace('\','/')) 'wslpath' 15).Trim()
    foreach ($i in $Index) {
        $log = Capture wsl (@('-d',$WslDistribution,'--exec','timeout','--signal=KILL',"${TimeoutSeconds}s",'qemu-system-arm',
            '-M','netduinoplus2','-nographic','-monitor','none','-serial','none','-semihosting-config',
            "enable=on,target=native,arg=queue-cost,arg=$i",'-kernel',$path) + @($clock.arguments)) "case-$i" ($TimeoutSeconds+10)
        [IO.File]::WriteAllText((Join-Path $run "case-$i.raw.log"),$log)
        $null = Capture $Python @('scripts/test/queue_cost_report.py',(Join-Path $run "case-$i.raw.log"),
            (Join-Path $run "case-$i.json"),'--qemu',"$i") "case-$i-check" 15
    }
    foreach ($h in $hashes) {
        if ((Get-FileHash -LiteralPath (Join-Path $root $h.path) -Algorithm SHA256).Hash -ne $h.sha256) { throw "Source changed: $($h.path)" }
    }
    $result.status = 'passed'
} catch {
    $result.status = 'failed'; $result['error'] = $_.Exception.Message
    throw
} finally {
    $result | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $run 'result.json') -Encoding UTF8
    Write-Host "Result: $run"
}
