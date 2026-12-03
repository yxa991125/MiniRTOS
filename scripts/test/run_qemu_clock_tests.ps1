Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
$root=(Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
Set-Location -LiteralPath $root
. "$root/scripts/lib/qemu_clock.ps1"
$run=Join-Path $root ('runs/qemu-clock-tests/'+(Get-Date -Format yyyyMMdd-HHmmss)+'-'+[guid]::NewGuid().ToString('N').Substring(0,6))
[void][IO.Directory]::CreateDirectory($run)
$checks=[Collections.Generic.List[object]]::new()
function Require($value,$message){if(!$value){throw $message}}
function Check($name,[scriptblock]$body) {
    try {& $body;$checks.Add([ordered]@{name=$name;passed=$true});Write-Host "PASS $name"}
    catch {$checks.Add([ordered]@{name=$name;passed=$false;error=$_.Exception.Message});throw}
}
$exitCode=1
try {
    Check 'default-is-original-host-with-empty-array' {
        $c=Get-MpuQemuClock
        Require ($c.mode -eq 'host' -and $c.arguments -is [string[]] -and $c.arguments.Count -eq 0) 'Default added clock arguments'
        Require ($null -eq $c.instruction_ns -and $c.timing_scope -eq 'host-paced-virtual-clock') 'Host timing mislabeled'
    }
    Check 'instruction-fixed-canonical-unit' {
        $c=Get-MpuQemuClock instruction
        Require ($c.mode -eq 'instruction' -and $c.arguments.Count -eq 2 -and $c.arguments[0] -ceq '-icount' -and
            $c.arguments[1] -ceq 'shift=0,align=off,sleep=off' -and $c.instruction_ns -eq 1) 'Instruction model changed'
        Require ($c.timing_scope -eq 'instruction-counted-functional-model') 'Instruction scope missing'
    }
    Check 'host-argument-composition-has-no-empty-token' {
        $base=@('-M','netduinoplus2','-kernel','image.elf')
        $actual=$base+@((Get-MpuQemuClock host).arguments)
        Require ($actual.Count -eq $base.Count -and ($actual -join '|') -ceq ($base -join '|')) 'Host invocation changed'
    }
    Check 'instruction-argument-composition-exactly-once' {
        $actual=@('-M','netduinoplus2','-kernel','image.elf')+@((Get-MpuQemuClock instruction).arguments)
        Require ($actual.Count -eq 6 -and @($actual|Where-Object{$_ -eq '-icount'}).Count -eq 1 -and
            $actual[5] -ceq 'shift=0,align=off,sleep=off') 'Wrong execution vector'
    }
    foreach($mode in @('host','instruction')) {
        Check "$mode-no-hardware-or-host-replacement-claim" {
            $c=Get-MpuQemuClock $mode
            Require ($c.version -eq 1 -and !$c.target_cycle_accurate -and !$c.replaces_host_results -and
                !$c.hardware_performance_accepted) 'Unsupported acceptance claim'
        }
        Check "$mode-json-roundtrip" {
            $c=Get-MpuQemuClock $mode;$decoded=$c|ConvertTo-Json -Depth 4|ConvertFrom-Json
            Require ($decoded.mode -eq $c.mode -and $decoded.arguments.Count -eq $c.arguments.Count -and
                ($decoded.arguments -join '|') -ceq ($c.arguments -join '|') -and
                $decoded.instruction_ns -eq $c.instruction_ns -and $decoded.version -eq 1) 'Clock metadata lost'
        }
    }
    Check 'fresh-instances-do-not-share-vectors' {
        $a=Get-MpuQemuClock instruction;$a.arguments[1]='shift=4';$a.mode='host'
        $b=Get-MpuQemuClock instruction
        Require ($b.mode -eq 'instruction' -and $b.arguments[1] -ceq 'shift=0,align=off,sleep=off') 'Caller mutated later configuration'
    }
    Check 'case-normalized' {
        Require ((Get-MpuQemuClock INSTRUCTION).mode -ceq 'instruction') 'Case not normalized'
    }
    foreach($bad in @('auto','shift=3','instruction,shift=4','host -icount shift=0','')) {
        Check "reject-mode-$([Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($bad)))" {
            $caught=$false
            try {$null=Get-MpuQemuClock -Mode $bad}catch{$caught=$true}
            Require $caught 'Invalid mode accepted'
        }
    }
    Check 'no-adjustable-shift-or-fallback-parameter' {
        $caught=$false
        try {$null=Get-MpuQemuClock instruction -Shift 4}catch{$caught=$true}
        Require $caught 'Unexpected shift parameter accepted'
    }
    Check 'formal-runner-clock-surface-and-default' {
        $tokens=$null;$errors=$null
        $ast=[Management.Automation.Language.Parser]::ParseFile("$root/scripts/test/run_qemu_mpu.ps1",[ref]$tokens,[ref]$errors)
        Require ($errors.Count -eq 0) 'Runner parse errors'
        $param=@($ast.ParamBlock.Parameters|Where-Object{$_.Name.VariablePath.UserPath -eq 'ClockMode'})
        Require ($param.Count -eq 1 -and $param[0].DefaultValue.SafeGetValue() -ceq 'host') 'Runner changed default'
        $validate=@($param[0].Attributes|Where-Object{$_.TypeName.Name -eq 'ValidateSet'})
        Require ($validate.Count -eq 1 -and (@($validate[0].PositionalArguments|ForEach-Object{$_.SafeGetValue()}) -join '|') -ceq 'host|instruction') 'Runner accepts other clocks'
        Require (@($ast.ParamBlock.Parameters|Where-Object{$_.Name.VariablePath.UserPath -match 'Shift|Fallback|Icount'}).Count -eq 0) 'Runner exposes clock tuning'
    }
    $exitCode=0
} catch {Write-Host "FAIL $($_.Exception.Message)"}
finally {
    $sources=@(foreach($path in @('scripts/lib/qemu_clock.ps1','scripts/test/run_qemu_mpu.ps1','scripts/test/run_qemu_clock_tests.ps1','docs/dev/QEMU_CLOCK_CONTRACT_v1.md')) {
        [ordered]@{path=$path;sha256=(Get-FileHash -LiteralPath (Join-Path $root $path)).Hash}
    })
    [ordered]@{created=(Get-Date).ToString('o');exit_code=$exitCode;checks=@($checks.ToArray());sources=$sources;
        hardware_access=$false;qemu_executions=0;rust_tests=0}|
        ConvertTo-Json -Depth 6|Set-Content -Encoding UTF8 (Join-Path $run 'result.json')
    Write-Host "Artifacts: $run"
}
exit $exitCode
