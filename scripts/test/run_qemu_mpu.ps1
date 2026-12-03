param(
    [string]$WslDistribution = "Ubuntu-24.04",
    [string]$Qemu = "qemu-system-arm",
    [ValidateSet("core", "kernel", "cross-domain", "peripheral", "guard", "execute", "stale-region", "rpc", "rpc-identity", "rpc-deadline", "rpc-wrap", "rpc-accept", "rpc-submit", "sender", "uart", "uart-wrap", "queue-wrap", "wait-wrap", "uart-multi", "normal-abi", "snapshot-context", "data-context", "data-errors", "output", "health", "rx-stats", "health-worker", "tx-worker", "sender-worker", "rx-worker", "command-worker", "boot-pending", "boot-rollback", "protected-startup", "fp-context", "fp-denied", "fp-revoked", "domain-matrix", "fault-matrix", "irq-context", "msp-watermark", "timing-epoch", "reference-app")]
    [string[]]$Case = @("core", "kernel", "cross-domain", "peripheral", "guard", "execute", "stale-region", "rpc", "rpc-identity", "rpc-deadline", "rpc-wrap", "rpc-accept", "rpc-submit", "sender", "uart", "uart-wrap", "queue-wrap", "wait-wrap", "uart-multi", "normal-abi", "snapshot-context", "data-context", "data-errors", "output", "health", "rx-stats", "health-worker", "tx-worker", "sender-worker", "rx-worker", "command-worker", "boot-pending", "boot-rollback", "protected-startup", "fp-context", "fp-denied", "fp-revoked", "domain-matrix", "fault-matrix", "irq-context", "msp-watermark", "timing-epoch", "reference-app"),
    [ValidateRange(5, 300)][int]$TimeoutSeconds = 60,
    [ValidateRange(0, 25)][int[]]$StartupIndex = @(),
    [ValidateRange(0, 18)][int[]]$FaultIndex = @(),
    [ValidateSet('host','instruction')][string]$ClockMode = 'host',
    [switch]$Release,
    [switch]$TimingHooks,
    [switch]$SvcEnvelope,
    [switch]$SvcEntryScratch,
    [switch]$LseReference,
    [switch]$UartPressure,
    [switch]$QueuePressure,
    [switch]$RpcReplyPressure,
    [switch]$RpcSubmitPressure,
    [switch]$WaitPressure,
    [switch]$OutputPressure,
    [switch]$ReferencePressure,
    [switch]$ReferenceIsolation,
    [switch]$ReferencePreflight,
    [switch]$ReferenceAuthorization,
    [switch]$ReferenceRpcLate,
    [ValidateRange(0,1)][int[]]$ReferenceRpcLateIndex = @(0,1)
)
$ErrorActionPreference = "Stop"
if($SvcEnvelope){
    if($args.Count -ne 0){throw 'SvcEnvelope rejects unbound options; select release with -Release'}
    $allowed=@('Case','TimingHooks','SvcEnvelope','SvcEntryScratch','LseReference','ClockMode','Release','TimeoutSeconds','WslDistribution','Qemu')
    if(-not $TimingHooks -or $Case.Count -ne 1 -or $Case[0] -ne 'reference-app' -or $ClockMode -ne 'instruction' -or
       @($PSBoundParameters.Keys|Where-Object{$_ -notin $allowed}).Count -ne 0){
        throw 'SvcEnvelope requires only reference-app, TimingHooks and instruction clock'
    }
}
if($SvcEntryScratch -and -not $SvcEnvelope){throw 'SvcEntryScratch requires the explicit SvcEnvelope fixture'}
if($LseReference -and (-not $SvcEnvelope -or $SvcEntryScratch)){throw 'LseReference requires SvcEnvelope without SvcEntryScratch'}
if ($ReferenceRpcLate) {
    $allowed=@('Case','ReferenceRpcLate','ReferenceRpcLateIndex','ClockMode','Release','TimeoutSeconds','WslDistribution','Qemu')
    if ($Case.Count -ne 1 -or $Case[0] -ne 'reference-app' -or $ClockMode -ne 'instruction' -or
        @($PSBoundParameters.Keys | Where-Object { $_ -notin $allowed }).Count -ne 0) {
        throw 'ReferenceRpcLate requires only reference-app, instruction clock and no other fixture options'
    }
    if($ReferenceRpcLateIndex.Count -eq 0 -or @($ReferenceRpcLateIndex|Select-Object -Unique).Count -ne $ReferenceRpcLateIndex.Count){
        throw 'ReferenceRpcLateIndex requires unique selectors from 0 and 1'
    }
} elseif($PSBoundParameters.ContainsKey('ReferenceRpcLateIndex')) {
    throw 'ReferenceRpcLateIndex requires ReferenceRpcLate'
}
if ($ReferenceAuthorization -and ($Case.Count -ne 1 -or $Case[0] -ne 'reference-app' -or $TimingHooks -or $UartPressure -or $QueuePressure -or $RpcReplyPressure -or $RpcSubmitPressure -or $WaitPressure -or $OutputPressure -or $ReferencePressure -or $ReferenceIsolation -or $ReferencePreflight -or $StartupIndex.Count -ne 0 -or $FaultIndex.Count -ne 0 -or $ClockMode -ne 'instruction')) {
    throw 'ReferenceAuthorization requires only reference-app, instruction clock and no other fixture options'
}
if ($ReferencePreflight -and ($Case.Count -ne 1 -or $Case[0] -ne 'reference-app' -or $TimingHooks -or $UartPressure -or $QueuePressure -or $RpcReplyPressure -or $RpcSubmitPressure -or $WaitPressure -or $OutputPressure -or $ReferencePressure -or $ReferenceIsolation -or $StartupIndex.Count -ne 0 -or $FaultIndex.Count -ne 0 -or $ClockMode -ne 'instruction')) {
    throw 'ReferencePreflight requires only reference-app, instruction clock and no other fixture options'
}
if ($ReferenceIsolation -and ($Case.Count -ne 1 -or $Case[0] -ne 'reference-app' -or $TimingHooks -or $UartPressure -or $QueuePressure -or $RpcReplyPressure -or $RpcSubmitPressure -or $WaitPressure -or $OutputPressure -or $ReferencePressure -or
    $StartupIndex.Count -ne 0 -or $ClockMode -ne 'instruction')) {
    throw 'ReferenceIsolation requires only reference-app, instruction clock and no other fixture options'
}
if ($ReferencePressure -and ($Case.Count -ne 1 -or $Case[0] -ne 'reference-app' -or $TimingHooks -or $UartPressure -or $QueuePressure -or $RpcReplyPressure -or $RpcSubmitPressure -or $WaitPressure -or $OutputPressure -or
    $StartupIndex.Count -ne 0 -or $ClockMode -ne 'instruction')) {
    throw 'ReferencePressure requires only reference-app, instruction clock and no other fixture options'
}
if ($OutputPressure -and ($Case.Count -ne 1 -or $Case[0] -ne 'tx-worker' -or $TimingHooks -or $UartPressure -or $QueuePressure -or $RpcReplyPressure -or $RpcSubmitPressure -or $WaitPressure -or
    $StartupIndex.Count -ne 0 -or $ClockMode -ne 'instruction')) {
    throw 'OutputPressure requires only tx-worker, instruction clock and no other fixture options'
}
if ($WaitPressure -and ($Case.Count -ne 1 -or $Case[0] -ne 'wait-wrap' -or $TimingHooks -or $UartPressure -or $QueuePressure -or $RpcReplyPressure -or $RpcSubmitPressure -or
    $StartupIndex.Count -ne 0 -or $ClockMode -ne 'instruction')) {
    throw 'WaitPressure requires only wait-wrap, instruction clock and no other fixture options'
}
if ($RpcSubmitPressure -and ($Case.Count -ne 1 -or $Case[0] -ne 'rpc-submit' -or $TimingHooks -or $UartPressure -or $QueuePressure -or $RpcReplyPressure -or $WaitPressure -or
    $StartupIndex.Count -ne 0 -or $ClockMode -ne 'instruction')) {
    throw 'RpcSubmitPressure requires only rpc-submit, instruction clock and no other fixture options'
}
if ($RpcReplyPressure -and ($Case.Count -ne 1 -or $Case[0] -ne 'rpc-wrap' -or $TimingHooks -or $UartPressure -or $QueuePressure -or $RpcSubmitPressure -or $WaitPressure -or
    $StartupIndex.Count -ne 0 -or $ClockMode -ne 'instruction')) {
    throw 'RpcReplyPressure requires only rpc-wrap, instruction clock and no other fixture options'
}
if ($QueuePressure -and ($Case.Count -ne 1 -or $Case[0] -ne 'queue-wrap' -or $TimingHooks -or $UartPressure -or $RpcReplyPressure -or $RpcSubmitPressure -or $WaitPressure -or
    $StartupIndex.Count -ne 0 -or $ClockMode -ne 'instruction')) {
    throw 'QueuePressure requires only queue-wrap, instruction clock and no other fixture options'
}
if ($UartPressure -and ($Case.Count -ne 1 -or $Case[0] -ne 'uart-wrap' -or $TimingHooks -or
    $QueuePressure -or $RpcReplyPressure -or $RpcSubmitPressure -or $WaitPressure -or $StartupIndex.Count -ne 0 -or $ClockMode -ne 'instruction')) {
    throw 'UartPressure requires only uart-wrap, instruction clock and no startup/timing options'
}
if ($TimingHooks -and ($Case.Count -ne 1 -or
    ($Case[0] -eq 'reference-app' -and $StartupIndex.Count -ne 0) -or
    ($Case[0] -ne 'reference-app' -and ($Case[0] -ne 'protected-startup' -or $StartupIndex.Count -eq 0 -or
    @($StartupIndex|Where-Object{$_ -notin @(0,6)}).Count -ne 0 -or @($StartupIndex|Select-Object -Unique).Count -ne $StartupIndex.Count)))) {
    throw 'TimingHooks requires reference-app without StartupIndex, or protected-startup with unique indices from 0 and 6'
}
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
. (Join-Path $root 'scripts/lib/qemu_clock.ps1')
. (Join-Path $root 'scripts/lib/rpc_reply_pressure.ps1')
. (Join-Path $root 'scripts/lib/rpc_submit_pressure.ps1')
. (Join-Path $root 'scripts/lib/rpc_identity.ps1')
. (Join-Path $root 'scripts/lib/wait_pressure.ps1')
. (Join-Path $root 'scripts/lib/output_pressure.ps1')
. (Join-Path $root 'scripts/lib/reference_pressure.ps1')
. (Join-Path $root 'scripts/lib/reference_isolation.ps1')
. (Join-Path $root 'scripts/lib/reference_preflight.ps1')
. (Join-Path $root 'scripts/lib/reference_authorization.ps1')
. (Join-Path $root 'scripts/lib/reference_rpc_late.ps1')
. (Join-Path $root 'scripts/lib/svc_envelope_output.ps1')
$clock = Get-MpuQemuClock -Mode $ClockMode
$run = Join-Path $root ("runs/qemu-mpu/{0}-{1}" -f (Get-Date -Format "yyyyMMdd-HHmmss"), ([guid]::NewGuid().ToString("N").Substring(0, 6)))
$null = New-Item -ItemType Directory -Path $run -Force
$results = New-Object System.Collections.Generic.List[object]
$profile = if ($Release) { "release" } else { "debug" }
$exitCode = 2

function Quote-Arg([string]$Value) {
    if ($Value -and $Value -notmatch '[\s"]') { return $Value }
    '"' + ($Value -replace '(\\*)"', '$1$1\"' -replace '(\\+)$', '$1$1') + '"'
}

function Test-UartMultiStartupOutput([string]$Output) {
    return @([regex]::Matches($Output,'(?m)^UART_MULTI_STARTUP\b')).Count -eq 1 -and
        @([regex]::Matches($Output,'(?m)^UART_MULTI_STARTUP started=4 granted=0 pending=4 actors=15 valid=true\s*$')).Count -eq 1
}

function Test-FaultMatrixOutput([string]$Output, [int]$Index) {
    if ($Index -eq 18) {
        $patterns=@(
            '(?m)^FAULT_MATRIX_ARMED index=18 name=nmi-published trusted=false watchdog=false\r?$',
            '(?m)^FAULT_NMI_ARMED index=18 parent_exception=6 record_ready=true words=18 primask=1 test_observer=true\r?$',
            '(?m)^FAULT_NMI_RESULT index=18 exception=2 parent_exception=6 exc_return=0xfffffff1 frame=(0x[0-9a-f]{1,8}) previous_msp=(0x[0-9a-f]{1,8}) stacked_pc=(0x[0-9a-f]{1,8}) request_low=(0x[0-9a-f]{1,8}) request_high=(0x[0-9a-f]{1,8}) primask=1 faultmask=0 words=18 record_same=true claim_denied=true canary=true tick=0 feeds=0 test_observer=true valid=true\r?$',
            '(?m)^FAULT_MATRIX_RESULT index=18 name=nmi-published exception=6 cfsr=0x10000 hfsr=0x0 valid_flags=19 pc_known=true calls=1 polls=0 writes=0 record_bytes=76 tick=0 feeds=0 diagnostic_returned=false immutable=true nmi_nested=true test_observer=true valid=true\r?$',
            '(?m)^PASS MPU case=fault-matrix expected-fault=18\r?$')
        $markers=@('FAULT_MATRIX_ARMED','FAULT_NMI_ARMED','FAULT_NMI_RESULT','FAULT_MATRIX_RESULT','PASS MPU')
        $matches=@()
        foreach($i in 0..4) {
            $found=@([regex]::Matches($Output,$patterns[$i]))
            if($found.Count -ne 1 -or @([regex]::Matches($Output,"(?m)^$($markers[$i])\b")).Count -ne 1){return $false}
            if($matches.Count -gt 0 -and $found[0].Index -le $matches[-1].Index){return $false}
            $matches+=$found[0]
        }
        if($Output -match '(?m)^APP |^FAIL\b|^MPU_FAULT\b|^FAULT_(CONTEXT|BUS|STALE|MSP)_|^PENDSV_BOUNDARY_|panic:'){return $false}
        $g=$matches[2].Groups
        $values=@(foreach($i in 1..5){[uint64][Convert]::ToUInt32($g[$i].Value.Substring(2),16)})
        $frame,$previous,$pc,$low,$high=$values
        return $frame -ge 0x2001E080 -and $frame+32 -eq $previous -and $previous -le 0x20020000 -and
            $frame%8 -eq 0 -and $low -ge 0x08000000 -and $high -lt 0x08080000 -and
            $low%2 -eq 0 -and $pc%2 -eq 0 -and $high-$low -eq 10 -and $low -le $pc -and $pc -le $high
    }
    if ($Index -in @(16,17)) {
        $name=if($Index -eq 16){'pendsv-legal'}else{'pendsv-outside-stack'}
        $outcome=if($Index -eq 16){'legal-save'}else{'prewrite-rejected'}
        $restored=if($Index -eq 16){'true'}else{'false'}
        $armed="(?m)^PENDSV_BOUNDARY_ARMED index=$Index name=$name watchdog=false trusted_injection=false\s*$"
        $map='(?m)^PENDSV_BOUNDARY_MAP regions=(\d+) enabled=5 arena=0x20010000 size=32768 guard=0x20016000 guard_size=32 actual=true\s*$'
        $context="(?m)^PENDSV_BOUNDARY_CONTEXT index=$Index pid=1 ipsr=14 psp=(0x[0-9a-f]{1,8}) save=(0x[0-9a-f]{1,8}) end=(0x[0-9a-f]{1,8}) stack_start=0x20016020 stack_end=0x20018000 control=3 exc_return=0xfffffffd pc=(0x[0-9a-f]{1,8}) reached=true\s*$"
        $result="(?m)^PENDSV_BOUNDARY_RESULT index=$Index outcome=$outcome changed=0 marker_hash=0xde637ab2 restored=$restored switches=(\d+) cfsr=0 trusted_injection=false valid=true\s*$"
        $patterns=@($armed,$map,$context,$result)
        $markers=@('ARMED','MAP','CONTEXT','RESULT')
        for($i=0;$i -lt 4;$i++) {
            if(@([regex]::Matches($Output,$patterns[$i])).Count -ne 1 -or
                @([regex]::Matches($Output,"(?m)^PENDSV_BOUNDARY_$($markers[$i])\b")).Count -ne 1){return $false}
        }
        if($Output -match '(?m)^FAULT_|^MPU_FAULT\b|^APP |^FAIL\b|panic:'){return $false}
        if([int][regex]::Match($Output,$map).Groups[1].Value -lt 3){return $false}
        $g=[regex]::Match($Output,$context).Groups
        $p=[Convert]::ToUInt32($g[1].Value.Substring(2),16)
        $s=[Convert]::ToUInt32($g[2].Value.Substring(2),16)
        $e=[Convert]::ToUInt32($g[3].Value.Substring(2),16)
        $pc=[Convert]::ToUInt32($g[4].Value.Substring(2),16)
        $switches=[uint64][regex]::Match($Output,$result).Groups[1].Value
        if($p -ne $s+40 -or $e -ne $p+32 -or ($p -band 7) -ne 0 -or
            $pc -lt 0x08000000 -or $pc -ge 0x08080000 -or ($pc -band 1) -ne 0){return $false}
        if($Index -eq 16){return $s -ge 0x20016020 -and $e -le 0x20018000 -and $switches -ge 2}
        return $p -eq 0x20012040 -and $s -eq 0x20012018 -and $switches -eq 0
    }
    if($Output -match '(?m)^FAULT_NMI_'){return $false}
    $names=@('usage','guard-stack','table-held','logger-held','uart-disabled','uart-busy','thread-msp','handler-msp','bus-precise','stale-addresses',
        'sp-wrap','sp-unaligned','basic-tail','fp-tail','bad-return-basic','bad-return-fp')
    if($Index -lt 0 -or $Index -ge $names.Count){return $false}
    $trusted=if($Index -in @(2,3,6,7,8)){'true'}else{'false'}
    $exception=if($Index -eq 8){5}elseif($Index -in @(2,3,6,7)){3}elseif($Index -eq 1){4}else{6}
    $cfsr=if($Index -eq 8){'0x8200'}elseif($Index -eq 1){'0x10'}else{'0x10000'}
    $hfsr=if($Index -in @(2,3,6,7)){'0x40000000'}else{'0x0'}
    $flags=@(19,3,1,17,19,19,0,1,25,19,3,3,3,3,3,3)[$Index]
    $pc=if($Index -in @(1,2,6,7) -or $Index -ge 10){'false'}else{'true'}
    $armed="(?m)^FAULT_MATRIX_ARMED index=$Index name=$($names[$Index]) trusted=$trusted watchdog=false\s*$"
    $marker="(?m)^FAULT_MATRIX_RESULT index=$Index name=$($names[$Index]) exception=$exception cfsr=$cfsr hfsr=$hfsr valid_flags=$flags pc_known=$pc calls=(\d+) polls=(\d+) writes=(\d+) record_bytes=76 tick=0 feeds=0 diagnostic_returned=true immutable=true valid=true\s*$"
    $receipts=@([regex]::Matches($Output,$marker))
    if($receipts.Count -ne 1 -or @([regex]::Matches($Output,$armed)).Count -ne 1 -or
        @([regex]::Matches($Output,'(?m)^FAULT_MATRIX_RESULT\b')).Count -ne 1 -or
        @([regex]::Matches($Output,'(?m)^FAULT_MATRIX_ARMED\b')).Count -ne 1 -or
        $Output -match '(?m)^APP |^COMMAND_WORKER_RESULT|^MPU_FAULT\b'){return $false}
    $calls=[uint32]$receipts[0].Groups[1].Value
    $polls=[uint32]$receipts[0].Groups[2].Value
    $writes=[uint32]$receipts[0].Groups[3].Value
    if($Index -eq 4){if($calls -ne 1 -or $polls -ne 0 -or $writes -ne 0){return $false}}
    elseif($Index -eq 5){if($calls -ne 1 -or $polls -ne 4194304 -or $writes -ne 0){return $false}}
    elseif($calls -eq 0 -or $writes -le 100 -or $polls -lt $writes -or $polls -gt 4194304){return $false}
    $rebased=@([regex]::Matches($Output,'(?m)^FAULT_MSP_REBASE_RESULT index=([67]) original_frame=0x2001e0e0 exc_return=(0xfffffff9|0xfffffff1) sampled_msp=(0x[0-9a-f]+) linked_top=0x20020000 active_irq=(0|32) valid=true\s*$'))
    if($rebased.Count -ne $(if($Index -in @(6,7)){1}else{0}) -or
        @([regex]::Matches($Output,'(?m)^FAULT_MSP_REBASE_RESULT\b')).Count -ne $rebased.Count){return $false}
    if($rebased.Count -eq 1){
        $g=$rebased[0].Groups
        $sample=[Convert]::ToUInt32($g[3].Value.Substring(2),16)
        if([int]$g[1].Value -ne $Index -or $sample -le 0x2001F000 -or $sample -ge 0x20020000 -or
            $g[2].Value -ne $(if($Index -eq 6){'0xfffffff9'}else{'0xfffffff1'}) -or
            [int]$g[4].Value -ne $(if($Index -eq 6){0}else{32})){return $false}
    }
    $bus=@([regex]::Matches($Output,'(?m)^FAULT_BUS_RESULT target=0x60000000 pc=0x([0-9a-f]+) exception=5 cfsr=0x8200 bfar_valid=true mmfar_valid=false real_load=true valid=true\s*$'))
    if($bus.Count -ne $(if($Index -eq 8){1}else{0}) -or
        @([regex]::Matches($Output,'(?m)^FAULT_BUS_RESULT\b')).Count -ne $bus.Count){return $false}
    if($bus.Count -eq 1){
        $address=[Convert]::ToUInt32($bus[0].Groups[1].Value,16)
        if($address -lt 0x08000000 -or $address -ge 0x08080000 -or ($address -band 1) -ne 0){return $false}
    }
    $stale=@([regex]::Matches($Output,'(?m)^FAULT_STALE_RESULT raw_mmfar=0xdeadbee0 raw_bfar=0xbaadf00c published_mmfar=0 published_bfar=0 address_flags=0 valid=true\s*$'))
    if($stale.Count -ne $(if($Index -eq 9){1}else{0}) -or
        @([regex]::Matches($Output,'(?m)^FAULT_STALE_RESULT\b')).Count -ne $stale.Count){return $false}
    $context=@([regex]::Matches($Output,'(?m)^FAULT_CONTEXT_RESULT index=(1[0-5]) original_sp=0x([0-9a-f]{1,8}) supplied_sp=0x([0-9a-f]{1,8}) original_return=0xfffffffd supplied_return=0x([0-9a-f]{1,8}) original_pc=0x([0-9a-f]{1,8}) trusted_injection=true pc_known=false valid=true\s*$'))
    if($context.Count -ne $(if($Index -ge 10){1}else{0}) -or
        @([regex]::Matches($Output,'(?m)^FAULT_CONTEXT_RESULT\b')).Count -ne $context.Count){return $false}
    if($context.Count -eq 1){
        $g=$context[0].Groups
        $original=[Convert]::ToUInt32($g[2].Value,16)
        $supplied=[Convert]::ToUInt32($g[3].Value,16)
        $er=[Convert]::ToUInt32($g[4].Value,16)
        $originalPc=[Convert]::ToUInt32($g[5].Value,16)
        if([int]$g[1].Value -ne $Index -or $original -lt 0x20016020 -or $original -gt 0x20017FE0 -or
            ($original -band 7) -ne 0 -or $originalPc -lt 0x08000000 -or $originalPc -ge 0x08080000 -or
            ($originalPc -band 1) -ne 0){return $false}
        $expectedSp=switch($Index){10{[uint32]4294967292}11{$original -bor 1}12{0x20017FE4}13{0x20017F9C}default{$original}}
        $expectedEr=switch($Index){13{[uint32]4294967277}14{[uint32]4294967285}15{[uint32]4294967269}default{[uint32]4294967293}}
        if($supplied -ne $expectedSp -or $er -ne $expectedEr){return $false}
    }
    return $true
}

function Test-ReferenceOutput([string]$Output, [int]$Index) {
    if ($Index -notin @(0,1)) { return $false }
    foreach ($marker in @('REFERENCE_TARGET','REFERENCE_RESULT','REFERENCE_PENDING','REFERENCE_IRQ','REFERENCE_PRIORITIES','REFERENCE_CRITICAL')) {
        if (@([regex]::Matches($Output,"(?m)^$marker\b")).Count -ne 1) { return $false }
    }
    if (@([regex]::Matches($Output,'(?m)^REFERENCE_PRIORITIES slots=8 occupied=5 missing=3 scalar_equivalent=true\s*$')).Count -ne 1) { return $false }
    if (@([regex]::Matches($Output,'(?m)^REFERENCE_CRITICAL cases=8 states=4 nested=true changed_restore=true pending_preserved=true valid=true\s*$')).Count -ne 1) { return $false }
    if (@([regex]::Matches($Output,'(?m)^REFERENCE_IRQ fast=1 deferred=1 svc_priority=16 basepri=16 pendsv_preserved=true ring=true valid=true\s*$')).Count -ne 1) { return $false }
    if (@([regex]::Matches($Output,"(?m)^REFERENCE_TARGET selector=$Index priority_bits=8 product_bits=4 test_io=true timing=logical probe_compiled=false\s*$")).Count -ne 1) { return $false }
    $tasks = @([regex]::Matches($Output,'(?m)^REFERENCE_TASK role=([0-3]) pid=([1-7]) sleeps=(\d+) heartbeat_calls=(\d+) stack_total=(\d+) stack_free=(\d+) valid=true\s*$'))
    $rpc = @([regex]::Matches($Output,'(?m)^REFERENCE_RPC role=(0|3) submitted=(\d+) waited=(\d+) valid=true\s*$'))
    if ($tasks.Count -ne 4 -or $rpc.Count -ne 2 -or
        @([regex]::Matches($Output,'(?m)^REFERENCE_TASK\b')).Count -ne 4 -or
        @([regex]::Matches($Output,'(?m)^REFERENCE_RPC\b')).Count -ne 2) { return $false }
    $members = 0
    foreach ($role in 0..3) {
        $row = @($tasks | Where-Object { [int]$_.Groups[1].Value -eq $role })
        if ($row.Count -ne 1) { return $false }
        $g = $row[0].Groups; $bit = 1 -shl [int]$g[2].Value
        $total = @(1016,504,504,1016)[$role]
        if (($members -band $bit) -ne 0 -or [uint64]$g[3].Value -eq 0 -or
            [uint64]$g[4].Value -eq 0 -or [uint64]$g[5].Value -ne $total -or
            [uint64]$g[6].Value -gt $total) { return $false }
        $members = $members -bor $bit
    }
    foreach ($role in @(0,3)) {
        $row = @($rpc | Where-Object { [int]$_.Groups[1].Value -eq $role })
        if ($row.Count -ne 1 -or [uint64]$row[0].Groups[2].Value -eq 0 -or
            $row[0].Groups[2].Value -ne $row[0].Groups[3].Value) { return $false }
    }
    $mask = $members -bor 1
    $result = @([regex]::Matches($Output,"(?m)^REFERENCE_RESULT selector=$Index steps=17 reliable=23 task_mask=$mask members=$members feeds=(\d+) ticks=(\d+) pending=2 granted=(\d+) timed_out=(\d+) failed=0 prototype_permissions=0 sender_untouched=true valid=true\s*$"))
    $pending = @([regex]::Matches($Output,"(?m)^REFERENCE_PENDING selector=$Index first_switch_tick=(\d+) requests_preserved=true valid=true\s*$"))
    if ($result.Count -ne 1 -or $pending.Count -ne 1) { return $false }
    $g = $result[0].Groups; $first = [uint64]$pending[0].Groups[1].Value
    return [uint64]$g[1].Value -gt 10 -and [uint64]$g[2].Value -ge 6000 -and
        [uint64]$g[2].Value -le 12000 -and [uint64]$g[3].Value -gt 0 -and
        $first -le [uint64]$g[2].Value
}

function Test-RpcWrapOutput([string]$Output, [int]$Index) {
    if ($Index -lt 0 -or $Index -gt 2) { return $false }
    $first=$Index*2
    $start=@([regex]::Matches($Output,"(?m)^RPC_WRAP_START selector=$Index first=$first seed=4294967285\s*$"))
    $clock=@([regex]::Matches($Output,'(?m)^RPC_WRAP_CLOCK seed=4294967285 ticks=(\d+) wraps=1 last=(\d+) seeds=1 valid=true\s*$'))
    $rows=@([regex]::Matches($Output,'(?m)^RPC_REPLY_DEADLINE_RESULT index=(\d+) recovery=(true|false) edge=(-1|0|1) id=(\d+) registered=(\d+) deadline=(\d+) reply=(\d+) delivered=(\d+) selected=(\d+) status=(\d+) value=(\d+) server_status=(\d+) pending_before=(\d+) duplicate=1 old=([01]) valid=true\s*$'))
    foreach($marker in @('RPC_WRAP_START','RPC_WRAP_CLOCK','RPC_WRAP_COMPLETIONS','RPC_REPLY_DEADLINE_SUMMARY')) {
        if(@([regex]::Matches($Output,"(?m)^$marker\b")).Count -ne 1){return $false}
    }
    if($start.Count -ne 1 -or $clock.Count -ne 1 -or $rows.Count -ne 2 -or
        @([regex]::Matches($Output,'(?m)^RPC_REPLY_DEADLINE_RESULT\b')).Count -ne 2){return $false}
    if(@([regex]::Matches($Output,'(?m)^RPC_WRAP_COMPLETIONS main=1 recovery=1\s*$')).Count -ne 1){return $false}
    $ticks=[uint64]$clock[0].Groups[1].Value;$last=[uint64]$clock[0].Groups[2].Value
    if($ticks -le 10 -or $ticks -ge 2147483648 -or $last -ne (4294967285+$ticks)%4294967296){return $false}
    $timedOut=[int]($Index -ne 0);$granted=4-$timedOut;$stale=3+$timedOut;$deferred=[int]($Index -eq 1)
    $summary="(?m)^RPC_REPLY_DEADLINE_SUMMARY phases=2 boundaries=1 recoveries=1 deferred=$deferred started=4 granted=$granted timed_out=$timedOut pending=0 stale=$stale valid=true\s*$"
    if(@([regex]::Matches($Output,$summary)).Count -ne 1){return $false}
    $defer=@([regex]::Matches($Output,'(?m)^RPC_DEADLINE_DEFER index=2 tick=(\d+) pending=1\s*$'))
    if($defer.Count -ne $deferred -or @([regex]::Matches($Output,'(?m)^RPC_DEADLINE_DEFER\b')).Count -ne $deferred){return $false}
    $previous=0;$previousSelected=0
    foreach($i in $first..($first+1)) {
        $row=@($rows|Where-Object {[int]$_.Groups[1].Value -eq $i})
        if($row.Count -ne 1){return $false}
        $g=$row[0].Groups;$recovery=$i -eq $first+1;$edge=if($recovery){-1}else{$Index-1}
        $id=[uint64]$g[4].Value;$registered=[uint64]$g[5].Value;$d=[uint64]$g[6].Value
        $selected=[uint64]$g[9].Value;$latency=($selected+4294967296-$d)%4294967296
        $success=$edge -eq -1;$status=if($success){0}else{17};$server=if($success){0}else{18}
        $value=if(-not $success){$id}elseif($recovery){4}else{8}
        if($g[2].Value -ne $recovery.ToString().ToLowerInvariant() -or [int]$g[3].Value -ne $edge -or
            $id -le $previous -or $id -ne ($i-$first+1) -or $registered -gt [uint32]::MaxValue -or
            $d -ne ($registered+20)%4294967296 -or [uint64]$g[7].Value -ne $d+$edge -or
            [uint64]$g[8].Value -ne $d+$(if($success){-1}else{0}) -or $latency -lt 5 -or $latency -ge 2147483648 -or
            $selected -gt $last -or [uint64]$g[10].Value -ne $status -or [uint64]$g[11].Value -ne $value -or
            [uint64]$g[12].Value -ne $server -or [uint64]$g[13].Value -ne $(if($edge -eq 1){0}else{1}) -or
            [uint64]$g[14].Value -ne [int]$recovery){return $false}
        if(-not $recovery) {
            if($registered -lt 4294967285 -or $d -ge 20){return $false}
            if($deferred -eq 1 -and [uint64]$defer[0].Groups[1].Value -ne $d){return $false}
        } elseif($registered -lt $previousSelected -or $registered -ge 4294967285){return $false}
        $previous=$id;$previousSelected=$selected
    }
    return $true
}

function Test-RpcAcceptOutput([string]$Output,[int]$Index) {
    if($Index -lt 0 -or $Index -ge 6){return $false}
    $immediate=$Index -ge 4;$phases=if($immediate){1}else{2};$timeout=[int]($Index -in @(1,2))
    $started=$phases*2;$granted=$started-$timeout;$stale=$phases*2-1;$deferred=[int]($Index -eq 1)
    $start="(?m)^RPC_ACCEPT_START selector=$Index seed=4294967285 phases=$phases immediate=$($immediate.ToString().ToLowerInvariant())\s*$"
    $clock=@([regex]::Matches($Output,'(?m)^RPC_ACCEPT_CLOCK seed=4294967285 ticks=(\d+) wraps=1 last=(\d+) seeds=1\s*$'))
    $empty=if($Index -eq 5){3}else{2}
    $summary="(?m)^RPC_ACCEPT_SUMMARY phases=$phases started=$started granted=$granted timed_out=$timeout failed=0 cancelled=0 pending=0 requests=0 mailbox=0 empty=$empty late=$timeout deferred=$deferred stale=$stale valid=true\s*$"
    foreach($marker in @('RPC_ACCEPT_START','RPC_ACCEPT_CLOCK','RPC_ACCEPT_IMMEDIATE','RPC_ACCEPT_SUMMARY')) {
        if(@([regex]::Matches($Output,"(?m)^$marker\b")).Count -ne 1){return $false}
    }
    if(@([regex]::Matches($Output,$start)).Count -ne 1 -or $clock.Count -ne 1 -or @([regex]::Matches($Output,$summary)).Count -ne 1){return $false}
    $pollEmpty=2;$zeroEmpty=[int]($Index -eq 5);$pollReady=[int]($Index -eq 1);$zeroReady=[int]($Index -eq 2)
    $immediateRow="(?m)^RPC_ACCEPT_IMMEDIATE poll_empty=$pollEmpty zero_empty=$zeroEmpty poll_ready=$pollReady zero_ready=$zeroReady unchanged=true\s*$"
    if(@([regex]::Matches($Output,$immediateRow)).Count -ne 1){return $false}
    $ticks=[uint64]$clock[0].Groups[1].Value;$last=[uint64]$clock[0].Groups[2].Value
    if($ticks -le 10 -or $ticks -ge 2147483648 -or $last -ne (4294967285+$ticks)%4294967296){return $false}
    $defer=@([regex]::Matches($Output,'(?m)^RPC_ACCEPT_DEFER tick=(\d+) pending=1\s*$'))
    if($defer.Count -ne $deferred -or @([regex]::Matches($Output,'(?m)^RPC_ACCEPT_DEFER\b')).Count -ne $deferred){return $false}
    $rows=@([regex]::Matches($Output,'(?m)^RPC_ACCEPT_RESULT round=(\d+) recovery=(true|false) finite=(true|false) registered=(\d+) deadline=(\d+) event=(\d+) submitted=(\d+) delivered=(\d+) selected=(\d+) status=(\d+) value=(\d+) pending_before=(\d+) queued_after=(\d+) completions=1 replies=1 duplicate=1 old=([01]) valid=true\s*$'))
    if($rows.Count -ne $phases -or @([regex]::Matches($Output,'(?m)^RPC_ACCEPT_RESULT\b')).Count -ne $phases){return $false}
    $previousSelected=0
    foreach($round in 0..($phases-1)) {
        $row=@($rows|Where-Object{[int]$_.Groups[1].Value -eq $round})
        if($row.Count -ne 1){return $false}
        $g=$row[0].Groups;$recovery=$immediate -or $round -eq 1;$finite=$Index -ne 3 -or $round -eq 1
        $registered=[uint64]$g[4].Value;$deadline=[uint64]$g[5].Value;$event=[uint64]$g[6].Value;$selected=[uint64]$g[9].Value
        $offset=if(-not $finite){35}elseif($recovery){19}else{19+$Index}
        $status=if(-not $recovery -and $timeout){8}else{0}
        $anchor=if($finite){$deadline}else{$event}
        if($g[2].Value -ne $recovery.ToString().ToLowerInvariant() -or $g[3].Value -ne $finite.ToString().ToLowerInvariant() -or
            $registered -gt [uint32]::MaxValue -or $deadline -ne $(if($finite){($registered+20)%4294967296}else{0}) -or
            $event -ne ($registered+$offset)%4294967296 -or [uint64]$g[7].Value -ne $event -or
            [uint64]$g[8].Value -ne $(if($status -eq 8){$deadline}else{$event}) -or
            $selected -lt $anchor+5 -or $selected -gt $last -or [uint64]$g[10].Value -ne $status -or
            [uint64]$g[11].Value -ne $(if($status -eq 8){0}else{3}) -or
            [uint64]$g[12].Value -ne $(if($status -eq 8 -and $Index -eq 2){0}else{1}) -or
            [uint64]$g[13].Value -ne [int]($status -eq 8) -or [int]$g[14].Value -ne $round){return $false}
        if($round -eq 0) {
            if($registered -lt 4294967285 -or $event -ge $(if($finite){20}else{40})){return $false}
            if($deferred -and [uint64]$defer[0].Groups[1].Value -ne $deadline){return $false}
        }elseif($registered -lt $previousSelected -or $registered -ge 4294967285){return $false}
        $previousSelected=$selected
    }
    return $true
}

function Test-RpcSubmitOutput([string]$Output,[int]$Index){
    if($Index -lt 0 -or $Index -ge 6){return $false}
    $boot=@([regex]::Matches($Output,'(?m)^RPC_SUBMIT_BOOT stage=([0-3]) msp=(\d+) initial_sane=true boundary=true\s*$'))
    if($boot.Count -ne 4 -or @([regex]::Matches($Output,'(?m)^RPC_SUBMIT_BOOT\b')).Count -ne 4){return $false}
    foreach($stage in 0..3){
        $row=@($boot|Where-Object{[int]$_.Groups[1].Value -eq $stage});if($row.Count -ne 1){return $false}
        $sp=[uint64]$row[0].Groups[2].Value;if($sp -le 0x2001E000 -or $sp -gt 0x20020000){return $false}
    }
    $immediate=$Index -ge 4;$phases=if($immediate){1}else{2};$timeout=[int]($Index -in @(1,2));$started=$phases*3;$granted=$started-$timeout
    $declined=switch($Index){1{1}2{1}4{1}5{2}default{0}};$stale=if($immediate){3+$declined}else{7};$deferred=[int]($Index -eq 1)
    $start="(?m)^RPC_SUBMIT_START selector=$Index seed=4294967285 phases=$phases depth=2 payload=16 clients=3\s*$"
    $clock=@([regex]::Matches($Output,'(?m)^RPC_SUBMIT_CLOCK seed=4294967285 ticks=(\d+) wraps=1 last=(\d+) seeds=1\s*$'))
    $fullPoll=[int]$immediate;$fullZero=[int]($Index -eq 5);$readyPoll=$phases*2-1
    $immediateRow="(?m)^RPC_SUBMIT_IMMEDIATE full_poll=$fullPoll full_zero=$fullZero ready_poll=$readyPoll ready_zero=1 client_stale=$declined unchanged=true\s*$"
    $summary="(?m)^RPC_SUBMIT_SUMMARY phases=$phases started=$started granted=$granted timed_out=$timeout failed=0 cancelled=0 pending=0 requests=0 mailbox=0 copies_zero=true stale=$stale valid=true\s*$"
    foreach($marker in @('RPC_SUBMIT_START','RPC_SUBMIT_CLOCK','RPC_SUBMIT_IMMEDIATE','RPC_SUBMIT_SUMMARY','MPU_RPC_STATS')){
        if(@([regex]::Matches($Output,"(?m)^$marker\b")).Count -ne 1){return $false}
    }
    foreach($pattern in @($start,$immediateRow,$summary,"(?m)^MPU_RPC_STATS stale_replies=$stale\s*$")){
        if(@([regex]::Matches($Output,$pattern)).Count -ne 1){return $false}
    }
    if($clock.Count -ne 1){return $false};$ticks=[uint64]$clock[0].Groups[1].Value;$last=[uint64]$clock[0].Groups[2].Value
    if($ticks -le 10 -or $ticks -ge 2147483648 -or $last -ne (4294967285+$ticks)%4294967296){return $false}
    $defer=@([regex]::Matches($Output,'(?m)^RPC_SUBMIT_DEFER tick=(\d+) pending=3\s*$'))
    if($defer.Count -ne $deferred -or @([regex]::Matches($Output,'(?m)^RPC_SUBMIT_DEFER\b')).Count -ne $deferred){return $false}
    $rows=@([regex]::Matches($Output,'(?m)^RPC_SUBMIT_RESULT round=(\d+) recovery=(true|false) finite=(true|false) registered=(\d+) deadline=(\d+) event=(\d+) consumed=(\d+) delivered=(\d+) selected=(\d+) status=(\d+) value=(\d+) pending_before=(\d+) queued_after=(\d+) copied=true cleared=true completions=1 accepts=(2|3) primary=([01]) collected=([01]) valid=true\s*$'))
    if($rows.Count -ne $phases -or @([regex]::Matches($Output,'(?m)^RPC_SUBMIT_RESULT\b')).Count -ne $phases){return $false}
    $previousSelected=0
    foreach($round in 0..($phases-1)){
        $row=@($rows|Where-Object{[int]$_.Groups[1].Value -eq $round});if($row.Count -ne 1){return $false}
        $g=$row[0].Groups;$recovery=$immediate -or $round -eq 1;$finite=$Index -ne 3 -or $round -eq 1
        $registered=[uint64]$g[4].Value;$deadline=[uint64]$g[5].Value;$event=[uint64]$g[6].Value;$selected=[uint64]$g[9].Value
        $offset=if(-not $finite){35}elseif($recovery){19}else{19+$Index};$status=if(-not $recovery -and $timeout){15}else{0};$success=$status -eq 0
        $id=if($immediate){if($Index -eq 5){5}else{4}}else{3+$round*3};$anchor=if($finite){$deadline}else{$event}
        if($g[2].Value -ne $recovery.ToString().ToLowerInvariant() -or $g[3].Value -ne $finite.ToString().ToLowerInvariant() -or
            $registered -gt [uint32]::MaxValue -or $deadline -ne $(if($finite){($registered+20)%4294967296}else{0}) -or
            $event -ne ($registered+$offset)%4294967296 -or [uint64]$g[7].Value -ne $event -or
            [uint64]$g[8].Value -ne $(if($success){$event}else{$deadline}) -or $selected -lt $anchor+5 -or $selected -gt $last -or
            [uint64]$g[10].Value -ne $status -or [uint64]$g[11].Value -ne $(if($success){$id}else{0}) -or
            [uint64]$g[12].Value -ne $(if($status -eq 15 -and $Index -eq 2){2}else{3}) -or
            [uint64]$g[13].Value -ne $(if($success){2}else{1}) -or [int]$g[14].Value -ne (2+[int]$success) -or
            [int]$g[15].Value -ne [int]$success -or [int]$g[16].Value -ne [int]$success){return $false}
        if($round -eq 0){
            if($registered -lt 4294967285 -or $event -ge $(if($finite){20}else{40})){return $false}
            if($deferred -and [uint64]$defer[0].Groups[1].Value -ne $deadline){return $false}
        }elseif($registered -lt $previousSelected -or $registered -ge 4294967285){return $false}
        $previousSelected=$selected
    }
    return $true
}

function Test-FixtureStackOutput([string]$Output,[string]$Fixture){
    $required=$Fixture -in @('rpc-identity','rpc-deadline','rpc-wrap','rpc-accept','rpc-submit','uart','uart-wrap','queue-wrap','wait-wrap','snapshot-context','data-context','data-errors')
    $rows=@([regex]::Matches($Output,'(?m)^QEMU_(BOOT|RUNTIME)_STACK fixture=([a-z-]+) msp=(\d+) boundary=true\s*$'))
    if(@([regex]::Matches($Output,'(?m)^QEMU_(BOOT|RUNTIME)_STACK\b')).Count -ne $rows.Count){return $false}
    if(-not $required){return $rows.Count -eq 0}
    if($rows.Count -ne 2){return $false}
    foreach($stage in @('BOOT','RUNTIME')){
        $row=@($rows|Where-Object{$_.Groups[1].Value -eq $stage});if($row.Count -ne 1){return $false}
        if($row[0].Groups[2].Value -ne $Fixture -or [uint64]$row[0].Groups[3].Value -le 0x2001E000 -or
            [uint64]$row[0].Groups[3].Value -gt 0x20020000){return $false}
    }
    return $true
}

function Test-SnapshotContextOutput([string]$Output,[int]$Index){
    if($Index -lt 0 -or $Index -gt 3){return $false}
    $floating=($Index -band 2) -ne 0;$hardware=if($floating){104}else{32};$padding=($Index -band 1)*4
    $exc=if($floating){4294967277L}else{4294967293L};$control=if($floating){7}else{3};$fp=$floating.ToString().ToLowerInvariant()
    foreach($tag in @('SNAPSHOT_CONTEXT_START','SNAPSHOT_CONTEXT_SUMMARY')){
        if(@([regex]::Matches($Output,"(?m)^$tag\b")).Count -ne 1){return $false}
    }
    if(@([regex]::Matches($Output,"(?m)^SNAPSHOT_CONTEXT_START index=$Index hardware=$hardware padding=$padding actors=1 prototype_permissions=0\s*$")).Count -ne 1 -or
        @([regex]::Matches($Output,"(?m)^SNAPSHOT_CONTEXT_SUMMARY index=$Index rows=24 legal=12 rejected=12 caller_restored=24 gpr=true fp=$fp control=$control immediate_only=true valid=true\s*$")).Count -ne 1){return $false}
    $rows=@([regex]::Matches($Output,'(?m)^SNAPSHOT_CONTEXT_RESULT context=(\d+) index=(\d+) form=(\d+) operation=(\d+) edge=(\d+) frame=(\d+) address=(\d+) bytes=(\d+) hardware=(\d+) padding=(\d+) exc_return=(\d+) status=(\d+) value=(\d+) frame_preserved=true canaries=true decoded=true\s*$'))
    if($rows.Count -ne 24 -or @([regex]::Matches($Output,'(?m)^SNAPSHOT_CONTEXT_RESULT\b')).Count -ne 24){return $false}
    $seen=@{};$sizes=@(40,52,36,64,32,32);$ops=@(17,25,25,26,26,29)
    foreach($row in $rows){
        $g=$row.Groups;$i=[uint64]$g[2].Value;if($i -ge 24 -or $seen.ContainsKey($i)){return $false};$seen[$i]=$true
        $form=[int][Math]::Floor($i/4);$edge=$i%4;$len=$sizes[$form];$frame=[uint64]$g[6].Value;$address=[uint64]$g[7].Value
        $expected=if($edge -eq 0){$frame-104-$len}elseif($edge -eq 1){$frame-103-$len}elseif($edge -eq 2){$frame+$hardware+$padding}else{$frame+$hardware+$padding-1}
        $status=if($edge%2){7}else{0};$value=if($status){0}elseif($form -eq 4){2}else{$len}
        if([uint64]$g[1].Value -ne $Index -or [uint64]$g[3].Value -ne $form -or [uint64]$g[4].Value -ne $ops[$form] -or
            [uint64]$g[5].Value -ne $edge -or $frame%8 -ne 0 -or $address -ne $expected -or [uint64]$g[8].Value -ne $len -or
            [uint64]$g[9].Value -ne $hardware -or [uint64]$g[10].Value -ne $padding -or [uint64]$g[11].Value -ne $exc -or
            [uint64]$g[12].Value -ne $status -or [uint64]$g[13].Value -ne $value -or
            $address -le 0x20019020 -or $address+$len -ge 0x2001A000){return $false}
    }
    return $true
}

function Test-DataContextOutput([string]$Output,[int]$Index,[switch]$Errors){
    if($Index -lt 0 -or $Index -gt 3){return $false}
    $floating=($Index -band 2) -ne 0;$hardware=if($floating){104}else{32};$padding=($Index -band 1)*4
    $exc=if($floating){4294967277L}else{4294967293L};$control=if($floating){7}else{3};$fp=$floating.ToString().ToLowerInvariant()
    $count=if($Errors){56}else{52};$summaryTag=if($Errors){'DATA_ERROR_CONTEXT_SUMMARY'}else{'DATA_CONTEXT_SUMMARY'}
    foreach($tag in @('DATA_CONTEXT_START',$summaryTag)){if(@([regex]::Matches($Output,"(?m)^$tag\b")).Count -ne 1){return $false}}
    if(@([regex]::Matches($Output,"(?m)^DATA_CONTEXT_START index=$Index hardware=$hardware padding=$padding actors=2 prototype_permissions=0\s*$")).Count -ne 1){return $false}
    $summaryPattern=if($Errors){"(?m)^DATA_ERROR_CONTEXT_SUMMARY index=$Index rows=56 bad_address=24 short=24 timed_out=4 invalid_argument=4 blocked=12 delivered=12 selected=12 caller_restored=56 recovered=24 waits=(\d+) granted=(\d+) failed=10 wait_timeouts=2 pending=0 uart_bytes=12 queue_sent=8 log_sent=4 rpc_clean=true fp=$fp control=$control valid=true\s*$"}
        else{"(?m)^DATA_CONTEXT_SUMMARY index=$Index rows=52 legal=26 rejected=26 blocked=12 delivered=12 selected=12 caller_restored=52 waits=(\d+) granted=(\d+) pending=0 uart_bytes=12 queue_sent=8 log_sent=4 rpc_clean=true fp=$fp control=$control valid=true\s*$"}
    $summary=@([regex]::Matches($Output,$summaryPattern))
    if($summary.Count -ne 1){return $false};$w=[uint64]$summary[0].Groups[1].Value
    if($Errors){if($w -lt 26 -or $w -gt 54 -or [uint64]$summary[0].Groups[2].Value+12 -ne $w){return $false}}
    elseif($w -lt 24 -or $w -gt 52 -or [uint64]$summary[0].Groups[2].Value -ne $w){return $false}
    $rows=@([regex]::Matches($Output,'(?m)^DATA_CONTEXT_RESULT context=(\d+) index=(\d+) form=(\d+) operation=(\d+) phase=(\d+) edge=(\d+) frame=(\d+) address=(\d+) bytes=(\d+) hardware=(\d+) padding=(\d+) exc_return=(\d+) status=(\d+) value=(\d+) blocked=(true|false) delivered=(true|false) selected=(true|false) registered=(\d+) completion=(\d+) selection=(\d+) output=true frame_preserved=true\s*$'))
    if($rows.Count -ne $count -or @([regex]::Matches($Output,'(?m)^DATA_CONTEXT_RESULT\b')).Count -ne $count){return $false}
    $seen=@{};$sizes=@(11,3,3,3,15,11,24);$ops=@(7,22,20,13,10,12,21)
    foreach($row in $rows){$g=$row.Groups;$i=[uint64]$g[2].Value;if($i -ge $count -or $seen.ContainsKey($i)){return $false};$seen[$i]=$true
        $form=if($i -lt 48){[int][Math]::Floor($i/8)}else{6};$phase=if($i -lt 48){[int][Math]::Floor(($i%8)/4)}else{0};$edge=$i%4;$len=$sizes[$form]
        if($Errors){$len=@(10,2,2,3,14,10,23)[$form];if($i -ge 52){$len=25}}
        $legal=$edge%2 -eq 0;$blocked=$legal -and $phase -eq 1;$b=$blocked.ToString().ToLowerInvariant()
        $frame=[uint64]$g[7].Value;$address=[uint64]$g[8].Value
        $expected=if($edge -eq 0){$frame-104-$len}elseif($edge -eq 1){$frame-103-$len}elseif($edge -eq 2){$frame+$hardware+$padding}else{$frame+$hardware+$padding-1}
        $status=if($legal){0}else{7};$value=if(!$legal){0}elseif($form -eq 6){24}else{3}
        if($Errors){$status=if($form -eq 6){if($i -lt 52){14}else{6}}elseif(!$legal){7}elseif($form -eq 3){8}else{14}
            $value=if($status -eq 14){@(11,3,3,0,15,11,24)[$form]}elseif($status -eq 6){24}else{0}}
        if([uint64]$g[1].Value -ne $Index -or [uint64]$g[3].Value -ne $form -or [uint64]$g[4].Value -ne $ops[$form] -or [uint64]$g[5].Value -ne $phase -or
            [uint64]$g[6].Value -ne $edge -or $frame%8 -ne 0 -or $address -ne $expected -or [uint64]$g[9].Value -ne $len -or [uint64]$g[10].Value -ne $hardware -or
            [uint64]$g[11].Value -ne $padding -or [uint64]$g[12].Value -ne $exc -or [uint64]$g[13].Value -ne $status -or [uint64]$g[14].Value -ne $value -or
            $g[15].Value -ne $b -or $g[16].Value -ne $b -or $g[17].Value -ne $b -or $address -le 0x20019020 -or $address+$len -ge 0x2001A000){return $false}
        $registered=[uint64]$g[18].Value;$completion=[uint64]$g[19].Value;$selection=[uint64]$g[20].Value
        if($registered -ge 200){return $false}
        if($blocked){if($completion -lt $registered -or $selection -lt $completion -or $selection -ge 200 -or ($edge -eq 0 -and $completion -ge $registered+100)){return $false}}
        elseif($completion -ne 0 -or $selection -ne 0){return $false}
        if($Errors -and $blocked -and $form -eq 3 -and $completion -ne $registered+2){return $false}
    }
    return $true
}

function Test-UartWrapOutput([string]$Output,[int]$Index,[bool]$Pressure=$false){
    if($Index -lt 0 -or $Index -ge 12){return $false}
    $prefix=if($Pressure){'UART_PRESSURE'}else{'UART_WRAP'};$repeats=if($Pressure){2000}else{1};$phases=2*$repeats
    $kind=@('read','write','rx-ready','tx-ready')[[int][Math]::Floor($Index/3)];$timeout=[int]($Index%3 -ne 0)*$repeats;$granted=$phases-$timeout
    $rx=$(if($kind -in @('read','rx-ready')){2}else{0})*$repeats;$tx=$(if($kind -eq 'write'){2056}elseif($kind -eq 'tx-ready'){2048}else{0})*$repeats
    $checksum=$(if($kind -eq 'write'){if($timeout){184916}else{184874}}elseif($kind -eq 'tx-ready'){184320}else{0})*$repeats
    $start=if($Pressure){"(?m)^UART_PRESSURE_START selector=$Index repeats=2000 phases=4000 seed=4294967280 cycles=160000 kind=$kind\s*$"}else{"(?m)^UART_WRAP_START selector=$Index seed=4294967280 kind=$kind\s*$"}
    $clock=@([regex]::Matches($Output,'(?m)^UART_WRAP_CLOCK seed=4294967280 ticks=(\d+) wraps=1 last=(\d+) seeds=1\s*$'))
    $summary="(?m)^${prefix}_SUMMARY selector=$Index phases=$phases duplicates=$phases started=$phases granted=$granted timed_out=$timeout failed=0 cancelled=0 pending=0 rx_bytes=$rx tx_bytes=$tx checksum=$checksum wire=$tx rx_pending=0 tx_pending=0 copies_zero=true valid=true\s*$"
    foreach($marker in @("${prefix}_START",'UART_WRAP_CLOCK',"${prefix}_SUMMARY")){if(@([regex]::Matches($Output,"(?m)^$marker\b")).Count -ne 1){return $false}}
    $other=if($Pressure){'UART_WRAP'}else{'UART_PRESSURE'}
    if($Output -match "(?m)^${other}_(START|RESULT|SUMMARY)\b"){return $false}
    if(@([regex]::Matches($Output,$start)).Count -ne 1 -or $clock.Count -ne 1 -or @([regex]::Matches($Output,$summary)).Count -ne 1){return $false}
    $ticks=[uint64]$clock[0].Groups[1].Value;$last=[uint64]$clock[0].Groups[2].Value
    if($ticks -le 15 -or $ticks -ge 2147483648 -or $last -ne (4294967280+$ticks)%4294967296){return $false}
    $rows=@([regex]::Matches($Output,"(?m)^${prefix}_RESULT phase=(\d+) index=(\d+) kind=(read|write|rx-ready|tx-ready) edge=(-1|0|1) registered=(\d+) deadline=(\d+) event=(\d+) delivered=(\d+) selected=(\d+) status=(\d+) value=(\d+) pending_before=(\d+) io_after=(\d+) completions=1 valid=true\s*$"))
    if($rows.Count -ne $phases -or @([regex]::Matches($Output,"(?m)^${prefix}_RESULT\b")).Count -ne $phases){return $false}
    $byPhase=@{};foreach($r in $rows){$p=[int]$r.Groups[1].Value;if($p -ge $phases -or $byPhase.ContainsKey($p)){return $false};$byPhase[$p]=$r}
    $previousSelected=0
    foreach($phase in 0..($phases-1)){
        if(!$byPhase.ContainsKey($phase)){return $false}
        $g=$byPhase[$phase].Groups;$i=if($phase%2 -eq 0){$Index}else{[int][Math]::Floor($Index/3)*3};$edge=if($phase%2 -eq 0){$Index%3-1}else{-1};$success=$edge -eq -1
        $registered=[uint64]$g[5].Value;$d=[uint64]$g[6].Value;$selected=[uint64]$g[9].Value
        $status=if($success){0}elseif($kind -eq 'write'){15}else{8};$value=if(-not $success){0}elseif($kind -eq 'read'){1}elseif($kind -eq 'write'){4}else{0}
        $io=if($kind -in @('write','tx-ready')){960+[int]($kind -eq 'write' -and $success)*4}elseif($kind -eq 'read' -and $success){0}else{1}
        if([int]$g[2].Value -ne $i -or $g[3].Value -ne $kind -or [int]$g[4].Value -ne $edge -or $registered -gt [uint32]::MaxValue -or
            $d -ne ($registered+20)%4294967296 -or [uint64]$g[7].Value -ne $d+$edge -or
            [uint64]$g[8].Value -ne $d+$(if($success){-1}else{0}) -or $selected -lt $d+5 -or $selected -gt $last -or
            [uint64]$g[10].Value -ne $status -or [uint64]$g[11].Value -ne $value -or
            [uint64]$g[12].Value -ne $(if($edge -eq 1){0}else{1}) -or [uint64]$g[13].Value -ne $io){return $false}
        if($phase -eq 0){if($registered -lt 4294967280 -or $d -ge 20){return $false}}
        elseif($registered -lt $previousSelected -or $registered -ge 4294967280){return $false}
        $previousSelected=$selected
    }
    return $true
}

function Test-QueueWrapOutput([string]$Output,[int]$Index,[bool]$Pressure=$false){
    if($Index -lt 0 -or $Index -ge 12){return $false}
    $rank=[int][Math]::Floor($Index/3);$kind=@('send','packet','raw','log')[$rank];$operation=@(6,7,22,20)[$rank]
    $prefix=if($Pressure){'QUEUE_PRESSURE'}else{'QUEUE_WRAP'};$repeats=if($Pressure){2000}else{1};$phases=2*$repeats
    $timeout=[int]($Index%3 -ne 0)*$repeats;$granted=$phases-$timeout;$deferred=[int]($Index%3 -eq 1)*$repeats
    $filled=$(if($rank -eq 0){16}else{0})*$repeats;$messages=if($rank -eq 0){18*$repeats-$timeout}else{$phases};$consumed=if($rank -eq 0){$messages-$phases}else{$timeout}
    $start=if($Pressure){"(?m)^QUEUE_PRESSURE_START selector=$Index kind=$kind operation=$operation repeats=2000 phases=4000 seed=4294967280 cycles=160000 depth=8 payload=512\s*$"}else{"(?m)^QUEUE_WRAP_START selector=$Index kind=$kind operation=$operation seed=4294967280 depth=8 payload=512\s*$"}
    $clock=@([regex]::Matches($Output,'(?m)^QUEUE_WRAP_CLOCK seed=4294967280 ticks=(\d+) wraps=1 last=(\d+) seeds=1\s*$'))
    $pairs=if($Pressure){'pairs=2000 '}else{''};$cross=if($Pressure){'cross_old=1999 '}else{''}
    $summary="(?m)^${prefix}_SUMMARY selector=$Index ${pairs}phases=$phases started=$phases granted=$granted timed_out=$timeout failed=0 cancelled=0 pending=0 queue=0 log=0 copies_zero=true filled=$filled consumed=$consumed empty=$phases deferred=$deferred messages=$messages ${cross}valid=true\s*$"
    foreach($marker in @("${prefix}_START",'QUEUE_WRAP_CLOCK',"${prefix}_SUMMARY")){if(@([regex]::Matches($Output,"(?m)^$marker\b")).Count -ne 1){return $false}}
    $other=if($Pressure){'QUEUE_WRAP'}else{'QUEUE_PRESSURE'}
    if($Output -match "(?m)^${other}_(START|RESULT|SUMMARY|DEFER|PAIR)\b"){return $false}
    if(@([regex]::Matches($Output,$start)).Count -ne 1 -or $clock.Count -ne 1 -or @([regex]::Matches($Output,$summary)).Count -ne 1){return $false}
    $ticks=[uint64]$clock[0].Groups[1].Value;$last=[uint64]$clock[0].Groups[2].Value
    if($ticks -le 15 -or $ticks -ge 2147483648 -or $last -ne (4294967280+$ticks)%4294967296){return $false}
    $rows=@([regex]::Matches($Output,"(?m)^${prefix}_RESULT round=(\d+) operation=(\d+) edge=(-1|0|1) registered=(\d+) deadline=(\d+) event=(\d+) peer=(\d+) delivered=(\d+) selected=(\d+) status=(\d+) value=(\d+) pending_before=(\d+) queued_after=(\d+) copied=true cleared=true completions=1 duplicate=1 old=(0|1) valid=true\s*$"))
    $deferPattern=if($Pressure){'(?m)^QUEUE_PRESSURE_DEFER pair=(\d+) tick=(\d+) pending=1\s*$'}else{'(?m)^QUEUE_WRAP_DEFER tick=(\d+) pending=1\s*$'}
    $defer=@([regex]::Matches($Output,$deferPattern))
    if($rows.Count -ne $phases -or @([regex]::Matches($Output,"(?m)^${prefix}_RESULT\b")).Count -ne $phases -or
        $defer.Count -ne $deferred -or @([regex]::Matches($Output,"(?m)^${prefix}_DEFER\b")).Count -ne $deferred){return $false}
    $byRound=@{};foreach($r in $rows){$n=[int]$r.Groups[1].Value;if($n -ge $phases -or $byRound.ContainsKey($n)){return $false};$byRound[$n]=$r}
    $byDefer=@{};if($Pressure){foreach($r in $defer){$n=[int]$r.Groups[1].Value;if($n -ge $repeats -or $byDefer.ContainsKey($n)){return $false};$byDefer[$n]=$r}}
    if($Pressure){
        $receipts=@([regex]::Matches($Output,'(?m)^QUEUE_PRESSURE_PAIR pair=(\d+) started=(\d+) granted=(\d+) timed_out=(\d+) pending=0 queue=0 log=0 copies_zero=true cross_old=(\d+) valid=true\s*$'))
        if($receipts.Count -ne $repeats -or @([regex]::Matches($Output,'(?m)^QUEUE_PRESSURE_PAIR\b')).Count -ne $repeats){return $false}
        foreach($pair in 0..($repeats-1)){
            $g=$receipts[$pair].Groups;$count=$pair+1;$expired=[int]($Index%3 -ne 0)*$count
            if([int]$g[1].Value -ne $pair -or [int]$g[2].Value -ne 2*$count -or [int]$g[3].Value -ne 2*$count-$expired -or
                [int]$g[4].Value -ne $expired -or [int]$g[5].Value -ne $pair){return $false}
        }
    }
    $previousSelected=0
    foreach($round in 0..($phases-1)){
        if(!$byRound.ContainsKey($round)){return $false};$g=$byRound[$round].Groups
        $edge=if($round%2 -eq 0){$Index%3-1}else{-1};$success=$edge -eq -1
        $registered=[uint64]$g[4].Value;$deadline=[uint64]$g[5].Value;$selected=[uint64]$g[9].Value
        $status=if($success){0}elseif($rank -eq 0){15}else{8};$value=if($success -and $rank -ne 0){3}else{0}
        $queued=if($rank -eq 0){7+[int]$success}else{[int](-not $success)}
        if([int]$g[2].Value -ne $operation -or [int]$g[3].Value -ne $edge -or $registered -gt [uint32]::MaxValue -or
            $deadline -ne ($registered+20)%4294967296 -or [uint64]$g[6].Value -ne $deadline+$edge -or
            [uint64]$g[7].Value -ne $deadline+$edge -or [uint64]$g[8].Value -ne $deadline+$(if($success){-1}else{0}) -or
            $selected -lt $deadline+5 -or $selected -gt $last -or [int]$g[10].Value -ne $status -or [int]$g[11].Value -ne $value -or
            [int]$g[12].Value -ne [int]($edge -ne 1) -or [int]$g[13].Value -ne $queued -or [int]$g[14].Value -ne $round%2){return $false}
        if($round%2 -eq 0 -and $Index%3 -eq 1){
            if($Pressure){$pair=[int]($round/2);if(!$byDefer.ContainsKey($pair) -or [uint64]$byDefer[$pair].Groups[2].Value -ne $deadline){return $false}}
            elseif([uint64]$defer[0].Groups[1].Value -ne $deadline){return $false}
        }
        if($round -eq 0){
            if($registered -lt 4294967280 -or $deadline -ge 20){return $false}
        }elseif($registered -lt $previousSelected -or $registered -ge 4294967280){return $false}
        $previousSelected=$selected
    }
    return $true
}

function Test-WaitWrapOutput([string]$Output,[int]$Index){
    if($Index -lt 0 -or $Index -ge 4){return $false}
    $sleep=$Index -eq 3;$kind=if($sleep){'sleep'}else{'signal'};$operation=if($sleep){2}else{4}
    $timeout=[int]($Index -in @(1,2));$waits=if($sleep){0}else{2};$granted=$waits-$timeout;$immediate=if($sleep){0}else{4};$wakes=if($sleep){2}else{0};$deferred=[int]($Index -eq 1)
    $start="(?m)^WAIT_WRAP_START selector=$Index kind=$kind operation=$operation seed=4294967280\s*$"
    $clock=@([regex]::Matches($Output,'(?m)^WAIT_WRAP_CLOCK seed=4294967280 ticks=(\d+) wraps=1 last=(\d+) seeds=1\s*$'))
    $summary="(?m)^WAIT_WRAP_SUMMARY selector=$Index phases=2 started=$waits granted=$granted timed_out=$timeout failed=0 cancelled=0 pending=0 token=false copies_zero=true immediate=$immediate sleep_wakes=$wakes deferred=$deferred valid=true\s*$"
    foreach($marker in @('WAIT_WRAP_START','WAIT_WRAP_CLOCK','WAIT_WRAP_SUMMARY')){if(@([regex]::Matches($Output,"(?m)^$marker\b")).Count -ne 1){return $false}}
    if(@([regex]::Matches($Output,$start)).Count -ne 1 -or $clock.Count -ne 1 -or @([regex]::Matches($Output,$summary)).Count -ne 1){return $false}
    $ticks=[uint64]$clock[0].Groups[1].Value;$last=[uint64]$clock[0].Groups[2].Value
    if($ticks -le 15 -or $ticks -ge 2147483648 -or $last -ne (4294967280+$ticks)%4294967296){return $false}
    $rows=@([regex]::Matches($Output,'(?m)^WAIT_WRAP_RESULT round=(0|1) operation=(\d+) edge=(-1|0|1) registered=(\d+) deadline=(\d+) event=(\d+) completed=(\d+) selected=(\d+) peer=(\d+) last_peer=(\d+) status=(\d+) value=(\d+) pending_before=(\d+) token_first=(true|false) gives=(\d+) duplicate=(\d+) old=(\d+) pre=(\d+) ready=(\d+) wakes=1 valid=true\s*$'))
    $defer=@([regex]::Matches($Output,'(?m)^WAIT_WRAP_DEFER tick=(\d+) pending=1\s*$'))
    if($rows.Count -ne 2 -or @([regex]::Matches($Output,'(?m)^WAIT_WRAP_RESULT\b')).Count -ne 2 -or
        $defer.Count -ne $deferred -or @([regex]::Matches($Output,'(?m)^WAIT_WRAP_DEFER\b')).Count -ne $deferred){return $false}
    $previous=0
    foreach($round in 0..1){
        $row=@($rows|Where-Object{[int]$_.Groups[1].Value -eq $round});if($row.Count -ne 1){return $false};$g=$row[0].Groups
        $edge=if($sleep){0}elseif($round -eq 0){$Index-1}else{-1};$success=$sleep -or $edge -eq -1
        $registered=[uint64]$g[4].Value;$d=[uint64]$g[5].Value;$selected=[uint64]$g[8].Value;$peer=[uint64]$g[9].Value;$lastPeer=[uint64]$g[10].Value
        if([int]$g[2].Value -ne $operation -or [int]$g[3].Value -ne $edge -or $registered -gt [uint32]::MaxValue -or $d -ne ($registered+20)%4294967296 -or
            [uint64]$g[6].Value -ne $d+$edge -or [uint64]$g[7].Value -ne $d+$(if($sleep -or -not $success){0}else{-1}) -or
            $selected -lt $d+5 -or $selected -gt $last -or [int]$g[11].Value -ne $(if($success){0}else{8}) -or [int]$g[12].Value -ne 0 -or
            [int]$g[13].Value -ne $(if($sleep){0}else{[int]($edge -ne 1)}) -or $g[14].Value -ne (-not $success).ToString().ToLowerInvariant() -or
            [int]$g[15].Value -ne $(if($sleep){0}else{3}) -or [int]$g[16].Value -ne [int](-not $sleep) -or
            [int]$g[17].Value -ne $(if($sleep){0}else{$round}) -or [int]$g[18].Value -ne [int]$sleep -or [int]$g[19].Value -ne [int]$sleep){return $false}
        if($sleep){if($peer -ne 0 -or $lastPeer -ne 0){return $false}}
        elseif($peer -ne $d+$edge -or $lastPeer -lt $peer -or $lastPeer -gt $selected){return $false}
        if($round -eq 0){if($registered -lt 4294967280 -or $d -ge 20){return $false};if($deferred -and [uint64]$defer[0].Groups[1].Value -ne $d){return $false}}
        elseif($registered -lt $previous -or $registered -ge 4294967280){return $false};$previous=$selected
    }
    return $true
}

function Test-NormalSnapshotOutput([string]$Output){
    $errors=@([regex]::Matches($Output,'(?m)^NORMAL_SNAPSHOT_ERROR index=(\d+) group=(\d+) role=(command|health) operation=(17|25|26|29) kind=([a-z-]+) bytes=(\d+) status=(6|7) detail=(\d+) unchanged=true samples_unchanged=true\s*$'))
    $targets=@([regex]::Matches($Output,'(?m)^NORMAL_SNAPSHOT_TARGET group=(\d+) variant=(0|1) frame=(\d+) address=(\d+) relative=(-?\d+) bytes=(\d+) valid=true\s*$'))
    $positive=@([regex]::Matches($Output,'(?m)^NORMAL_SNAPSHOT_POSITIVE group=(\d+) role=(command|health) operation=(17|25|26|29) offset=(0|1) address=(\d+) bytes=(\d+) value=(\d+) tail=true decoded=true\s*$'))
    foreach($pair in @(@('NORMAL_SNAPSHOT_ERROR',144),@('NORMAL_SNAPSHOT_TARGET',24),@('NORMAL_SNAPSHOT_POSITIVE',24),@('NORMAL_SNAPSHOT_SUMMARY',1))){if(@([regex]::Matches($Output,"(?m)^$($pair[0])\b")).Count -ne $pair[1]){return $false}}
    if($errors.Count -ne 144 -or $targets.Count -ne 24 -or $positive.Count -ne 24 -or
        @([regex]::Matches($Output,'(?m)^NORMAL_SNAPSHOT_SUMMARY errors=144 bad_address=132 invalid_argument=12 targets=24 positive=24 samples_preserved=true valid=true\s*$')).Count -ne 1){return $false}
    $index=0
    foreach($group in 0..11){
        $form=$group%6;$role=if($group -lt 6){'command'}else{'health'};$operation=@(17,25,25,26,26,29)[$form];$bytes=@(40,52,36,64,32,32)[$form]
        $names=@('null','one','kernel','peer','guard','mmio','cross-end','wrap','flash-output','live-frame','saved-prefix')
        $names+=switch($form){0{@('zero-size','short-size','long-size')}1{@('bad-kind')}3{@('bad-pid')}5{@('bad-pid')}default{@()}}
        foreach($kind in 0..($names.Count-1)){
            $row=@($errors|Where-Object{[int]$_.Groups[1].Value -eq $index});$index++;if($row.Count -ne 1){return $false};$g=$row[0].Groups
            if([int]$g[2].Value -ne $group -or $g[3].Value -ne $role -or [int]$g[4].Value -ne $operation -or $g[5].Value -ne $names[$kind] -or
                [int]$g[6].Value -ne $bytes -or [int]$g[7].Value -ne $(if($kind -lt 11){7}else{6}) -or [int]$g[8].Value -ne $(if($kind -ge 11 -and $form -eq 0){40}else{0})){return $false}
        }
        $start=if($group -lt 6){0x20018000}else{0x2001A000};$stack=$start+4096;$end=$start+8192
        foreach($variant in 0..1){
            $row=@($targets|Where-Object{[int]$_.Groups[1].Value -eq $group -and [int]$_.Groups[2].Value -eq $variant});if($row.Count -ne 1){return $false};$g=$row[0].Groups
            $frame=[long]$g[3].Value;$address=[long]$g[4].Value;$relative=if($variant -eq 0){24}else{-104}
            if($frame%8 -ne 0 -or $frame -lt $stack+32 -or $frame+32 -gt $end -or [long]$g[5].Value -ne $relative -or
                $address-$frame -ne $relative -or $address -lt $stack+32 -or $address+$bytes -gt $end -or [int]$g[6].Value -ne $bytes){return $false}
            $row=@($positive|Where-Object{[int]$_.Groups[1].Value -eq $group -and [int]$_.Groups[4].Value -eq $variant});if($row.Count -ne 1){return $false};$g=$row[0].Groups;$address=[uint64]$g[5].Value
            if($g[2].Value -ne $role -or [int]$g[3].Value -ne $operation -or $address%4 -ne $variant -or $address -lt $start -or $address+$bytes -gt $stack -or
                [int]$g[6].Value -ne $bytes -or [int]$g[7].Value -ne $(if($form -eq 4){6}else{$bytes})){return $false}
        }
    }
    return $index -eq 144
}

function Test-NormalRpcOutput([string]$Output){
    $counts=@{NORMAL_RPC_ERROR=141;NORMAL_RPC_TARGET=15;NORMAL_RPC_BLOCK=4;NORMAL_RPC_RECOVERY=3;NORMAL_RPC_SUMMARY=1}
    foreach($key in $counts.Keys){if([regex]::Matches($Output,"(?m)^$key\b").Count -ne $counts[$key]){return $false}}
    if([regex]::Matches($Output,'(?m)^NORMAL_RPC_SUMMARY errors=141 bad_address=100 invalid_argument=31 short=10 targets=15 transactions=3 blocked=4 added_failed=4 stale_replies=3 pending=0 valid=true\s*$').Count -ne 1){return $false}
    $rows=[regex]::Matches($Output,'(?m)^NORMAL_RPC_ERROR index=(\d+) group=(\d+) role=(command|rx|health|sender) operation=(9|10|11|12) kind=([a-z-]+) bytes=(\d+) status=(6|7|14) detail=(\d+) unchanged=true calls_unchanged=true\s*$')
    $targets=[regex]::Matches($Output,'(?m)^NORMAL_RPC_TARGET index=(\d+) frame=(\d+) address=(\d+) relative=(-?\d+) bytes=(\d+) valid=true\s*$')
    if($rows.Count -ne 141 -or $targets.Count -ne 15){return $false}
    $byIndex=@{};$targetByIndex=@{}
    foreach($row in $rows){$i=[int]$row.Groups[1].Value;if($byIndex.ContainsKey($i)){return $false};$byIndex[$i]=$row.Groups}
    foreach($row in $targets){$i=[int]$row.Groups[1].Value;if($targetByIndex.ContainsKey($i)){return $false};$targetByIndex[$i]=$row.Groups}
    $index=0;$targetCount=0
    foreach($group in 0..9){
        $op=@(9,9,9,10,10,11,11,12,12,12)[$group];$role=@('command','command','health','sender','rx','sender','rx','command','command','health')[$group]
        $input=$op -in @(9,11);$limit=@(192,16,16,192,16,192,32,192,32,32)[$group];$header=if($op -eq 10){12}else{8}
        $names=@('null','one','kernel','peer','guard','mmio','cross-end','wrap');if(!$input){$names+='flash-output'};$names+='live-frame';if(!$input){$names+='saved-prefix'}
        $ranges=$names.Count
        $names+=switch($op){9{@('too-long','wait-mode','wait-range')}10{@('zero-cap','short-cap','long-cap','wait-mode','wait-range')}11{@('too-long','zero-id')}12{@('zero-cap','short-cap','long-cap','zero-id','wait-mode','wait-range')}}
        foreach($kind in 0..($names.Count-1)){
            if(!$byIndex.ContainsKey($index)){return $false};$g=$byIndex[$index];$extra=$kind-$ranges
            $status=if($extra -lt 0){7}elseif(!$input -and $extra -lt 2){14}else{6}
            $bytes=if($input){if($extra -eq 0){$limit+1}else{3}}else{switch($extra){0{0}1{$header-1}2{$header+193}default{64}}}
            $detail=if($input -and $extra -eq 0){$limit}elseif(!$input -and $extra -in @(0,1)){$header}elseif(!$input -and $extra -eq 2){$header+192}else{0}
            if([int]$g[2].Value -ne $group -or $g[3].Value -ne $role -or [int]$g[4].Value -ne $op -or $g[5].Value -ne $names[$kind] -or
                [int]$g[6].Value -ne $bytes -or [int]$g[7].Value -ne $status -or [int]$g[8].Value -ne $detail){return $false}
            if($names[$kind] -in @('live-frame','saved-prefix')){
                if(!$targetByIndex.ContainsKey($index)){return $false};$t=$targetByIndex[$index];$targetCount++
                $bounds=switch($role){command{@(0x20019000,0x2001A000)}health{@(0x2001B000,0x2001C000)}rx{@(0x2001C800,0x2001D000)}sender{@(0x20016000,0x20018000)}}
                $frame=[long]$t[2].Value;$address=[long]$t[3].Value;$delta=if($names[$kind] -eq 'live-frame'){24}else{-104}
                if($frame%8 -ne 0 -or $frame -lt $bounds[0]+32 -or $frame+32 -gt $bounds[1] -or $address -lt $bounds[0]+32 -or $address+$bytes -gt $bounds[1] -or
                    [long]$t[4].Value -ne $delta -or $address-$frame -ne $delta -or [int]$t[5].Value -ne $bytes){return $false}
            }elseif($targetByIndex.ContainsKey($index)){return $false}
            $index++
        }
    }
    $blocks=[regex]::Matches($Output,'(?m)^NORMAL_RPC_BLOCK index=(\d+) pid=(\d+) transaction=(\d+) operation=(10|12) frame=(\d+) status=14 detail=(\d+) delivered=true selected=true\s*$')
    $recover=[regex]::Matches($Output,'(?m)^NORMAL_RPC_RECOVERY transaction=(\d+) id=(\d+) opcode=(\d+) request=(\d+) response=(\d+) short_accept=1 short_wait=1 duplicate_reply=1 stale_wait=1 valid=true\s*$')
    if($blocks.Count -ne 4 -or $recover.Count -ne 3){return $false}
    $seen=@{}
    foreach($row in $blocks){$g=$row.Groups;$i=[int]$g[1].Value;if($i -gt 3 -or $seen.ContainsKey($i)){return $false};$seen[$i]=$true
        $rx=$i -in @(1,2);$frame=[long]$g[5].Value;$bounds=if($rx){@(0x2001C800,0x2001D000)}else{@(0x20019000,0x2001A000)}
        if([int]$g[2].Value -ne $(if($rx){2}else{1}) -or [int]$g[3].Value -ne @(0,1,2,2)[$i] -or [int]$g[4].Value -ne $(if($rx){10}else{12}) -or
            [int]$g[6].Value -ne @(200,28,28,40)[$i] -or $frame%8 -ne 0 -or $frame -lt $bounds[0]+32 -or $frame+32 -gt $bounds[1]){return $false}
    }
    $seen=@{}
    foreach($row in $recover){$g=$row.Groups;$i=[int]$g[1].Value;if($i -gt 2 -or $seen.ContainsKey($i)){return $false};$seen[$i]=$true
        if([int]$g[2].Value -ne $i+1 -or [int]$g[3].Value -ne 40961+$i -or [int]$g[4].Value -ne $(if($i -eq 0){192}else{16}) -or
            [int]$g[5].Value -ne $(if($i -eq 0){192}else{32})){return $false}
    }
    return $index -eq 141 -and $targetCount -eq 15
}

function Test-NormalIoOutput([string]$Output){
    foreach($pair in @(@('NORMAL_IO_ERROR',123),@('NORMAL_IO_TARGET',12),@('NORMAL_IO_BLOCK',5),@('NORMAL_IO_SUMMARY',1))){if([regex]::Matches($Output,"(?m)^$($pair[0])\b").Count -ne $pair[1]){return $false}}
    if([regex]::Matches($Output,'(?m)^NORMAL_IO_SUMMARY errors=123 bad_address=94 invalid_argument=21 denied=6 short=2 targets=12 read_calls=4 write_calls=4 app_rx=64 cnc_rx=64 app_tx=512 cnc_tx=192 records=14 bytes=2066 dropped=2 high_water=8 blocked=5 pending=0 valid=true\s*$').Count -ne 1){return $false}
    $rows=[regex]::Matches($Output,'(?m)^NORMAL_IO_ERROR index=(\d+) group=(\d+) role=(command|rx|tx|health|sender) operation=(13|14|19|20) kind=([a-z-]+) bytes=(\d+) status=(3|6|7|14) detail=(\d+) unchanged=true\s*$')
    $targets=[regex]::Matches($Output,'(?m)^NORMAL_IO_TARGET index=(\d+) frame=(\d+) address=(\d+) relative=(-?\d+) bytes=(\d+) valid=true\s*$')
    if($rows.Count -ne 123 -or $targets.Count -ne 12){return $false};$byIndex=@{};$byTarget=@{}
    foreach($r in $rows){$i=[int]$r.Groups[1].Value;if($byIndex.ContainsKey($i)){return $false};$byIndex[$i]=$r.Groups}
    foreach($r in $targets){$i=[int]$r.Groups[1].Value;if($byTarget.ContainsKey($i)){return $false};$byTarget[$i]=$r.Groups}
    $index=0;$targetCount=0
    foreach($group in 0..8){
        $role=@('rx','sender','tx','sender','command','rx','health','sender','tx')[$group];$op=@(13,13,14,14,19,19,19,19,20)[$group]
        $input=$op -in @(14,19);$limit=if($op -eq 13){64}elseif($group -eq 3){192}else{512}
        $names=@('null','one','kernel','peer','guard','mmio','cross-end','wrap');if(!$input){$names+='flash-output'};$names+='live-frame';if(!$input){$names+='saved-prefix'}
        $names+=switch($op){13{@('zero-size','too-long','wait-mode','wait-range','wait-for-denied','wait-forever-denied')}
            14{@('too-long','empty-one','wait-mode','wait-range');if($group -eq 3){@('wait-for-denied','wait-forever-denied')}}
            19{@('too-long','empty-one')}20{@('too-long','wait-mode','wait-range','zero-cap','short-cap','empty-one')}}
        foreach($name in $names){
            if(!$byIndex.ContainsKey($index)){return $false};$g=$byIndex[$index]
            $bytes=switch($name){zero-size{0}zero-cap{0}empty-one{0}too-long{$limit+1}short-cap{511}default{3}}
            $status=switch($name){wait-for-denied{3}wait-forever-denied{3}zero-cap{14}short-cap{14}too-long{6}zero-size{6}wait-mode{6}wait-range{6}default{7}}
            $detail=switch($name){too-long{$limit}zero-size{$limit}zero-cap{512}short-cap{512}default{0}}
            if([int]$g[2].Value -ne $group -or $g[3].Value -ne $role -or [int]$g[4].Value -ne $op -or $g[5].Value -ne $name -or [int]$g[6].Value -ne $bytes -or [int]$g[7].Value -ne $status -or [int]$g[8].Value -ne $detail){return $false}
            if($name -in @('live-frame','saved-prefix')){
                if(!$byTarget.ContainsKey($index)){return $false};$t=$byTarget[$index];$targetCount++
                $bounds=switch($role){command{@(0x20019000,0x2001A000)}rx{@(0x2001C800,0x2001D000)}tx{@(0x2001D800,0x2001E000)}health{@(0x2001B000,0x2001C000)}sender{@(0x20016000,0x20018000)}}
                $frame=[long]$t[2].Value;$address=[long]$t[3].Value;$delta=if($name -eq 'live-frame'){24}else{-104}
                if($frame%8 -ne 0 -or $frame -lt $bounds[0]+32 -or $frame+32 -gt $bounds[1] -or $address -lt $bounds[0]+32 -or $address+$bytes -gt $bounds[1] -or
                    [long]$t[4].Value -ne $delta -or $address-$frame -ne $delta -or [int]$t[5].Value -ne $bytes){return $false}
            }elseif($byTarget.ContainsKey($index)){return $false};$index++
        }
    }
    $blocks=[regex]::Matches($Output,'(?m)^NORMAL_IO_BLOCK index=(\d+) drain=(\d+) frame=(\d+) address=(\d+) status=0 value=(\d+) delivered=true selected=true\s*$')
    if($blocks.Count -ne 5){return $false};$seen=@{}
    foreach($r in $blocks){$g=$r.Groups;$i=[int]$g[1].Value;if($i -gt 4 -or $seen.ContainsKey($i)){return $false};$seen[$i]=$true
        $frame=[long]$g[3].Value;$address=[long]$g[4].Value
        if([int]$g[2].Value -ne @(8,9,10,12,13)[$i] -or [int]$g[5].Value -ne @(512,0,512,512,0)[$i] -or $frame%8 -ne 0 -or $frame -lt 0x2001D820 -or $frame+32 -gt 0x2001E000 -or $address -lt 0x2001D000 -or $address+512 -gt 0x2001D800){return $false}
    }
    return $index -eq 123 -and $targetCount -eq 12
}

function Test-NormalScalarOutput([string]$Output){
    foreach($pair in @(@('NORMAL_SCALAR_ERROR',48),@('NORMAL_SCALAR_POSITIVE',14),@('NORMAL_SCALAR_SLEEP',1),@('NORMAL_SCALAR_HEARTBEAT',1),@('NORMAL_SCALAR_SUMMARY',1))){if([regex]::Matches($Output,"(?m)^$($pair[0])\b").Count -ne $pair[1]){return $false}}
    if([regex]::Matches($Output,'(?m)^NORMAL_SCALAR_SUMMARY errors=48 invalid_handle=16 wrong_type=16 invalid_argument=10 denied=6 positives=14 zero_sleep=1 maximum_registered=1 physical_verified=false valid=true\s*$').Count -ne 1){return $false}
    $rows=[regex]::Matches($Output,'(?m)^NORMAL_SCALAR_ERROR index=(\d+) group=(\d+) role=(command|rx|tx|health|sender) operation=(1|2|8|16|23|24|27|28) kind=([a-z-]+) handle=(\d+) status=(3|4|5|6) detail=(\d+) unchanged=true heartbeats_unchanged=true\s*$')
    if($rows.Count -ne 48){return $false};$byIndex=@{}
    foreach($r in $rows){$i=[int]$r.Groups[1].Value;if($byIndex.ContainsKey($i)){return $false};$byIndex[$i]=$r.Groups}
    $index=0
    foreach($group in 0..8){
        $op=@(1,2,8,16,23,24,27,28,24)[$group];$role=@('command','command','command','tx','command','health','command','command','command')[$group]
        $canonical=switch($op){1{3221292800L}2{3221292800L}8{3221291525L}16{3221291777L}23{3221292292L}24{3221292292L}default{3221292035L}}
        $names=if($group -eq 8){@('nonmanager')*4}else{@('prefix','slot','kind-tag','object-kind')}
        if($group -eq 1){$names+=@('half-range','max-ms')};if($group -eq 2){$names+='direction'}
        if($group -eq 3){$names+=@('direction','zero-space','long-space','wait-mode','wait-range')};if($group -in @(6,7)){$names+=@('upper-plus-one','max-value')}
        foreach($kind in 0..($names.Count-1)){
            if(!$byIndex.ContainsKey($index)){return $false};$g=$byIndex[$index];$name=$names[$kind]
            $who=if($group -eq 8){@('command','rx','tx','sender')[$kind]}else{$role}
            $handle=switch($name){prefix{$canonical -bxor 65536}slot{($canonical -band 4294967040L)+255}kind-tag{$canonical -bxor 256}
                object-kind{if($op -in @(1,2)){3221292292L}else{3221292800L}}direction{if($group -eq 2){3221291528L}else{3221291778L}}default{$canonical}}
            $status=switch($name){prefix{4}slot{4}kind-tag{5}object-kind{5}direction{3}nonmanager{3}default{6}}
            $detail=if($name -in @('zero-space','long-space')){512}else{0}
            if([int]$g[2].Value -ne $group -or $g[3].Value -ne $who -or [int]$g[4].Value -ne $op -or $g[5].Value -ne $name -or
                [uint64]$g[6].Value -ne $handle -or [int]$g[7].Value -ne $status -or [int]$g[8].Value -ne $detail){return $false};$index++
        }
    }
    $positive=[regex]::Matches($Output,'(?m)^NORMAL_SCALAR_POSITIVE index=(\d+) role=(command|tx) operation=(1|8|16|23|27|28) argument=(\d+) mode=(\d+) ticks=(\d+) status=0 value=(\d+) verified=true\s*$')
    if($positive.Count -ne 14){return $false};$seen=@{};$clock=0L
    foreach($r in $positive){$g=$r.Groups;$i=[int]$g[1].Value;if($i -gt 13 -or $seen.ContainsKey($i)){return $false};$seen[$i]=$true
        $who=if($i -ge 9 -and $i -le 12){'tx'}else{'command'};$op=@(1,8,23,27,27,27,28,28,28,16,16,16,16,23)[$i]
        $arg=@(0,0,0,0,1,2,0,100,0,1,512,512,1,0)[$i];$mode=if($i -eq 11){2}elseif($i -eq 12){1}else{0};$ticks=[int]($i -eq 12);$value=[uint64]$g[7].Value
        if($g[2].Value -ne $who -or [int]$g[3].Value -ne $op -or [int]$g[4].Value -ne $arg -or [int]$g[5].Value -ne $mode -or [int]$g[6].Value -ne $ticks -or
            ($i -eq 0 -and $value -ge 200) -or ($i -ne 0 -and $value -ne 0)){return $false};if($i -eq 0){$clock=$value}
    }
    $sleep=[regex]::Matches($Output,'(?m)^NORMAL_SCALAR_SLEEP zero_registered=(\d+) zero_deadline=(\d+) zero_expired=(\d+) zero_selected=(\d+) zero_returned=(\d+) max_registered=(\d+) max_deadline=(\d+) max_member=true\s*$')
    $hb=[regex]::Matches($Output,'(?m)^NORMAL_SCALAR_HEARTBEAT before=(\d+) after=(\d+) only_current=true advanced=true\s*$')
    if($sleep.Count -ne 1 -or $hb.Count -ne 1){return $false};$g=$sleep[0].Groups
    $z=[uint64]$g[1].Value;$d=[uint64]$g[2].Value;$expired=[uint64]$g[3].Value;$selected=[uint64]$g[4].Value;$returned=[uint64]$g[5].Value;$m=[uint64]$g[6].Value;$md=[uint64]$g[7].Value
    return $index -eq 48 -and $clock -le $z -and $d -eq $z+1 -and $expired -eq $d -and $selected -ge $d -and $returned -ge $selected -and
        $m -ge $returned -and $m -lt 200 -and $md -eq ($m+2147483647)%4294967296 -and [uint64]$hb[0].Groups[1].Value -le $z -and
        [uint64]$hb[0].Groups[2].Value -eq $returned -and [uint64]$hb[0].Groups[2].Value -gt [uint64]$hb[0].Groups[1].Value
}

function Capture([string]$Exe, [string[]]$Arguments, [string]$Label, [int]$Limit, [string]$TestCase = "core") {
    $info = New-Object System.Diagnostics.ProcessStartInfo
    $info.FileName = $Exe
    $info.Arguments = ($Arguments | ForEach-Object { Quote-Arg $_ }) -join ' '
    $info.WorkingDirectory = $root
    $info.EnvironmentVariables['CORTEXOS_MPU_CASE'] = $TestCase
    $info.EnvironmentVariables['CORTEXOS_QEMU_MAP_PATH'] = Join-Path $run "$Label.map"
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
        $timeout = -not $p.WaitForExit($Limit * 1000)
        if ($timeout) { $p.Kill(); $p.WaitForExit() }
        $out = $outTask.GetAwaiter().GetResult()
        $err = $errTask.GetAwaiter().GetResult()
        [IO.File]::WriteAllText((Join-Path $run "$Label.stdout.log"), $out)
        [IO.File]::WriteAllText((Join-Path $run "$Label.stderr.log"), $err)
        if ($out) { Write-Host $out.TrimEnd() }
        if ($err) { Write-Host $err.TrimEnd() }
        [pscustomobject]@{ executable = $Exe; arguments = $Arguments; case = $TestCase; exit_code = $p.ExitCode; timed_out = $timeout; stdout = $out; stderr = $err }
    } finally { $p.Dispose() }
}

$metadata = [ordered]@{
    started_at = (Get-Date).ToString('o'); profile = $profile; machine = 'netduinoplus2'
    source_commit = (& git -C $root rev-parse HEAD); status = 'incomplete'
    cases = @($Case); distribution = $WslDistribution; startup_indexes = @($StartupIndex)
    clock = $clock
    timing_hooks = [bool]$TimingHooks
    svc_envelope = [bool]$SvcEnvelope
    lse_reference = [bool]$LseReference
    svc_entry_scratch = [bool]$SvcEntryScratch
    uart_pressure = [bool]$UartPressure
    queue_pressure = [bool]$QueuePressure
    rpc_reply_pressure = [bool]$RpcReplyPressure
    rpc_submit_pressure = [bool]$RpcSubmitPressure
    wait_pressure = [bool]$WaitPressure
    output_pressure = [bool]$OutputPressure
    reference_pressure = [bool]$ReferencePressure
    reference_isolation = [bool]$ReferenceIsolation
    reference_preflight = [bool]$ReferencePreflight
    reference_authorization = [bool]$ReferenceAuthorization
    reference_rpc_late = [bool]$ReferenceRpcLate
    reference_rpc_late_indices = $(if($ReferenceRpcLate){@($ReferenceRpcLateIndex)}else{@()})
    target_timing = $false
}
try {
    if ($StartupIndex.Count -gt 0 -and $Case -notcontains 'protected-startup') { throw 'StartupIndex requires protected-startup' }
    if ($FaultIndex.Count -gt 0 -and ($Case.Count -ne 1 -or $Case[0] -ne 'fault-matrix')) { throw 'FaultIndex requires only fault-matrix' }
    if (@($FaultIndex | Sort-Object -Unique).Count -ne $FaultIndex.Count) { throw 'FaultIndex must not contain duplicates' }
    if (@($StartupIndex | Sort-Object -Unique).Count -ne $StartupIndex.Count) { throw 'StartupIndex must not contain duplicates' }
    $wsl = (Get-Command wsl -ErrorAction Stop).Source
    $cargo = (Get-Command cargo -ErrorAction Stop).Source
    $prefix = @('-d', $WslDistribution, '--exec')
    $version = Capture $wsl ($prefix + @($Qemu, '--version')) 'qemu-version' 30
    if ($version.exit_code -ne 0 -or $version.timed_out) { throw 'QEMU unavailable' }
    $metadata.qemu = $version.stdout.Trim()
    $metadata.rustc = (Capture (Get-Command rustc).Source @('--version') 'rustc-version' 15).stdout.Trim()
    $metadata.sources = @(
        'src/kernel.rs', 'src/task/mod.rs', 'src/task/critical.rs', 'src/ipc/rx_spsc.rs', 'src/timer/mod.rs',
        'tests/fixtures/context_probe/src/mixed.rs', 'tests/fixtures/context_probe/src/mixed.S',
        'src/reference_app.rs', 'src/reference_app_config.rs', 'src/reference_boot.rs',
        'tests/qemu_mpu/src/reference_main.rs', 'tests/qemu_mpu/src/reference_case.rs', 'tests/qemu_mpu/src/reference_fixture.rs',
        'tests/qemu_mpu/src/reference_pressure_case.rs', 'tests/qemu_mpu/src/reference_pressure_fixture.rs',
        'tests/qemu_mpu/src/reference_pressure_task.rs', 'scripts/lib/reference_pressure.ps1',
        'tests/qemu_mpu/src/reference_isolation_case.rs', 'tests/qemu_mpu/src/reference_isolation_fixture.rs',
        'scripts/lib/reference_isolation.ps1',
        'tests/qemu_mpu/src/reference_preflight_fixture.rs', 'tests/qemu_mpu/src/reference_preflight_task.rs',
        'tests/qemu_mpu/src/reference_preflight_cases.rs', 'scripts/lib/reference_preflight.ps1',
        'tests/qemu_mpu/src/reference_authorization_case.rs', 'tests/qemu_mpu/src/reference_authorization_fixture.rs',
        'tests/qemu_mpu/src/svc_frame_lookup_fixture.rs',
        'scripts/lib/reference_authorization.ps1',
        'tests/qemu_mpu/src/reference_rpc_late_case.rs', 'tests/qemu_mpu/src/reference_rpc_late_fixture.rs',
        'scripts/lib/reference_rpc_late.ps1',
        'src/arch/cortex_m/timing_epoch.rs', 'tests/qemu_mpu/src/timing_epoch_main.rs',
        'src/arch/cortex_m/timing_clock.rs','src/arch/cortex_m/timing_mask.S','src/arch/cortex_m/timing_mask_reference.S',
        'src/task/timing.rs','src/task/timing_state.rs','src/task/timing_window.rs',
        'src/task/timing_runtime/Cargo.toml','src/task/timing_runtime/lib.rs','src/task/timing_runtime/engine.rs',
        'src/task/timing_envelope.rs','src/task/timing_envelope_state.rs',
        'tests/qemu_mpu/src/timing_fixture.rs',
        'tests/qemu_mpu/src/svc_envelope_fixture.rs','scripts/lib/svc_envelope_output.ps1',
        'tests/qemu_mpu/src/lse_fixture.rs','src/task/timing_runtime/lse.rs','src/bsp/f411_lse_state.rs',
        'tests/qemu_mpu/src/svc_entry_scratch.rs','tests/qemu_mpu/src/svc_entry_scratch.S',
        'src/task/domain.rs', 'src/task/tcb.rs', 'src/task/scheduler.rs', 'src/task/context.rs',
        'src/task/fault.rs', 'src/task/fault_text.rs', 'src/arch/cortex_m/fault_state.rs', 'src/bsp/f411_fault_uart.rs',
        'src/log.rs', 'src/sync/mutex.rs', 'tests/qemu_mpu/src/fault_fixture.rs', 'tests/qemu_mpu/src/fault_case.rs',
        'tests/qemu_mpu/src/pendsv_boundary_fixture.rs',
        'tests/qemu_mpu/src/irq_fixture.rs', 'tests/qemu_mpu/src/irq_fixture.S', 'tests/qemu_mpu/src/irq_case.rs',
        'src/task/protection.rs', 'src/task/probe.rs', 'src/task/diagnostics.rs', 'src/task/service_policy.rs',
        'tests/qemu_mpu/src/probe_frame_fixture.rs',
        'src/task/image.rs', 'src/app_state.rs', 'src/cnc_state.rs', 'src/app_protocol.rs', 'src/cnc_gcode.rs', 'src/cnc_engine.rs', 'src/cnc_rpc.rs',
        'src/task/wait.rs',
        'src/task/syscall_abi.rs', 'src/task/user_buffer.rs',
        'src/task/channel.rs', 'src/task/message.rs', 'src/task/deadline_probe.rs', 'src/task/rpc.rs', 'src/task/rpc_runtime.rs', 'src/task/rpc_probe.rs', 'src/task/sender_probe.rs',
        'src/task/uart.rs', 'src/task/uart_runtime.rs', 'src/ipc/ringbuf_core.rs', 'src/ipc/rx_stream.rs', 'tests/qemu_mpu/src/uart_io.rs', 'tests/qemu_mpu/src/uart_fixture.rs',
        'tests/qemu_mpu/src/uart_deadline_case.rs', 'tests/qemu_mpu/src/uart_deadline_fixture.rs',
        'tests/qemu_mpu/src/uart_pressure_case.rs',
        'tests/qemu_mpu/src/uart_rewait_fixture.rs',
        'tests/qemu_mpu/src/uart_multi_case.rs','tests/qemu_mpu/src/uart_multi_fixture.rs',
        'tests/qemu_mpu/src/normal_abi_main.rs','tests/qemu_mpu/src/normal_abi_fixture.rs','tests/qemu_mpu/src/normal_abi_cases.rs',
        'tests/qemu_mpu/src/normal_snapshot_cases.rs','tests/qemu_mpu/src/normal_snapshot_fixture.rs',
        'tests/qemu_mpu/src/normal_rpc_cases.rs','tests/qemu_mpu/src/normal_rpc_fixture.rs','tests/qemu_mpu/src/normal_rpc_model.rs',
        'tests/qemu_mpu/src/normal_io_cases.rs','tests/qemu_mpu/src/normal_io_fixture.rs','tests/qemu_mpu/src/normal_message_model.rs',
        'tests/qemu_mpu/src/normal_scalar_cases.rs','tests/qemu_mpu/src/normal_scalar_fixture.rs',
        'tests/qemu_mpu/src/snapshot_context_main.rs','tests/qemu_mpu/src/snapshot_context_case.rs',
        'tests/qemu_mpu/src/snapshot_context_fixture.rs','tests/qemu_mpu/src/snapshot_context.S',
        'tests/qemu_mpu/src/data_context_main.rs','tests/qemu_mpu/src/data_context_case.rs',
        'tests/qemu_mpu/src/data_context_fixture.rs','tests/qemu_mpu/src/data_context.S','tests/qemu_mpu/src/data_message_model.rs',
        'tests/qemu_mpu/src/data_error_case.rs',
        'tests/qemu_mpu/src/case_kind.rs',
        'tests/qemu_mpu/src/rpc_deadline_case.rs', 'tests/qemu_mpu/src/rpc_deadline_fixture.rs',
        'tests/qemu_mpu/src/rpc_identity_fixture.rs', 'tests/qemu_mpu/src/rpc_identity_model.rs', 'scripts/lib/rpc_identity.ps1',
        'tests/qemu_mpu/src/rpc_reply_pressure_case.rs', 'scripts/lib/rpc_reply_pressure.ps1',
        'tests/qemu_mpu/src/rpc_accept_case.rs', 'tests/qemu_mpu/src/rpc_accept_fixture.rs',
        'tests/qemu_mpu/src/rpc_submit_case.rs', 'tests/qemu_mpu/src/rpc_submit_fixture.rs',
        'tests/qemu_mpu/src/rpc_submit_pressure_case.rs', 'scripts/lib/rpc_submit_pressure.ps1',
        'tests/qemu_mpu/src/queue_wrap_case.rs', 'tests/qemu_mpu/src/queue_wrap_fixture.rs',
        'tests/qemu_mpu/src/queue_pressure_case.rs',
        'tests/qemu_mpu/src/wait_wrap_case.rs', 'tests/qemu_mpu/src/wait_wrap_fixture.rs',
        'tests/qemu_mpu/src/wait_pressure_case.rs', 'scripts/lib/wait_pressure.ps1',
        'tests/qemu_mpu/src/trusted_stack.rs',
        'src/output.rs', 'src/output_services.rs', 'tests/qemu_mpu/src/output_fixture.rs',
        'src/monitor.rs', 'src/task/health.rs', 'src/task/health_runtime.rs', 'src/platform/diagnostics.rs',
        'src/task/stack_sample.rs',
        'src/arch/cortex_m/msp.rs', 'src/arch/cortex_m/msp_state.rs', 'src/arch/cortex_m/msp.S',
        'tests/qemu_mpu/src/msp_fixture.rs',
        'src/rx_stats.rs', 'src/rx_stats_services.rs', 'tests/qemu_mpu/src/rx_stats_fixture.rs',
        'src/health_worker.rs', 'src/health_worker_services.rs', 'tests/qemu_mpu/src/health_worker_fixture.rs',
        'src/tx_worker.rs', 'src/tx_worker_services.rs', 'src/cnc_output.rs', 'tests/qemu_mpu/src/tx_worker_fixture.rs',
        'tests/qemu_mpu/src/output_pressure_case.rs', 'tests/qemu_mpu/src/output_pressure_fixture.rs','scripts/lib/output_pressure.ps1',
        'src/sender_worker.rs', 'src/sender_worker_services.rs', 'tests/qemu_mpu/src/sender_worker_fixture.rs',
        'src/rx_worker.rs', 'src/rx_worker_services.rs', 'tests/qemu_mpu/src/rx_worker_fixture.rs',
        'src/command_worker.rs', 'src/command_worker_services.rs', 'src/command_output.rs', 'tests/qemu_mpu/src/command_worker_fixture.rs',
        'src/protected_app_config.rs', 'src/protected_app.rs', 'src/protected_boot.rs',
        'src/protected_startup.rs', 'tests/qemu_mpu/src/protected_startup_fixture.rs', 'tests/qemu_mpu/src/startup_case.rs',
        'tests/qemu_mpu/src/capacity_program.rs', 'tests/qemu_mpu/src/capacity_fixture.rs',
        'tests/qemu_mpu/src/rpc_timing.rs',
        'tests/qemu_mpu/src/bridge_program.rs', 'tests/qemu_mpu/src/bridge_control_fixture.rs',
        'tests/qemu_mpu/src/slow_tx_program.rs', 'tests/qemu_mpu/src/slow_tx_fixture.rs',
        'tests/qemu_mpu/src/output_fairness_program.rs', 'tests/qemu_mpu/src/output_fairness_fixture.rs',
        'tests/qemu_mpu/src/joint_load_program.rs', 'tests/qemu_mpu/src/joint_load_fixture.rs',
        'tests/qemu_mpu/src/baseline_ack_program.rs','tests/qemu_mpu/src/baseline_ack_fixture.rs',
        'src/bsp/f411_boot_banner.rs',
        'tests/qemu_mpu/src/boot_rollback.rs',
        'tests/qemu_mpu/src/boot_binding_image.rs', 'tests/qemu_mpu/src/boot_binding_scheduler.rs',
        'tests/qemu_mpu/src/domain_case.rs', 'tests/qemu_mpu/src/domain_matrix.rs',
        'src/arch/cortex_m/startup.rs', 'src/arch/cortex_m/startup_config.rs',
        'src/bsp/f411_interrupt_policy.rs',
        'tests/qemu_mpu/src/interrupt_policy_fixture.rs',
        'src/arch/cortex_m/task_frame.rs',
        'tests/qemu_mpu/src/fp_fixture.rs', 'tests/qemu_mpu/src/fp_fixture.S',
        'tests/qemu_mpu/src/health_fixture.rs', 'tests/qemu_mpu/src/health_io.rs',
        'src/arch/cortex_m/mpu.rs', 'src/arch/cortex_m/mpu_region.rs', 'src/arch/cortex_m/boot.S', 'src/arch/cortex_m/pendsv.S', 'src/arch/cortex_m/fault.S',
        'src/timer/systick.rs', 'src/timer/soft_timer.rs', 'memory/f411-protected.x', '.cargo/config.toml',
        'tests/qemu_mpu/Cargo.toml', 'tests/qemu_mpu/Cargo.lock', 'tests/qemu_mpu/build.rs', 'tests/qemu_mpu/src/main.rs',
        'scripts/test/run_qemu_mpu.ps1', 'scripts/lib/qemu_clock.ps1'
    ) | ForEach-Object { [pscustomobject]@{ path = $_; sha256 = (Get-FileHash -LiteralPath (Join-Path $root $_) -Algorithm SHA256).Hash } }
    foreach($source in $metadata.sources) {
        $snapshot=Join-Path $run ("inputs/"+$source.path)
        $null=New-Item -ItemType Directory -Path (Split-Path -Parent $snapshot) -Force
        Copy-Item -LiteralPath (Join-Path $root $source.path) -Destination $snapshot
        if((Get-FileHash -LiteralPath $snapshot -Algorithm SHA256).Hash -ne $source.sha256){throw "Input snapshot changed: $($source.path)"}
    }
    $target = Join-Path $root 'runs/qemu-mpu-build'
    foreach ($item in $Case) {
        $args = @('build', '--locked', '--manifest-path', (Join-Path $root 'tests/qemu_mpu/Cargo.toml'),
            '--target', 'thumbv7em-none-eabihf', '--target-dir', $target)
        $binary = if ($item -eq 'reference-app') {'cortexos-qemu-reference'} elseif ($item -eq 'timing-epoch') {'cortexos-qemu-timing-epoch'} elseif ($item -eq 'normal-abi') {'cortexos-qemu-normal-abi'} elseif($item -eq 'snapshot-context'){'cortexos-qemu-snapshot-context'} elseif($item -in @('data-context','data-errors')){'cortexos-qemu-data-context'} else {'cortexos-qemu-mpu'}
        $args += @('--bin', $binary)
        if ($TimingHooks -and $item -ne 'reference-app') { $args += @('--no-default-features', '--features', 'timing-hooks') }
        if ($item -eq 'protected-startup' -and !$TimingHooks) { $args += @('--no-default-features', '--features', 'mpu') }
        if ($item -eq 'reference-app') { $args += @('--no-default-features', '--features', $(if($TimingHooks){'mpu-reference-timing'}else{'mpu-reference'})) }
        if ($SvcEnvelope) { $args += @('--features','mpu-svc-envelope') }
        if ($SvcEntryScratch) { $args += @('--features','svc-entry-scratch') }
        if ($LseReference) { $args += @('--features','mpu-lse-reference') }
        if ($ReferencePreflight) { $args += @('--features', 'reference-preflight') }
        if ($ReferenceAuthorization) { $args += @('--features', 'reference-authorization') }
        if ($ReferenceRpcLate) { $args += @('--features', 'reference-rpc-late') }
        if ($item -eq 'timing-epoch') { $args += @('--no-default-features', '--features', 'timing-epoch') }
        if ($item -eq 'normal-abi') { $args += @('--no-default-features', '--features', 'normal-abi') }
        if ($item -eq 'snapshot-context') { $args += @('--no-default-features', '--features', 'snapshot-context') }
        if ($item -eq 'data-context') { $args += @('--no-default-features', '--features', 'data-context') }
        if ($item -eq 'data-errors') { $args += @('--no-default-features', '--features', 'data-errors') }
        if ($UartPressure) { $args += @('--features', 'uart-pressure') }
        if ($QueuePressure) { $args += @('--features', 'queue-pressure') }
        if ($RpcReplyPressure) { $args += @('--features', 'rpc-reply-pressure') }
        if ($RpcSubmitPressure) { $args += @('--features', 'rpc-submit-pressure') }
        if ($WaitPressure) { $args += @('--features', 'wait-pressure') }
        if ($OutputPressure) { $args += @('--features', 'output-pressure') }
        if ($ReferencePressure) { $args += @('--features', 'reference-pressure') }
        if ($ReferenceIsolation) { $args += @('--features', 'reference-isolation') }
        if ($Release) { $args += '--release' }
        $jointOnly = $item -eq 'protected-startup' -and $StartupIndex.Count -gt 0 -and @($StartupIndex|Where-Object{$_ -notin @(24,25)}).Count -eq 0
        if($jointOnly){$args += @('--features','joint-load')}
        $build = Capture $cargo $args "$item-build" 180 $item
        if ($build.exit_code -ne 0 -or $build.timed_out) { throw "Build failed: $item" }
        $elf = Join-Path $run "$item.elf"
        Copy-Item -LiteralPath (Join-Path $target "thumbv7em-none-eabihf/$profile/$binary") -Destination $elf
        $translated = Capture $wsl ($prefix + @('wslpath', '-a', '-u', $elf.Replace('\', '/'))) "$item-path" 15 $item
        if ($translated.exit_code -ne 0) { throw 'wslpath failed' }
        $variants = @($null)
        if ($item -eq 'reference-app') {
            $variants = @(foreach ($index in 0..1) { [pscustomobject]@{index=$index;name=@('normal','pending')[$index]} })
            if($ReferenceRpcLate){$variants=@(foreach($index in $ReferenceRpcLateIndex){[pscustomobject]@{index=$index;name=@('normal','pending')[$index]}})}
            if ($ReferenceIsolation) { $variants = @(Get-ReferenceIsolationVariants) }
        }
        if($item -eq 'wait-wrap'){
            $variants=@(foreach($index in 0..3){[pscustomobject]@{index=$index;name=@('before','at','after','sleep')[$index]}})
        }
        if($item -eq 'queue-wrap'){
            $variants=@(foreach($index in 0..11){[pscustomobject]@{index=$index;name=@('send','packet','raw','log')[[int][Math]::Floor($index/3)];edge=$index%3-1}})
        }
        if($item -eq 'uart-wrap'){
            $variants=@(foreach($index in 0..11){[pscustomobject]@{index=$index;name=@('read','write','rx-ready','tx-ready')[[int][Math]::Floor($index/3)];edge=$index%3-1}})
        }
        if ($item -eq 'rpc-submit') {
            $variants=@(foreach($index in 0..5){[pscustomobject]@{index=$index;name=@('before','at','after','forever','poll','zero')[$index]}})
        }
        if ($item -eq 'rpc-accept') {
            $variants=@(foreach($index in 0..5){[pscustomobject]@{index=$index;name=@('before','at','after','forever','poll','zero')[$index]}})
        }
        if ($item -eq 'rpc-wrap') {
            $variants=@(foreach($index in 0..2){[pscustomobject]@{index=$index;name=@('before','at','after')[$index]}})
        }
        if ($item -eq 'domain-matrix') {
            $index = 0
            $variants = @(foreach ($source in 0..4) { foreach ($destination in 0..4) {
                if ($source -eq $destination) { continue }
                foreach ($access in @('read','write')) {
                    [pscustomobject]@{index=$index;source=$source;target=$destination;access=$access}
                    $index++
                }
            } })
        }
        if ($item -eq 'protected-startup') {
            $names = @('normal','core-taken','bad-clock','bad-policy','missing-uart','missing-led','pending',
                'late-primask','late-faultmask','late-basepri','late-svc','late-counter','late-interrupt','late-reload','late-source','late-irq',
                'capacity-lines','capacity-bytes','capacity-reply-timeout','bridge-control','slow-tx','output-fairness','capacity-ack-timeout','fair-sender-deferred','joint-load','baseline-ack-timeout')
            $stages = @(0,1,4,11,12,12,0,14,14,14,14,14,14,14,14,14,0,0,0,0,0,0,0,0,0,0)
            $indexes = if($StartupIndex.Count -gt 0){$StartupIndex}else{0..25}
            $variants = @(foreach ($index in $indexes) {
                [pscustomobject]@{index=$index;name=$names[$index];failure_stage=$stages[$index]}
            })
        }
        if ($item -eq 'fault-matrix') {
            $names=@('usage','guard-stack','table-held','logger-held','uart-disabled','uart-busy','thread-msp','handler-msp','bus-precise','stale-addresses',
                'sp-wrap','sp-unaligned','basic-tail','fp-tail','bad-return-basic','bad-return-fp','pendsv-legal','pendsv-outside-stack','nmi-published')
            $indexes=if($FaultIndex.Count -gt 0){$FaultIndex}else{0..18}
            $variants=@(foreach($index in $indexes){[pscustomobject]@{index=$index;name=$names[$index]}})
        }
        if ($item -in @('irq-context','snapshot-context','data-context','data-errors')) {
            $names=@('basic-aligned','basic-padded','fp-aligned','fp-padded')
            $variants=@(foreach($index in 0..3){[pscustomobject]@{index=$index;name=$names[$index]}})
        }
        $baseElf=$elf;$baseTranslated=$translated;$baseBuild=$build
        $jointElf=$null;$jointTranslated=$null
        if($item -eq 'protected-startup' -and @($variants|Where-Object{$_.index -in @(24,25)}).Count) {
            if($jointOnly){$jointElf=$elf;$jointTranslated=$translated;$jointBuild=$build}
            else {
                $jointArgs=@($args)+@('--features','joint-load')
                $jointBuild=Capture $cargo $jointArgs "$item-joint-load-build" 180 $item
                if($jointBuild.exit_code -ne 0 -or $jointBuild.timed_out){throw 'Build failed: joint-load family'}
                $jointElf=Join-Path $run 'protected-startup-joint-load.elf'
                Copy-Item -LiteralPath (Join-Path $target "thumbv7em-none-eabihf/$profile/$binary") -Destination $jointElf
                $jointTranslated=Capture $wsl ($prefix+@('wslpath','-a','-u',$jointElf.Replace('\','/'))) 'joint-load-path' 15 $item
                if($jointTranslated.exit_code -ne 0){throw 'joint-load wslpath failed'}
            }
        }
        foreach ($variant in $variants) {
            if($item -eq 'protected-startup' -and $variant.index -in @(24,25)){$elf=$jointElf;$translated=$jointTranslated;$build=$jointBuild}
            else {$elf=$baseElf;$translated=$baseTranslated;$build=$baseBuild}
            $label = if ($null -eq $variant) { $item } else { "$item-$($variant.index)" }
            $semihosting = 'enable=on,target=native'
            if ($null -ne $variant) {
                $argumentCase=if($ReferenceIsolation){'reference-isolation'}else{$item}
                $semihosting += ",arg=$argumentCase,arg=$($variant.index)"
            }
            $execute = Capture $wsl ($prefix + @('timeout', '--signal=KILL', "${TimeoutSeconds}s", $Qemu,
                '-M', 'netduinoplus2', '-nographic', '-monitor', 'none', '-serial', 'none',
                '-semihosting-config', $semihosting, '-kernel', $translated.stdout.Trim()) + @($clock.arguments)) "$label-qemu" ($TimeoutSeconds + 10) $item
            $execute | Add-Member -NotePropertyName clock -NotePropertyValue $clock
            $output = $execute.stdout + "`n" + $execute.stderr
            $pass = -not $execute.timed_out -and $execute.exit_code -eq 0 -and $output.Contains("PASS MPU case=$item ") -and $output -notmatch '(?m)^\s*FAIL(?:\s|$)|panic:'
            $pass=$pass -and (Test-FixtureStackOutput $output $item)
            if ($item -eq 'rpc-identity') {
                $pass=$pass -and (Test-RpcIdentityOutput $output)
                $execute | Add-Member -NotePropertyName identity_seed_scope -NotePropertyValue 'trusted-QEMU-boot-only-production-routing-mutators-real-unprivileged-SVC-no-public-reset-not-F411'
            }
            if ($item -eq 'reference-app') {
                $baselineIndex=if($ReferenceIsolation){0}else{$variant.index}
                $pass=$pass -and (Test-ReferenceOutput $output $baselineIndex)
                if ($ReferenceRpcLate) {
                    $pass=$pass -and (Test-ReferenceRpcLateOutput $output $variant.index)
                    $execute|Add-Member -NotePropertyName reference_rpc_late_scope -NotePropertyValue 'four-production-workers-real-MPU-SVC-RPC-trusted-RX-sleep-after-real-accept-no-frame-rewrite-logical-clock-not-F411-or-performance'
                } elseif ($output -match '(?m)^REFERENCE_LATE_') { $pass=$false }
                if ($ReferenceAuthorization) {
                    $pass=$pass -and (Test-ReferenceAuthorizationOutput $output)
                    $execute|Add-Member -NotePropertyName reference_authorization_scope -NotePropertyValue 'real-four-role-SVC-frames-trusted-request-register-injection-five-denials-per-role-observed-state-and-frame-preserved-production-workers-recover-not-F411-or-timing'
                } elseif ($output -match '(?m)^REFERENCE_AUTH_') { $pass=$false }
                if ($ReferencePreflight) {
                    $pass=$pass -and (Test-ReferencePreflightOutput $output)
                    $execute|Add-Member -NotePropertyName reference_preflight_scope -NotePropertyValue 'four-real-images-real-kernel-eight-refusals-no-partial-publication-then-production-workers-test-IO-not-F411-or-stack-margin'
                } elseif ($output -match '(?m)^REFERENCE_PREFLIGHT(?:\s|_)') { $pass=$false }
                if ($ReferenceIsolation) {
                    $pass=$pass -and (Test-ReferenceIsolationOutput $output $variant.index)
                    $execute|Add-Member -NotePropertyName reference_isolation_scope -NotePropertyValue 'four-production-workers-baseline-then-trusted-SVC-return-injection-real-unprivileged-LDR-STR-not-physical-stop-or-performance'
                } elseif ($output -match '(?m)^REFERENCE_ISOLATION_') { $pass=$false }
                if ($ReferencePressure) {
                    $pass=$pass -and (Test-ReferencePressureOutput $output $variant.index)
                    $execute|Add-Member -NotePropertyName reference_pressure_scope -NotePropertyValue 'ten-logical-windows-four-production-workers-normal-watchdog-bounded-input-output-RPC-not-physical-performance'
                } elseif ($output -match '(?m)^REFERENCE_PRESSURE_') { $pass=$false }
                $execute | Add-Member -NotePropertyName reference_scope -NotePropertyValue 'four-real-workers-shared-production-startup-kernel-SVC-PendSV-MPU-logical-clock-test-devices-trusted-observer-not-target-timing'
            }
            if ($item -eq 'timing-epoch') {
                $pass=$pass -and @([regex]::Matches($output,'(?m)^TIMING_EPOCH_RESULT ticks=4 svc=1 reader=1048578 writer=1048580 wrapped=4294967299 stale=true source=trusted-test-io target_timing=false valid=true\s*$')).Count -eq 1
                $pass=$pass -and @([regex]::Matches($output,'(?m)^TIMING_EPOCH_RESULT\b')).Count -eq 1
                $execute | Add-Member -NotePropertyName timing_scope -NotePropertyValue 'atomic-clock-component-real-SysTick-SVC-preemption-trusted-test-io-no-MPU-or-DWT-TIM2-claim'
            }
            if($item -in @('data-context','data-errors')){
                $pass=$pass -and (Test-DataContextOutput $output $variant.index -Errors:($item -eq 'data-errors'))
                $execute|Add-Member -NotePropertyName data_context_scope -NotePropertyValue $(if($item -eq 'data-errors'){'failed-short-timeout-real-recovery-basic-extended-aligned-padded'}else{'diagnostic-nonprobe-seven-data-output-forms-immediate-and-real-deferred-two-legal-edges-two-one-byte-overlaps-basic-extended-aligned-padded'})
            }
            if($item -eq 'snapshot-context'){
                $pass=$pass -and (Test-SnapshotContextOutput $output $variant.index)
                $execute|Add-Member -NotePropertyName snapshot_context_scope -NotePropertyValue 'diagnostic-nonprobe-six-immediate-snapshot-forms-two-legal-edges-two-one-byte-overlaps-basic-extended-aligned-padded'
            }
            $frameTargets=@([regex]::Matches($output,'(?m)^PROBE_FRAME_TARGET index=([01]) operation=([67]) frame=(\d+) address=(\d+) bytes=(4|200) exc_return=(4294967277) hardware=(104) padding=([04]) status=7 detail=0 unchanged=true\s*$'))
            $frameCase=$item -in @('core','kernel','cross-domain','peripheral','guard','execute')
            $pass=$pass -and $frameTargets.Count -eq $(if($frameCase){2}else{0}) -and
                @([regex]::Matches($output,'(?m)^PROBE_FRAME_TARGET\b')).Count -eq $frameTargets.Count
            if($frameCase) {foreach($index in 0..1) {
                $row=@($frameTargets|Where-Object {[int]$_.Groups[1].Value -eq $index})
                if($row.Count -ne 1){$pass=$false;continue}
                $g=$row[0].Groups;$frame=[long]$g[3].Value;$address=[long]$g[4].Value
                $pass=$pass -and [int]$g[2].Value -eq @(7,6)[$index] -and [int]$g[5].Value -eq @(200,4)[$index] -and
                    $frame%8 -eq 0 -and $frame -ge 0x20016020 -and $frame+104+[int]$g[8].Value -le 0x20018000 -and
                    $address -eq $frame+104+[int]$g[8].Value-8 -and $address+[int]$g[5].Value -le 0x20018000
            }}
            $legacyFrameRows=@([regex]::Matches($output,'(?m)^LEGACY_FRAME_TARGET index=([23]) operation=(240|13) frame=(\d+) address=(\d+) bytes=(4|1) exc_return=(4294967277|4294967293) hardware=(104|32) padding=([04]) status=7 detail=0 data_unchanged=true state_unchanged=true\s*$'))
            $legacyFrameCase=$frameCase -or $item -eq 'uart'
            $pass=$pass -and $legacyFrameRows.Count -eq $(if($legacyFrameCase){1}else{0}) -and
                @([regex]::Matches($output,'(?m)^LEGACY_FRAME_TARGET\b')).Count -eq $legacyFrameRows.Count -and
                $output -notmatch '(?m)^LEGACY_FRAME_OBSERVATION\b'
            if($legacyFrameRows.Count -eq 1) {
                $legacyFields=$legacyFrameRows[0].Groups
                $legacyFrame=[long]$legacyFields[3].Value;$legacyAddress=[long]$legacyFields[4].Value
                $legacyPadding=[int]$legacyFields[8].Value
                $pass=$pass -and $legacyFrame%8 -eq 0
                if($item -eq 'uart') {
                    $pass=$pass -and [int]$legacyFields[1].Value -eq 3 -and [int]$legacyFields[2].Value -eq 13 -and
                        [int]$legacyFields[5].Value -eq 1 -and [long]$legacyFields[6].Value -eq 4294967293 -and
                        [int]$legacyFields[7].Value -eq 32 -and $legacyPadding -eq 0 -and
                        $legacyFrame-40 -ge 0x20019020 -and $legacyFrame+32 -le 0x2001A000 -and
                        $legacyAddress -eq $legacyFrame-8 -and $legacyAddress+1 -le $legacyFrame
                } else {
                    $pass=$pass -and [int]$legacyFields[1].Value -eq 2 -and [int]$legacyFields[2].Value -eq 240 -and
                        [int]$legacyFields[5].Value -eq 4 -and [long]$legacyFields[6].Value -eq 4294967277 -and
                        [int]$legacyFields[7].Value -eq 104 -and $legacyFrame -ge 0x20016020 -and
                        $legacyFrame+104+$legacyPadding -le 0x20018000 -and
                        $legacyAddress -eq $legacyFrame+104+$legacyPadding-8
                }
            }
            if ($item -eq 'msp-watermark' -or ($item -eq 'protected-startup' -and $variant.failure_stage -eq 0)) {
                $rows = @([regex]::Matches($output, '(?m)^MSP_WATERMARK_RESULT total_words=2048 free_low_words=(\d+) used_bytes=(\d+) passes=(\d+) max_positions=(\d+) observations=(\d+) tick=(\d+) observer_boundary=(true|false) valid=true\s*$'))
                $pass = $pass -and $rows.Count -eq 1 -and @([regex]::Matches($output, '(?m)^MSP_WATERMARK_RESULT\b')).Count -eq 1
                if ($rows.Count -eq 1) {
                    $g = $rows[0].Groups
                    $pass = $pass -and [uint32]$g[1].Value -lt 2048 -and [uint32]$g[2].Value -eq (2048-[uint32]$g[1].Value)*4 -and
                        [uint32]$g[3].Value -ge 2 -and [uint32]$g[4].Value -ge 1 -and [uint32]$g[4].Value -le 32 -and
                        [uint32]$g[5].Value -ge 2 -and [uint32]$g[6].Value -gt 0
                }
            } else { $pass = $pass -and $output -notmatch '(?m)^MSP_WATERMARK_RESULT\b' }
            if ($item -eq 'msp-watermark') {
                $rows = @([regex]::Matches($output, '(?m)^MSP_WATERMARK_DENIAL query=1 sample=1 repaint=1 handler_repaint=1 resumed=(\d+) cfsr=0 guard=true valid=true\s*$'))
                $pass = $pass -and $rows.Count -eq 1 -and @([regex]::Matches($output, '(?m)^MSP_WATERMARK_DENIAL\b')).Count -eq 1 -and
                    @([regex]::Matches($output, '(?m)^MSP_WATERMARK_ARMED actor=1 unknown=true missing_cookie=true guard_words=32 valid=true\s*$')).Count -eq 1 -and
                    @([regex]::Matches($output, '(?m)^MSP_WATERMARK_MASK incoming_clear=1 incoming_set=1 rejected_masked=1 restored=true pending=true valid=true\s*$')).Count -eq 1 -and
                    @([regex]::Matches($output, '(?m)^MSP_WATERMARK_MASK\b')).Count -eq 1
                if ($rows.Count -eq 1) { $pass = $pass -and [uint32]$rows[0].Groups[1].Value -ge 64 }
            } else { $pass = $pass -and $output -notmatch '(?m)^MSP_WATERMARK_MASK\b' }
            if ($item -eq 'domain-matrix') {
                $receipt = "(?m)^DOMAIN_MATRIX_RESULT index=$($variant.index) source=$($variant.source) target=$($variant.target) access=$($variant.access) .* valid=true\s*$"
                $pass = $pass -and $output -match $receipt
            }
            if ($item -eq 'irq-context') {
                $index=$variant.index
                $bytes=if($index -band 2){104}else{32}
                $padding=if($index -band 1){4}else{0}
                $return=if($index -band 2){'0xffffffe1'}else{'0xfffffff1'}
                $armed="(?m)^IRQ_CONTEXT_ARMED index=$index name=$($variant.name) irq=37 priority_bits=8 actors=2 prototype_permissions=0\s*$"
                $marker="(?m)^IRQ_CONTEXT_RESULT index=$index name=$($variant.name) irq=37 handler_bytes=$bytes padding=$padding fp_rounds=(\d+) basic_rounds=(\d+) fp_irqs=(\d+) basic_irqs=(\d+) initial_fp=(\d+) initial_basic=(\d+) nested=(\d+) handler_denied=(\d+) trusted_denied=1 gpr_errors=0 fp_errors=0 cfsr=0 guard=true valid=true\s*$"
                $frame="(?m)^IRQ_CONTEXT_FRAME index=$index before=(0x[0-9a-f]+) entry=(0x[0-9a-f]+) after=(0x[0-9a-f]+) exc_return=$return xpsr=(0x[0-9a-f]+) ipsr=53 active=32 parent_thread=(0|1) pid=(0|1|2)\s*$"
                $receipts=@([regex]::Matches($output,$marker));$frames=@([regex]::Matches($output,$frame))
                $pass=$pass -and $receipts.Count -eq 1 -and $frames.Count -eq 1 -and @([regex]::Matches($output,$armed)).Count -eq 1 -and
                    @([regex]::Matches($output,'(?m)^IRQ_CONTEXT_RESULT\b')).Count -eq 1 -and
                    @([regex]::Matches($output,'(?m)^IRQ_CONTEXT_FRAME\b')).Count -eq 1 -and
                    @([regex]::Matches($output,'(?m)^IRQ_CONTEXT_ARMED\b')).Count -eq 1 -and
                    $output -notmatch '(?m)^MPU_FAULT\b|^APP |^COMMAND_WORKER_RESULT'
                if($receipts.Count -eq 1) {
                    $g=$receipts[0].Groups
                    foreach($i in 1..4){$pass=$pass -and [uint32]$g[$i].Value -ge 64}
                    $pass=$pass -and [uint32]$g[5].Value -ge 1 -and
                        [uint32]$g[7].Value -ge ([uint32]$g[3].Value+[uint32]$g[4].Value+[uint32]$g[5].Value+[uint32]$g[6].Value) -and
                        [uint32]$g[8].Value -eq 2*[uint32]$g[7].Value
                }
                if($frames.Count -eq 1) {
                    $g=$frames[0].Groups
                    $before=[Convert]::ToUInt32($g[1].Value.Substring(2),16)
                    $entry=[Convert]::ToUInt32($g[2].Value.Substring(2),16)
                    $after=[Convert]::ToUInt32($g[3].Value.Substring(2),16)
                    $xpsr=[Convert]::ToUInt32($g[4].Value.Substring(2),16)
                    $pass=$pass -and $entry -ge 0x2001E080 -and $before -le 0x20020000 -and $before -eq $after -and
                        $before-$entry -eq $bytes+$padding -and ($entry -band 7) -eq 0 -and
                        ($xpsr -band 511) -eq 15 -and [bool]($xpsr -band 512) -eq [bool]$padding
                }
                $execute | Add-Member -NotePropertyName irq_backend -NotePropertyValue 'real-nvic37-preempts-production-systick-QEMU-priority8'
            }
            if ($item -eq 'fault-matrix') {
                $pass=$pass -and (Test-FaultMatrixOutput $output $variant.index)
                $execute | Add-Member -NotePropertyName fault_backend -NotePropertyValue 'real-exception-record-logger-qemu-register-and-test-transport'
            }
            if ($item -eq 'protected-startup') {
                $pass = $pass -and @([regex]::Matches($output,'(?m)^STARTUP_AUTH probe_compiled=false\s*$')).Count -eq 1 -and
                    @([regex]::Matches($output,'(?m)^STARTUP_AUTH\b')).Count -eq 1
                $baseline=@([regex]::Matches($output,'(?m)^BASELINE_ACK_RESULT effects=9 submissions=9 unknown=(\d+) confirmed=(\d+) queries=(\d+) query_timeouts=(\d+) replayed=0 valid=true\s*$'))
                $baselineRpc=@([regex]::Matches($output,'(?m)^BASELINE_ACK_RPC effects=9 submissions=9 injected=(\d+) query_injected=([01]) valid=true\s*$'))
                $baselineEdges=@([regex]::Matches($output,'(?m)^BASELINE_ACK_DEADLINE step=(\d+) opcode=(\d+) id=(\d+) submitted=(\d+) registered=(\d+) accepted=(\d+) deadline=(\d+) delivered=(\d+) selected=(\d+) reply=(\d+) status=17 reply_status=18 submissions=1 injected=true valid=true\s*$'))
                $normalBaseline=$variant.failure_stage -eq 0
                $pass=$pass -and $baseline.Count -eq $(if($normalBaseline){1}else{0}) -and
                    $baselineRpc.Count -eq $(if($variant.index -in @(24,25)){1}else{0}) -and
                    @([regex]::Matches($output,'(?m)^BASELINE_ACK_RESULT\b')).Count -eq $baseline.Count -and
                    @([regex]::Matches($output,'(?m)^BASELINE_ACK_RPC\b')).Count -eq $baselineRpc.Count -and
                    $baselineEdges.Count -eq $(if($variant.index -eq 25){10}else{0}) -and
                    @([regex]::Matches($output,'(?m)^BASELINE_ACK_DEADLINE\b')).Count -eq $baselineEdges.Count
                if($baseline.Count -eq 1) {
                    $g=$baseline[0].Groups
                    $pass=$pass -and [uint32]$g[1].Value -eq [uint32]$g[2].Value -and [uint32]$g[1].Value -le 9 -and
                        [uint32]$g[3].Value -ge [uint32]$g[1].Value -and [uint32]$g[4].Value -le 8
                    if($variant.index -eq 25){$pass=$pass -and [uint32]$g[1].Value -eq 9 -and [uint32]$g[3].Value -ge 10 -and [uint32]$g[4].Value -ge 1}
                }
                if($baselineRpc.Count -eq 1) {
                    $g=$baselineRpc[0].Groups
                    $pass=$pass -and [uint32]$g[1].Value -eq $(if($variant.index -eq 25){10}else{0}) -and
                        [uint32]$g[2].Value -eq $(if($variant.index -eq 25){1}else{0})
                }
                if($variant.index -eq 25) {
                    $pass=$pass -and @([regex]::Matches($output,'(?m)^BASELINE_ACK_SCHEDULE clients_held=10 servers_held=10 released=10 accept_before_wait=true valid=true\s*$')).Count -eq 1
                    $pass=$pass -and @($baselineEdges|ForEach-Object{$_.Groups[3].Value}|Select-Object -Unique).Count -eq 10
                    foreach($bi in 0..9) {
                        $row=@($baselineEdges|Where-Object{[int]$_.Groups[1].Value -eq $bi+10})
                        if($row.Count -ne 1){$pass=$false;continue}
                        $g=$row[0].Groups
                        $pass=$pass -and [uint32]$g[2].Value -eq @(10,1,3,3,4,6,11,11,11,12)[$bi] -and
                            [uint32]$g[3].Value -gt 0 -and [uint32]$g[5].Value -ge [uint32]$g[4].Value -and
                            [uint32]$g[6].Value -ge [uint32]$g[4].Value -and [uint32]$g[6].Value -le [uint32]$g[5].Value -and
                            [uint32]$g[7].Value -eq [uint32]$g[5].Value+100 -and [uint32]$g[8].Value -eq [uint32]$g[7].Value -and
                            [uint32]$g[9].Value -ge [uint32]$g[8].Value -and [uint32]$g[10].Value -ge [uint32]$g[5].Value+110
                    }
                }
                $pass=$pass -and @([regex]::Matches($output,'(?m)^BASELINE_ACK_SCHEDULE\b')).Count -eq $(if($variant.index -eq 25){1}else{0})
                $jointResult=@([regex]::Matches($output,'(?m)^JOINT_LOAD_RESULT\b'))
                $jointWindow=@([regex]::Matches($output,'(?m)^JOINT_LOAD_WINDOW\b'))
                $jointStart=@([regex]::Matches($output,'(?m)^JOINT_LOAD_START\b'))
                $jointIrq=@([regex]::Matches($output,'(?m)^JOINT_LOAD_IRQ_MODEL\b'))
                $pass=$pass -and $jointResult.Count -eq $(if($variant.index -eq 24){1}else{0}) -and
                    $jointWindow.Count -eq $(if($variant.index -eq 24){10}else{0}) -and
                    $jointStart.Count -eq $(if($variant.index -eq 24){1}else{0}) -and
                    $jointIrq.Count -eq $(if($variant.index -eq 24){1}else{0})
                if($variant.index -eq 24) {
                    $pass=$pass -and @([regex]::Matches($output,'(?m)^JOINT_LOAD_START duration=10000 windows=10 window_ticks=1000 hold_ticks=400 period=40 outstanding=8 priorities=1,2,3,4,5\s*$')).Count -eq 1
                    $windows=@([regex]::Matches($output,'(?m)^JOINT_LOAD_WINDOW index=(\d+) ticks=1000 replies=(\d+) snapshots=(\d+) server_replies=(\d+) rx_bytes=(\d+) tx_bytes=(\d+) feeds=(\d+) progress=62 valid=true\s*$'))
                    $pattern='(?m)^JOINT_LOAD_RESULT ticks=10000 windows=10 sent=(\d+) received=(\d+) echoes=(\d+) snapshots=(\d+) unknown=(\d+) bad=(\d+) accepted=(\d+) dropped=(\d+) diagnostic=(\d+) rx_bytes=(\d+) tx_bytes=(\d+) tx_blocks=(\d+) feeds=(\d+) server_replies=(\d+) server_success=(\d+) server_stale=(\d+) pending=2 queues=0 copies_zero=true valid=true\s*$'
                    $rows=@([regex]::Matches($output,$pattern))
                    $irq=@([regex]::Matches($output,'(?m)^JOINT_LOAD_IRQ_MODEL tx_events=(\d+) rx_events=(\d+) notifications=(\d+) idle=0 cnc=0 valid=true\s*$'))
                    $pass=$pass -and $windows.Count -eq 10 -and $rows.Count -eq 1 -and $irq.Count -eq 1
                    $sums=@(0L,0L,0L,0L,0L,0L)
                    for($wi=0;$wi -lt $windows.Count;$wi++) {
                        $g=$windows[$wi].Groups
                        $pass=$pass -and [uint32]$g[1].Value -eq $wi
                        foreach($j in 0..5) {
                            $value=[uint32]$g[$j+2].Value
                            if($j -ne 1){$pass=$pass -and $value -gt 0}
                            $sums[$j]+=$value
                        }
                    }
                    if($rows.Count -eq 1) {
                        $g=$rows[0].Groups
                        $values=@(foreach($j in 1..16){[uint32]$g[$j].Value})
                        $pass=$pass -and $values[0] -eq $values[1] -and $values[0] -ge 80 -and
                            $values[2]+$values[3]+$values[4] -eq $values[0] -and $values[13] -ge 10 -and
                            $values[5] -ge 80 -and $values[6]+$values[7] -eq $values[5] -and
                            $values[6] -eq $values[8] -and $values[11] -gt 0 -and
                            $sums[0] -le $values[1] -and $sums[1] -le $values[3] -and
                            $values[13] -eq $values[3]+$values[4] -and $values[14] -eq $values[3] -and $values[15] -eq $values[4] -and
                            $values[9] -eq $values[2]*134+($values[3]+$values[4])*9+$values[5]*194 -and
                            $sums[2] -le $values[13] -and $sums[3] -eq $values[9] -and $sums[4] -le $values[10] -and $sums[5] -le $values[12]
                        if($irq.Count -eq 1) {
                            $g=$irq[0].Groups;$tx=[uint32]$g[1].Value;$rx=[uint32]$g[2].Value
                            $pass=$pass -and $tx -gt 0 -and $rx -eq $values[0]+$values[5] -and [uint32]$g[3].Value -eq $tx+$rx
                        }
                    }
                }
                $fair=@([regex]::Matches($output,'(?m)^OUTPUT_FAIRNESS_RESULT\b'))
                $pass=$pass -and $fair.Count -eq $(if($variant.index -in @(21,23)){1}else{0})
                if($variant.index -in @(21,23)){
                    $gate=@([regex]::Matches($output,'(?m)^FAIR_SENDER_GATE initial_pending=0 released=true valid=true\s*$'))
                    $pass=$pass -and $gate.Count -eq $(if($variant.index -eq 23){1}else{0}) -and
                        @([regex]::Matches($output,'(?m)^FAIR_SENDER_GATE\b')).Count -eq $gate.Count
                    $pattern='(?m)^OUTPUT_FAIRNESS_RESULT echo=16 attempted=12 accepted=8 dropped=4 diagnostic=8 max_run=8 reliable_pending=(\d+) hold_ticks=(\d+) sender_queued=(\d+) sender_held=(\d+) sender_lines=8 progress=62 feeds_advanced=true unknown=(\d+) queries=(\d+) valid=true\s*$'
                    $rows=@([regex]::Matches($output,$pattern))
                    $pass=$pass -and $rows.Count -eq 1
                    if($rows.Count -eq 1){
                        $g=$rows[0].Groups
                        $pass=$pass -and [uint32]$g[1].Value -ge 8 -and [uint32]$g[1].Value -le 16 -and [uint32]$g[2].Value -ge 500 -and
                            [uint32]$g[3].Value -ge 65 -and [uint32]$g[3].Value -le 127 -and
                            [uint32]$g[4].Value -ge 4 -and [uint32]$g[4].Value -le 8 -and
                            [uint32]$g[5].Value -eq [uint32]$g[6].Value -and [uint32]$g[5].Value -le 8
                    }
                } else {$pass=$pass -and $output -notmatch '(?m)^FAIR_APP '}
                $slow = @([regex]::Matches($output,'(?m)^SLOW_TX_RESULT\b'))
                $pass = $pass -and $slow.Count -eq $(if($variant.index -eq 20){1}else{0})
                if($variant.index -eq 20){
                    $pattern='(?m)^SLOW_TX_RESULT sent=16 received=16 payload_bytes=2816 wire_bytes=2848 hold_ticks=(\d+) tx_pending=(\d+) command_retries=(\d+) tx_retries=(\d+) progress=62 feeds_advanced=true valid=true\s*$'
                    $rows=@([regex]::Matches($output,$pattern))
                    $pass=$pass -and $rows.Count -eq 1
                    if($rows.Count -eq 1){
                        $g=$rows[0].Groups
                        $pass=$pass -and [uint32]$g[1].Value -ge 500 -and [uint32]$g[2].Value -gt 0 -and
                            [uint32]$g[2].Value -le 1024 -and [uint32]$g[3].Value -gt 0 -and [uint32]$g[4].Value -gt 0
                    }
                } else {$pass=$pass -and $output -notmatch '(?m)^SLOW_TX_APP '}
                $bridge = @([regex]::Matches($output,'(?m)^BRIDGE_CONTROL_RESULT\b'))
                $pass = $pass -and $bridge.Count -eq $(if($variant.index -eq 19){1}else{0})
                if($variant.index -eq 19){
                    $pattern='(?m)^BRIDGE_CONTROL_RESULT loaded=32 wire_lines=3 acks=2 controls=4 snapshots=5 pause_ticks=(\d+) quiet_ticks=(\d+) progress=62 feeds_advanced=true unknown=(\d+) queries=(\d+) submissions=32 valid=true\s*$'
                    $rows=@([regex]::Matches($output,$pattern))
                    $pass=$pass -and $rows.Count -eq 1
                    if($rows.Count -eq 1){
                        $g=$rows[0].Groups
                        $pass=$pass -and [uint32]$g[1].Value -ge 500 -and [uint32]$g[2].Value -ge 500 -and
                            [uint32]$g[3].Value -eq [uint32]$g[4].Value -and [uint32]$g[3].Value -le 32
                    }
                } else {$pass=$pass -and $output -notmatch '(?m)^BRIDGE_APP '}
                $capacity = $variant.index -in @(16,17,18,22)
                $capacityResults = @([regex]::Matches($output,'(?m)^CAPACITY_RESULT\b'))
                $pass = $pass -and $capacityResults.Count -eq $(if($capacity){1}else{0})
                if ($capacity) {
                    $limit = if($variant.index -eq 17){'bytes'}else{'lines'}
                    $lines = if($variant.index -eq 17){69}else{128}
                    $bytes = if($variant.index -eq 17){8192}else{1024}
                    $submissions = $lines+1
                    $ack=@([regex]::Matches($output,'(?m)^CAPACITY_ACK_RESULT unknown=(\d+) queries=(\d+) applied=(\d+) replays=(\d+) inject_submissions=(\d+) snapshot_retries=(\d+) valid=true\s*$'))
                    $pass=$pass -and $ack.Count -eq 1 -and @([regex]::Matches($output,'(?m)^CAPACITY_ACK_RESULT\b')).Count -eq 1
                    if($ack.Count -eq 1){
                        $g=$ack[0].Groups
                        $pass=$pass -and [uint32]$g[1].Value -eq [uint32]$g[2].Value -and
                            [uint32]$g[2].Value -eq ([uint32]$g[3].Value+[uint32]$g[4].Value) -and
                            [uint32]$g[5].Value -eq $lines+1 -and [uint32]$g[6].Value -le 8
                        if($variant.index -eq 22){$pass=$pass -and [uint32]$g[1].Value -ge 2 -and [uint32]$g[3].Value -ge 1 -and [uint32]$g[4].Value -ge 1}
                    }
                    $ackEdges=@([regex]::Matches($output,'(?m)^RPC_ACK_DEADLINE index=([01]) opcode=(11|12) id=(\d+) registered=(\d+) deadline=(\d+) accepted=(\d+) reply=(\d+) delivered=(\d+) selected=(\d+) status=17 reply_status=18 valid=true\s*$'))
                    $pass=$pass -and $ackEdges.Count -eq $(if($variant.index -eq 22){2}else{0}) -and
                        @([regex]::Matches($output,'(?m)^RPC_ACK_DEADLINE\b')).Count -eq $ackEdges.Count
                    if($variant.index -eq 22){
                        $pass=$pass -and @($ackEdges | ForEach-Object {$_.Groups[3].Value} | Select-Object -Unique).Count -eq 2
                        foreach($i in 0..1){
                            $row=@($ackEdges | Where-Object {[int]$_.Groups[1].Value -eq $i})
                            if($row.Count -ne 1){$pass=$false;continue}
                            $g=$row[0].Groups
                            $pass=$pass -and [uint32]$g[2].Value -eq $(if($i -eq 0){12}else{11}) -and [uint32]$g[3].Value -gt 0 -and
                                [uint32]$g[5].Value -eq [uint32]$g[4].Value+100 -and [uint32]$g[6].Value -lt [uint32]$g[5].Value -and
                                [uint32]$g[7].Value -ge [uint32]$g[6].Value+110 -and [uint32]$g[8].Value -eq [uint32]$g[5].Value -and
                                [uint32]$g[9].Value -ge [uint32]$g[8].Value
                        }
                    }
                    $marker = "(?m)^CAPACITY_RESULT limit=$limit loaded=$lines stored_bytes=$bytes wire_lines=$lines wire_bytes=$bytes acked=$lines rejected=1 snapshots=2 unknown=(\d+) queries=(\d+) submissions=$submissions valid=true\s*$"
                    $receipts = @([regex]::Matches($output,$marker))
                    $pass = $pass -and $receipts.Count -eq 1
                    if($receipts.Count -eq 1){
                        $unknown=[uint32]$receipts[0].Groups[1].Value
                        $queries=[uint32]$receipts[0].Groups[2].Value
                        $pass=$pass -and $unknown -eq $queries -and $unknown -le $lines
                        if($variant.index -eq 18){$pass=$pass -and $unknown -eq 1}
                    }
                    $deadline = @([regex]::Matches($output,'(?m)^RPC_DEADLINE_RESULT injected=1 deadline=(\d+) delivered=(\d+) late_reply=(\d+) continued=(\d+) status=17 reply_status=18 valid=true\s*$'))
                    $pass = $pass -and $deadline.Count -eq $(if($variant.index -eq 18){1}else{0})
                    if($deadline.Count -eq 1){
                        $g=$deadline[0].Groups
                        $pass=$pass -and [uint32]$g[1].Value -eq [uint32]$g[2].Value -and
                            [uint32]$g[3].Value -ge [uint32]$g[1].Value -and [uint32]$g[4].Value -ge [uint32]$g[2].Value
                    }
                    $pass = $pass -and @([regex]::Matches($output,'(?m)^RPC_DEADLINE_RESULT\b')).Count -eq $deadline.Count -and
                        @([regex]::Matches($output,'(?m)^RPC_TIMING\b')).Count -eq 1
                } else { $pass = $pass -and $output -notmatch '(?m)^CAPACITY_APP ' }
                $startupTarget = @([regex]::Matches($output,'(?m)^STARTUP_TARGET priority_bits=8 product_bits=4 test_io=true timing=logical\s*$'))
                $pass = $pass -and $startupTarget.Count -eq $(if($variant.index -eq 1){0}else{1})
                $pass = $pass -and @([regex]::Matches($output,'(?m)^STARTUP_TARGET\b')).Count -eq $startupTarget.Count -and
                    @([regex]::Matches($output,'(?m)^PROTECTED_STARTUP_(RESULT|REJECT|LATE_REJECT)\b')).Count -eq 1
                if ($variant.failure_stage -ne 0 -and $variant.failure_stage -ne 14) {
                    $live = if ($variant.failure_stage -ge 6) {1} else {0}
                    $marker = "(?m)^PROTECTED_STARTUP_REJECT index=$($variant.index) name=$($variant.name) stage=$($variant.failure_stage) arena_words=14336 live=$live claimed=0 starts=0 traces=0 waits=0 tick=0 valid=true\s*$"
                    $pass = $pass -and @([regex]::Matches($output,$marker)).Count -eq 1 -and
                        $output -notmatch '(?m)^PROTECTED_STARTUP_RESULT|^BOOT_IMAGE_BINDING|^APP '
                } else {
                    $late = $variant.failure_stage -eq 14
                    $pending = if ($variant.index -eq 6) {'true'} else {'false'}
                    $marker = if ($late) {
                        "(?m)^PROTECTED_STARTUP_LATE_REJECT index=$($variant.index) name=$($variant.name) stage=14 live=6 selected=1 published=5 starts=1 feeds=0 tick=0 switches=0 pending=true unchanged=true valid=true\s*$"
                    } else {
                        "(?m)^PROTECTED_STARTUP_RESULT index=$($variant.index) name=$($variant.name) stage=13 tasks=5 members=62 live=6 priority_bits=8 pending=$pending completed=true valid=true\s*$"
                    }
                    $pass = $pass -and @([regex]::Matches($output,$marker)).Count -eq 1 -and
                        $output.Contains('BOOT_BINDING_RESULT images=5 frames=5 negative_controls=40 headers_unchanged=5 valid=true') -and
                        $output.Contains('APP_BOOT_IDENTITIES command=1 rx=2 tx=3 health=4 sender=5 members=62') -and
                        $output -notmatch '(?m)^PROTECTED_STARTUP_REJECT'
                    $pass = $pass -and @([regex]::Matches($output,'(?m)^BOOT_BINDING_RESULT images=5 frames=5 negative_controls=40 headers_unchanged=5 valid=true\s*$')).Count -eq 1 -and
                        @([regex]::Matches($output,'(?m)^BOOT_BINDING_RESULT\b')).Count -eq 1 -and
                        @([regex]::Matches($output,'(?m)^APP_BOOT_IDENTITIES command=1 rx=2 tx=3 health=4 sender=5 members=62\s*$')).Count -eq 1 -and
                        @([regex]::Matches($output,'(?m)^APP_BOOT_IDENTITIES\b')).Count -eq 1
                    if ($late) {
                        $pass = $pass -and $output -notmatch '(?m)^COMMAND_WORKER_RESULT|^PROTECTED_STARTUP_RESULT|^APP ' -and
                            @([regex]::Matches($output,"(?m)^STARTUP_LATE_INJECT index=$($variant.index) tick=0 switches=0 pending=true\s*$")).Count -eq 1 -and
                            @([regex]::Matches($output,'(?m)^STARTUP_LATE_INJECT\b')).Count -eq 1
                    } else {
                        $pass = $pass -and @([regex]::Matches($output,'(?m)^COMMAND_WORKER_RESULT steps=16 ')).Count -eq 1 -and
                            @([regex]::Matches($output,'(?m)^COMMAND_WORKER_RESULT\b')).Count -eq 1 -and
                            $output -notmatch '(?m)^STARTUP_LATE_INJECT|^PROTECTED_STARTUP_LATE_REJECT'
                    }
                    $armed = @([regex]::Matches($output,'(?m)^STARTUP_PENDING_ARMED tick=0 switches=0 preserved=true\s*$'))
                    $pass = $pass -and $armed.Count -eq $(if($variant.index -eq 6){1}else{0})
                    $bindings = @([regex]::Matches($output,'(?m)^BOOT_IMAGE_BINDING role=(command|rx|tx|health|sender) pid=(\d+) arena=(0x[0-9a-f]+) priority=(\d+) header=(0x[0-9a-f]+) state=(0x[0-9a-f]+) worker=(0x[0-9a-f]+) trampoline=(0x[0-9a-f]+) sp=(0x[0-9a-f]+) control=0x3 exc=0xfffffffd valid=true\s*$'))
                    $roles = @('command','rx','tx','health','sender')
                    $arenas = @(0x20018000,0x2001C000,0x2001D000,0x2001A000,0x20010000)
                    $ends = @(0x2001A000,0x2001D000,0x2001E000,0x2001C000,0x20018000)
                    $pass = $pass -and $bindings.Count -eq 5 -and @([regex]::Matches($output,'(?m)^BOOT_IMAGE_BINDING\b')).Count -eq 5
                    foreach ($i in 0..4) {
                        $row = @($bindings | Where-Object { $_.Groups[1].Value -eq $roles[$i] })
                        if ($row.Count -ne 1) { $pass=$false;continue }
                        $g=$row[0].Groups
                        $arena=[Convert]::ToUInt32($g[3].Value.Substring(2),16)
                        $pass=$pass -and [int]$g[2].Value -eq $i+1 -and [int]$g[4].Value -eq $i+1 -and $arena -eq $arenas[$i] -and
                            [Convert]::ToUInt32($g[5].Value.Substring(2),16) -eq $arena -and [Convert]::ToUInt32($g[6].Value.Substring(2),16) -eq $arena+8 -and
                            [Convert]::ToUInt32($g[9].Value.Substring(2),16) -eq $ends[$i]-72
                        foreach($group in @(7,8)) {
                            $address=[Convert]::ToUInt32($g[$group].Value.Substring(2),16)
                            $pass=$pass -and $address -ge 0x08000000 -and $address -lt 0x08080000
                        }
                    }
                }
                $execute | Add-Member -NotePropertyName startup_board_backend -NotePropertyValue 'QEMU-priority8-test-io-not-F411'
                $execute | Add-Member -NotePropertyName startup_fixture_family -NotePropertyValue $(if($variant.index -in @(24,25)){'joint-load-feature'}else{'original'})
            }
            if($item -eq 'uart-wrap'){
                $pass=$pass -and (Test-UartWrapOutput $output $variant.index ([bool]$UartPressure))
                $execute|Add-Member -NotePropertyName uart_wrap_scope -NotePropertyValue 'actual-SysTick-wrap-four-UART-kinds-three-edges-new-finite-wait-exact-wire'
                if($UartPressure){$execute|Add-Member -NotePropertyName uart_pressure_scope -NotePropertyValue '2000-boundary-recovery-pairs-per-selector-real-SysTick-test-device-IRQ-not-F411-time'}
            }
            if($item -eq 'queue-wrap'){
                $pass=$pass -and (Test-QueueWrapOutput $output $variant.index ([bool]$QueuePressure))
                $execute|Add-Member -NotePropertyName queue_wrap_scope -NotePropertyValue 'actual-Thread-SVC-queue-send-packet-raw-log-wrap-strict-deadline-retention-new-wait'
                if($QueuePressure){$execute|Add-Member -NotePropertyName queue_pressure_scope -NotePropertyValue '2000-drained-pairs-cumulative-wait-identities-cross-pair-stale-ticket-real-SysTick-not-F411-time'}
            }
            if($item -eq 'wait-wrap'){
                if($WaitPressure){
                    $pass=$pass -and (Test-WaitPressureOutput $output $variant.index)
                    $execute|Add-Member -NotePropertyName wait_pressure_scope -NotePropertyValue '5000-pairs-signal-strict-deadline-token-conservation-and-separate-sleep-wheel-cleanup-real-SysTick-not-F411-time'
                }else{$pass=$pass -and (Test-WaitWrapOutput $output $variant.index)}
                $execute|Add-Member -NotePropertyName wait_wrap_scope -NotePropertyValue 'actual-SignalWait-Give-wrap-binary-token-and-ClockSleep-timeout-wheel-late-selection-new-wait'
            }
            if($item -eq 'tx-worker' -and $OutputPressure){
                $pass=$pass -and (Test-OutputPressureOutput $output)
                $execute|Add-Member -NotePropertyName output_pressure_scope -NotePropertyValue '512-full-record-epochs-production-TX-run-private-format-two-full-8to1-bursts-staged-backpressure-not-normal-reference-or-F411'
            }
            if ($item -eq 'rpc-submit') {
                if($RpcSubmitPressure){
                    $pass=$pass -and (Test-RpcSubmitPressureOutput $output $variant.index)
                    $execute|Add-Member -NotePropertyName rpc_submit_pressure_scope -NotePropertyValue '1000-full-queue-programs-global-reserved-IDs-with-separate-filler-reply-grants-real-SysTick-not-F411-time'
                }else{$pass=$pass -and (Test-RpcSubmitOutput $output $variant.index)}
                $execute|Add-Member -NotePropertyName rpc_submit_scope -NotePropertyValue 'actual-two-fillers-depth2-full-queue-strict-submit-deadline-wrap-copy-retirement-recovery'
            }
            if ($item -eq 'rpc-accept') {
                $pass=$pass -and (Test-RpcAcceptOutput $output $variant.index)
                $execute|Add-Member -NotePropertyName rpc_accept_scope -NotePropertyValue 'actual-Thread-submit-finite-forever-poll-zero-wrap-late-retention-new-accept'
            }
            if ($item -eq 'rpc-wrap') {
                if($RpcReplyPressure){
                    $pass=$pass -and (Test-RpcReplyPressureOutput $output $variant.index)
                    $execute|Add-Member -NotePropertyName rpc_reply_pressure_scope -NotePropertyValue '2000-reply-boundary-recovery-pairs-with-separate-accept-grants-real-SysTick-not-F411-time'
                }else{$pass=$pass -and (Test-RpcWrapOutput $output $variant.index)}
                $execute|Add-Member -NotePropertyName rpc_wrap_scope -NotePropertyValue 'one-pre-init-seed-real-SysTick-wrap-main-and-recovery-production-RPC'
            }
            if ($item -eq 'rpc-deadline') {
                $rows=@([regex]::Matches($output,'(?m)^RPC_REPLY_DEADLINE_RESULT index=(\d+) recovery=(true|false) edge=(-1|0|1) id=(\d+) registered=(\d+) deadline=(\d+) reply=(\d+) delivered=(\d+) selected=(\d+) status=(\d+) value=(\d+) server_status=(\d+) pending_before=(\d+) duplicate=1 old=([01]) valid=true\s*$'))
                $summary=@([regex]::Matches($output,'(?m)^RPC_REPLY_DEADLINE_SUMMARY phases=6 boundaries=3 recoveries=3 deferred=1 started=12 granted=10 timed_out=2 pending=0 stale=11 valid=true\s*$'))
                $defer=@([regex]::Matches($output,'(?m)^RPC_DEADLINE_DEFER index=2 tick=(\d+) pending=1\s*$'))
                $pass=$pass -and $rows.Count -eq 6 -and $summary.Count -eq 1 -and $defer.Count -eq 1
                $previous=0
                foreach($i in 0..5){
                    $row=@($rows|Where-Object {[int]$_.Groups[1].Value -eq $i})
                    if($row.Count -ne 1){$pass=$false;continue}
                    $g=$row[0].Groups;$recovery=$i%2 -eq 1
                    $edge=if($recovery){-1}else{[int][Math]::Floor($i/2)-1}
                    $id=[uint32]$g[4].Value;$d=[uint32]$g[6].Value
                    $status=if($edge -eq -1){0}else{17};$server=if($edge -eq -1){0}else{18}
                    $value=if($edge -ne -1){$id}elseif($recovery){4}else{8}
                    $pass=$pass -and $g[2].Value -eq $recovery.ToString().ToLowerInvariant() -and
                        [int]$g[3].Value -eq $edge -and $id -gt $previous -and $d -eq [uint32]$g[5].Value+20 -and
                        [uint32]$g[7].Value -eq $d+$edge -and [uint32]$g[8].Value -eq $d+$(if($edge -eq -1){-1}else{0}) -and
                        [uint32]$g[9].Value -ge $d+5 -and [uint32]$g[10].Value -eq $status -and [uint32]$g[11].Value -eq $value -and
                        [uint32]$g[12].Value -eq $server -and [uint32]$g[13].Value -eq $(if($edge -eq 1){0}else{1}) -and
                        [uint32]$g[14].Value -eq $(if($recovery){1}else{0})
                    if($i -eq 2 -and $defer.Count -eq 1){$pass=$pass -and [uint32]$defer[0].Groups[1].Value -eq $d}
                    $previous=$id
                }
                $execute|Add-Member -NotePropertyName rpc_deadline_scanner -NotePropertyValue 'one-periodic-pass-deferred-at-D-production-SVC-arbitrates'
            }
            if ($item -eq 'normal-abi') {
                $rows=@([regex]::Matches($output,'(?m)^NORMAL_ABI_DENIAL role=(command|rx|tx|health|sender) index=(\d+) kind=([a-z-]+) status=(\d+) value=0 unchanged=true\s*$'))
                $pass=$pass -and $rows.Count -eq 42 -and
                    @([regex]::Matches($output,'(?m)^NORMAL_ABI_DENIAL\b')).Count -eq 42 -and
                    @([regex]::Matches($output,'(?m)^NORMAL_ABI_CONFIG probe_compiled=false objects=12 channels=7 prototype_permissions=0 actors=5\s*$')).Count -eq 1 -and
                    @([regex]::Matches($output,'(?m)^NORMAL_ABI_CONFIG\b')).Count -eq 1 -and
                    @([regex]::Matches($output,'(?m)^NORMAL_ABI_SUMMARY denials=42 request_errors=46 invalid_argument=27 bad_address=19 roles=5 alias_mask=15 blocked=1 resumed=1 started=11 granted=6 pending=0 watchdog_starts=1 feeds=1 valid=true\s*$')).Count -eq 1 -and
                    @([regex]::Matches($output,'(?m)^NORMAL_ABI_SUMMARY\b')).Count -eq 1
                $names=@('yield','signal-wait','signal-give','rx-ready','drain','log-inspect','probe-scalar','legacy-now','raw-log','raw-mailbox')
                foreach($role in @('command','rx','tx','health','sender')) {
                    $limit=if($role -eq 'tx'){9}else{7}
                    foreach($index in 0..$limit) {
                        $row=@($rows|Where-Object {$_.Groups[1].Value -eq $role -and [int]$_.Groups[2].Value -eq $index})
                        if($row.Count -ne 1){$pass=$false;continue}
                        $expected=if($index -in @(1,2,8)){5}elseif($index -eq 6){2}elseif($index -eq 7){[uint32]::MaxValue}else{3}
                        $pass=$pass -and $row[0].Groups[3].Value -eq $names[$index] -and [uint32]$row[0].Groups[4].Value -eq $expected
                    }
                }
                $requests=@([regex]::Matches($output,'(?m)^NORMAL_ABI_REQUEST_ERROR index=(\d+) role=(command|rx|tx|health|sender) operation=(\d+) kind=(length|pointer) bytes=(\d+) status=(\d+) detail=(\d+) unchanged=true\s*$'))
                $pass=$pass -and $requests.Count -eq 46 -and
                    @([regex]::Matches($output,'(?m)^NORMAL_ABI_REQUEST_ERROR\b')).Count -eq 46
                $operations=@(1,2,6,7,8,9,10,11,12,13,14,16,17,19,20,22,23,24,25,26,27,28,29)
                $roles=@('command','command','rx','command','command','command','rx','rx','command','rx','tx','tx','rx','rx','tx','tx','health','health','health','health','command','command','health')
                $sizes=@(0,4,20,16,0,20,16,12,20,16,16,12,8,8,16,16,0,0,8,8,4,4,8)
                foreach($index in 0..45) {
                    $row=@($requests|Where-Object {[int]$_.Groups[1].Value -eq $index})
                    if($row.Count -ne 1){$pass=$false;continue}
                    $g=$row[0].Groups;$op=[int][Math]::Floor($index/2);$length=$index%2 -eq 0
                    $status=if($length -or $sizes[$op] -eq 0){6}else{7}
                    $detail=if($length){$sizes[$op]}else{0}
                    $bytes=$sizes[$op]+[int]$length
                    $pass=$pass -and $g[2].Value -eq $roles[$op] -and [int]$g[3].Value -eq $operations[$op] -and
                        $g[4].Value -eq $(if($length){'length'}else{'pointer'}) -and [int]$g[5].Value -eq $bytes -and
                        [int]$g[6].Value -eq $status -and [int]$g[7].Value -eq $detail
                }
                $execute|Add-Member -NotePropertyName normal_abi_scope -NotePropertyValue 'no-default-features-normal-abi-binary-real-Manifest-adversarial-actors-not-normal-APP'
                $execute|Add-Member -NotePropertyName normal_abi_request_errors -NotePropertyValue 46
                $queue=@([regex]::Matches($output,'(?m)^NORMAL_QUEUE_ERROR index=(\d+) role=(command|rx|tx) operation=(6|7|22) kind=([a-z-]+) bytes=(\d+) status=(\d+) detail=(\d+) unchanged=true\s*$'))
                $pass=$pass -and $queue.Count -eq 62 -and
                    @([regex]::Matches($output,'(?m)^NORMAL_QUEUE_ERROR\b')).Count -eq 62 -and
                    @([regex]::Matches($output,'(?m)^NORMAL_QUEUE_SUMMARY errors=62 bad_address=51 invalid_argument=5 short=6 positive_mask=127 started=2 granted=1 failed=1 pending=0 preserved=true\s*$')).Count -eq 1 -and
                    @([regex]::Matches($output,'(?m)^NORMAL_QUEUE_SUMMARY\b')).Count -eq 1
                $queueNamesPrefix=@('null','one','kernel','peer','guard','mmio','cross-end','wrap')
                $index=0
                foreach($group in 0..4) {
                    $role=@('command','rx','command','tx','tx')[$group];$op=@(6,6,7,22,7)[$group]
                    $send=$group -lt 2;$raw=$group -eq 3
                    $names=$queueNamesPrefix+$(if($send){@('live-frame','maximum-plus-one')}else{
                        @('flash-output','live-frame','saved-prefix')+$(if($raw){@('maximum-plus-one','short-head','short-maximum')}else{@('short-prefix','maximum-plus-one','short-maximum')})})
                    $sizes=if($send){@(8)*9+@(@(513,193)[$group])}elseif($raw){@(8)*11+@(513,2,511)}else{@(8)*11+@(7,521,$(if($group -eq 2){199}else{519}))}
                    $statuses=if($send){@(7)*9+@(6)}elseif($raw){@(7)*11+@(6,14,14)}else{@(7)*11+@(14,6,14)}
                    $details=if($send){@(0)*9+@(@(512,192)[$group])}elseif($raw){@(0)*11+@(512,3,512)}else{@(0)*11+@(8,520,$(if($group -eq 2){200}else{520}))}
                    foreach($kind in 0..($names.Count-1)) {
                        $row=@($queue|Where-Object {[int]$_.Groups[1].Value -eq $index});$index++
                        if($row.Count -ne 1){$pass=$false;continue}
                        $g=$row[0].Groups
                        $pass=$pass -and $g[2].Value -eq $role -and [int]$g[3].Value -eq $op -and $g[4].Value -eq $names[$kind] -and
                            [int]$g[5].Value -eq $sizes[$kind] -and [int]$g[6].Value -eq $statuses[$kind] -and [int]$g[7].Value -eq $details[$kind]
                    }
                }
                $pass=$pass -and $index -eq 62
                $targets=@([regex]::Matches($output,'(?m)^NORMAL_QUEUE_TARGET index=(\d+) frame=(\d+) address=(\d+) relative=(-?\d+) valid=true\s*$'))
                $pass=$pass -and $targets.Count -eq 8 -and @([regex]::Matches($output,'(?m)^NORMAL_QUEUE_TARGET\b')).Count -eq 8
                foreach($id in @(8,18,29,30,43,44,57,58)) {
                    $row=@($targets|Where-Object {[int]$_.Groups[1].Value -eq $id})
                    if($row.Count -ne 1){$pass=$false;continue}
                    $g=$row[0].Groups;$frame=[long]$g[2].Value;$address=[long]$g[3].Value
                    $delta=if($id -in @(30,44,58)){-104}else{24}
                    $domain=if($id -eq 18){@(0x2001C800,0x2001D000)}elseif($id -lt 34){@(0x20019000,0x2001A000)}else{@(0x2001D800,0x2001E000)}
                    $pass=$pass -and $frame%8 -eq 0 -and $frame -ge $domain[0]+32 -and $frame+32 -le $domain[1] -and
                        [long]$g[4].Value -eq $delta -and $address-$frame -eq $delta
                }
                $execute|Add-Member -NotePropertyName normal_queue_errors -NotePropertyValue 62
                $pass=$pass -and (Test-NormalSnapshotOutput $output)
                $execute|Add-Member -NotePropertyName normal_snapshot_errors -NotePropertyValue 144
                $pass=$pass -and (Test-NormalRpcOutput $output)
                $execute|Add-Member -NotePropertyName normal_rpc_errors -NotePropertyValue 141
                $pass=$pass -and (Test-NormalIoOutput $output)
                $execute|Add-Member -NotePropertyName normal_io_errors -NotePropertyValue 123
                $pass=$pass -and (Test-NormalScalarOutput $output)
                $execute|Add-Member -NotePropertyName normal_scalar_errors -NotePropertyValue 48
            }
            if ($item -eq 'uart-multi') {
                $pass=$pass -and (Test-UartMultiStartupOutput $output)
                $rows=@([regex]::Matches($output,'(?m)^UART_MULTI_RESULT index=([0-7]) kind=(read|write|rx-ready|tx-ready) policy=(priority|fifo) enrolled=(\d+),(\d+) granted=(\d+),(\d+) registered=(\d+),(\d+) delivered=(\d+),(\d+) selected=(\d+),(\d+) pulses=(\d+) value=(\d+) wire=(\d+) status=0,0 valid=true\s*$'))
                $summary=@([regex]::Matches($output,'(?m)^UART_MULTI_SUMMARY cases=8 empty=8 duplicates=12 rx_bytes=6 tx_bytes=4100 checksum=368838 started=32 granted=32 pending=0 timed_out=0 valid=true\s*$'))
                $pass=$pass -and $rows.Count -eq 8 -and $summary.Count -eq 1 -and
                    @([regex]::Matches($output,'(?m)^UART_MULTI_RESULT\b')).Count -eq 8 -and
                    @([regex]::Matches($output,'(?m)^UART_MULTI_SUMMARY\b')).Count -eq 1
                foreach($i in 0..7){
                    $row=@($rows | Where-Object {[int]$_.Groups[1].Value -eq $i})
                    if($row.Count -ne 1){$pass=$false;continue}
                    $g=$row[0].Groups;$kind=@('read','write','rx-ready','tx-ready')[$i%4]
                    $consume=$i%4 -lt 2;$fifo=$i -ge 4
                    $enrol=if($fifo){@(5,4)}else{@(2,3)};$grant=if($fifo){@(5,4)}else{@(3,2)}
                    $d0=[uint32]$g[10].Value;$d1=[uint32]$g[11].Value
                    $pass=$pass -and $g[2].Value -eq $kind -and $g[3].Value -eq $(if($fifo){'fifo'}else{'priority'}) -and
                        [int]$g[4].Value -eq $enrol[0] -and [int]$g[5].Value -eq $enrol[1] -and
                        [int]$g[6].Value -eq $grant[0] -and [int]$g[7].Value -eq $grant[1] -and
                        [uint32]$g[8].Value -le [uint32]$g[9].Value -and
                        $d0 -lt [uint32]$g[8].Value+100 -and $d1 -lt [uint32]$g[9].Value+100 -and
                        [uint32]$g[12].Value -ge $d0 -and [uint32]$g[13].Value -ge $d1 -and
                        [int]$g[14].Value -eq $(if($consume){2}else{1}) -and
                        [int]$g[15].Value -eq $(if($consume){1}else{0}) -and
                        [int]$g[16].Value -eq $(if($kind -eq 'write'){1026}elseif($kind -eq 'tx-ready'){1024}else{0})
                    if($consume){$pass=$pass -and $(if($fifo){$d1 -eq $d0+5}else{$d0 -eq $d1+5})}
                    else{$pass=$pass -and $d0 -eq $d1}
                }
                $mixedRows=@([regex]::Matches($output,'(?m)^UART_MIXED_RESULT index=([0-7]) kind=(read-rx|rx-read|write-write|write-tx|tx-write|tx-tx|expire-write|arrival-ready) enrolled=5,4 completed_order=5,4 lengths=(\d+),(\d+) registered=(\d+),(\d+) fire=(\d+) delivered=(\d+),(\d+) selected=(\d+),(\d+) pulses=(\d+) value=(\d+),(\d+) wire=(\d+) status=(0|15),0 valid=true\s*$'))
                $mixedEvents=@([regex]::Matches($output,'(?m)^UART_MIXED_EVENT index=([0-7]) pulse=([0-2]) tick=(\d+) released=(\d+) completed=(\d+) ring=(\d+) pending=(\d+) blocked_unchanged=true\s*$'))
                $pass=$pass -and $mixedRows.Count -eq 8 -and $mixedEvents.Count -eq 16 -and
                    @([regex]::Matches($output,'(?m)^UART_MIXED_RESULT\b')).Count -eq 8 -and
                    @([regex]::Matches($output,'(?m)^UART_MIXED_EVENT\b')).Count -eq 16 -and
                    @([regex]::Matches($output,'(?m)^UART_MIXED_SUMMARY\b')).Count -eq 1 -and
                    @([regex]::Matches($output,'(?m)^UART_MIXED_SUMMARY cases=8 empty=8 duplicates=16 rx_bytes=9 tx_bytes=11272 checksum=1025702 started=48 granted=46 pending=0 timed_out=2 valid=true\s*$')).Count -eq 1
                foreach($mixedIndex in 0..7) {
                    $mixedRow=@($mixedRows | Where-Object {[int]$_.Groups[1].Value -eq $mixedIndex})
                    if($mixedRow.Count -ne 1){$pass=$false;continue}
                    $mixedFields=$mixedRow[0].Groups
                    $mixedPulseCount=@(2,1,3,3,2,2,1,2)[$mixedIndex]
                    $mixedOffsets=@(@(0,5),@(0,0),@(5,10),@(5,10),@(5,5),@(5,5),@(5,5),@(8,8))[$mixedIndex]
                    $mixedValues=@(@(1,0),@(0,1),@(512,1),@(512,0),@(0,1),@(0,0),@(0,1),@(0,0))[$mixedIndex]
                    $mixedCompletions=@(@(1,2),@(2),@(0,1,2),@(0,1,2),@(0,2),@(0,2),@(0),@(0,0))[$mixedIndex]
                    $mixedRings=@(@(0,1),@(0),@(1023,1024,1024),@(1023,1024,1023),@(1023,513),@(1023,512),@(1023),@(1023,1023))[$mixedIndex]
                    $mixedFire=[long]$mixedFields[7].Value
                    $pass=$pass -and $mixedFields[2].Value -eq @('read-rx','rx-read','write-write','write-tx','tx-write','tx-tx','expire-write','arrival-ready')[$mixedIndex] -and
                        [int]$mixedFields[3].Value -eq $(if($mixedIndex -lt 2){1}else{512}) -and [int]$mixedFields[4].Value -eq 1 -and
                        [long]$mixedFields[5].Value -le [long]$mixedFields[6].Value -and [long]$mixedFields[6].Value -lt $mixedFire -and
                        [int]$mixedFields[12].Value -eq $mixedPulseCount -and
                        [int]$mixedFields[15].Value -eq @(0,0,1537,1536,1025,1024,1025,1025)[$mixedIndex] -and
                        [int]$mixedFields[16].Value -eq $(if($mixedIndex -ge 6){15}else{0})
                    foreach($mixedRank in 0..1) {
                        $mixedDelivered=[long]$mixedFields[8+$mixedRank].Value
                        $mixedSelected=[long]$mixedFields[10+$mixedRank].Value
                        $pass=$pass -and $mixedDelivered -eq $mixedFire+$mixedOffsets[$mixedRank] -and
                            $(if($mixedIndex -ge 6 -and $mixedRank -eq 0){$mixedDelivered -eq [long]$mixedFields[5].Value+100}else{$mixedDelivered -lt [long]$mixedFields[5+$mixedRank].Value+100}) -and
                            $mixedSelected -ge $mixedDelivered -and $mixedSelected -lt [uint32]::MaxValue -and
                            [int]$mixedFields[13+$mixedRank].Value -eq $mixedValues[$mixedRank]
                    }
                    foreach($mixedPulse in 0..($mixedPulseCount-1)) {
                        $mixedEvent=@($mixedEvents | Where-Object {[int]$_.Groups[1].Value -eq $mixedIndex -and [int]$_.Groups[2].Value -eq $mixedPulse})
                        if($mixedEvent.Count -ne 1){$pass=$false;continue}
                        $mixedEventFields=$mixedEvent[0].Groups
                        $pass=$pass -and [long]$mixedEventFields[3].Value -eq $mixedFire+$mixedPulse*5 -and
                            [int]$mixedEventFields[4].Value -eq $(if($mixedIndex -ge 2 -and $mixedIndex -lt 6 -and $mixedPulse -eq 1){511}else{1}) -and
                            [int]$mixedEventFields[5].Value -eq $mixedCompletions[$mixedPulse] -and
                            [int]$mixedEventFields[6].Value -eq $mixedRings[$mixedPulse] -and
                            [int]$mixedEventFields[7].Value -eq 2-$mixedCompletions[$mixedPulse]
                    }
                }
                $progressRows=@([regex]::Matches($output,'(?m)^UART_PROGRESS_RESULT index=([67]) deadline=(\d+) observed=(\d+) tail_deadline=(\d+) delivered=(\d+),(\d+) status=15,0 pending=0 ring=(102[34]) last_irq=(\d+) valid=true\s*$'))
                $pass=$pass -and $progressRows.Count -eq 2 -and @([regex]::Matches($output,'(?m)^UART_PROGRESS_RESULT\b')).Count -eq 2
                foreach($progressIndex in 6..7) {
                    $progressRow=@($progressRows|Where-Object{[int]$_.Groups[1].Value -eq $progressIndex})
                    if($progressRow.Count -ne 1){$pass=$false;continue}
                    $progressFields=$progressRow[0].Groups;$progressD=[long]$progressFields[2].Value
                    $progressMixed=@($mixedRows|Where-Object{[int]$_.Groups[1].Value -eq $progressIndex})
                    if($progressMixed.Count -ne 1){$pass=$false;continue}
                    $pass=$pass -and $progressD -eq [long]$progressMixed[0].Groups[5].Value+100 -and
                        [long]$progressMixed[0].Groups[6].Value -eq [long]$progressMixed[0].Groups[5].Value+2 -and
                        [long]$progressFields[3].Value -eq $progressD+1 -and [long]$progressFields[4].Value -eq $progressD+2 -and
                        [long]$progressFields[5].Value -eq $progressD -and [long]$progressFields[6].Value -eq $progressD -and
                        [int]$progressFields[7].Value -eq $(if($progressIndex -eq 6){1024}else{1023}) -and
                        [long]$progressFields[8].Value -eq $progressD-$(if($progressIndex -eq 6){5}else{3})
                }
                $arrivalRows=@([regex]::Matches($output,'(?m)^UART_ARRIVAL_RESULT index=7 tick=(\d+) fire=(\d+) deadline=(\d+) inserted=1 pending=2 ring=1024 frames_unchanged=true valid=true\s*$'))
                $pass=$pass -and $arrivalRows.Count -eq 1 -and @([regex]::Matches($output,'(?m)^UART_ARRIVAL_RESULT\b')).Count -eq 1
                if($arrivalRows.Count -eq 1) {
                    $arrivalFields=$arrivalRows[0].Groups
                    $arrivalMixed=@($mixedRows|Where-Object{[int]$_.Groups[1].Value -eq 7})
                    if($arrivalMixed.Count -ne 1){$pass=$false}else{
                        $pass=$pass -and [long]$arrivalFields[2].Value -eq [long]$arrivalMixed[0].Groups[7].Value -and
                            [long]$arrivalFields[3].Value -eq [long]$arrivalFields[2].Value+8 -and
                            [long]$arrivalFields[1].Value -gt [long]$arrivalFields[2].Value -and
                            [long]$arrivalFields[1].Value -lt [long]$arrivalFields[2].Value+5
                    }
                }
                $execute | Add-Member -NotePropertyName uart_mixed_cases -NotePropertyValue 8
                $execute | Add-Member -NotePropertyName uart_multi_scope -NotePropertyValue 'dedicated-basic-frame-actors-test-device-not-normal-APP-or-physical-USART'
            }
            if ($item -eq 'uart') {
                $irqWork=@([regex]::Matches($output,'(?m)^UART_IRQ_WORK skipped=(\d+) serviced=(\d+) empty_preserved=true\s*$'))
                $pass=$pass -and $irqWork.Count -eq 1 -and
                    @([regex]::Matches($output,'(?m)^UART_IRQ_WORK\b')).Count -eq 1
                if($irqWork.Count -eq 1) {
                    $pass=$pass -and [uint64]$irqWork[0].Groups[1].Value -gt 0 -and
                        [uint64]$irqWork[0].Groups[2].Value -gt 0
                }
                $rows=@([regex]::Matches($output,'(?m)^UART_DEADLINE_RESULT index=(\d+) kind=(read|write|rx-ready|tx-ready) edge=(-1|0|1) registered=(\d+) deadline=(\d+) event=(\d+) delivered=(\d+) selected=(\d+) status=(\d+) value=(\d+) pending_before=(\d+) io_after=(\d+) valid=true\s*$'))
                $pass=$pass -and $rows.Count -eq 12 -and $output.Contains('UART_DEADLINE_SUMMARY cases=12 duplicates=12 started=16 granted=6 timed_out=10 pending=0 valid=true')
                foreach($i in 0..11){
                    $row=@($rows|Where-Object {[int]$_.Groups[1].Value -eq $i})
                    if($row.Count -ne 1){$pass=$false;continue}
                    $g=$row[0].Groups; $kind=@('read','write','rx-ready','tx-ready')[[int][Math]::Floor($i/3)]
                    $edge=$i%3-1; $d=[uint32]$g[5].Value
                    $status=if($edge -eq -1){0}elseif($kind -eq 'write'){15}else{8}
                    $value=if($edge -eq -1 -and $kind -eq 'read'){1}elseif($edge -eq -1 -and $kind -eq 'write'){4}else{0}
                    $io=if($kind -in @('write','tx-ready')){960+$(if($kind -eq 'write' -and $edge -eq -1){4}else{0})}elseif($kind -eq 'read' -and $edge -eq -1){0}else{1}
                    $pass=$pass -and $g[2].Value -eq $kind -and [int]$g[3].Value -eq $edge -and
                        $d -eq [uint32]$g[4].Value+20 -and [uint32]$g[6].Value -eq $d+$edge -and
                        [uint32]$g[7].Value -eq $d+$(if($edge -eq -1){-1}else{0}) -and [uint32]$g[8].Value -ge $d+5 -and
                        [uint32]$g[9].Value -eq $status -and [uint32]$g[10].Value -eq $value -and
                        [uint32]$g[11].Value -eq $(if($edge -eq 1){0}else{1}) -and [uint32]$g[12].Value -eq $io
                }
                $rewaitRows=@([regex]::Matches($output,'(?m)^UART_REWAIT_RESULT index=(\d+) kind=(read|write|rx-ready|tx-ready) old_registered=(\d+) old_deadline=(\d+) old_delivered=(\d+) old_selected=(\d+) new_registered=(\d+) event=(\d+) new_delivered=(\d+) new_selected=(\d+) old_status=(\d+) status=(\d+) value=(\d+) empty=1 duplicate=1 wire=(\d+) valid=true\s*$'))
                $pass=$pass -and $rewaitRows.Count -eq 4 -and
                    @([regex]::Matches($output,'(?m)^UART_REWAIT_RESULT\b')).Count -eq 4 -and
                    @([regex]::Matches($output,'(?m)^UART_REWAIT_SUMMARY cases=4 empty=4 duplicates=4 started=24 granted=10 timed_out=14 pending=0 valid=true\s*$')).Count -eq 1
                foreach($rewaitIndex in 0..3) {
                    $rewaitRow=@($rewaitRows|Where-Object {[int]$_.Groups[1].Value -eq $rewaitIndex})
                    if($rewaitRow.Count -ne 1){$pass=$false;continue}
                    $rewaitFields=$rewaitRow[0].Groups;$rewaitKind=@('read','write','rx-ready','tx-ready')[$rewaitIndex]
                    $rewaitDeadline=[uint32]$rewaitFields[4].Value;$rewaitRegistered=[uint32]$rewaitFields[7].Value
                    $pass=$pass -and $rewaitFields[2].Value -eq $rewaitKind -and
                        $rewaitDeadline -eq [uint32]$rewaitFields[3].Value+20 -and [uint32]$rewaitFields[5].Value -eq $rewaitDeadline -and
                        [uint32]$rewaitFields[6].Value -ge $rewaitDeadline -and $rewaitRegistered -ge [uint32]$rewaitFields[6].Value -and
                        [uint32]$rewaitFields[8].Value -eq $rewaitRegistered+3 -and [uint32]$rewaitFields[9].Value -eq $rewaitRegistered+3 -and
                        [uint32]$rewaitFields[10].Value -ge [uint32]$rewaitFields[9].Value -and
                        [uint32]$rewaitFields[11].Value -eq $(if($rewaitKind -eq 'write'){15}else{8}) -and
                        [uint32]$rewaitFields[12].Value -eq 0 -and
                        [uint32]$rewaitFields[13].Value -eq $(if($rewaitKind -eq 'read'){1}elseif($rewaitKind -eq 'write'){4}else{0}) -and
                        [uint32]$rewaitFields[14].Value -eq $(if($rewaitKind -eq 'write'){1028}elseif($rewaitKind -eq 'tx-ready'){1024}else{0})
                }
                $execute | Add-Member -NotePropertyName uart_rewait_scope -NotePropertyValue 'timeout-reenrollment-current-level-condition-not-identity-bearing-old-IRQ'
            }
            if ($item -eq 'fp-context') {
                $mixed = @([regex]::Matches($output, '(?m)^MIXED_CONTEXT trusted_pid=4 rounds=64 raw_saves=(\d+) raw_restores=(\d+) initial_control=2 control=6 initial_return=4294967293 restored_return=4294967277 valid=true\s*$'))
                $pass = $pass -and $mixed.Count -eq 1 -and @([regex]::Matches($output, '(?m)^MIXED_CONTEXT\b')).Count -eq 1
                if ($mixed.Count -eq 1) {
                    $pass = $pass -and [uint64]$mixed[0].Groups[1].Value -ge 64 -and $mixed[0].Groups[1].Value -eq $mixed[0].Groups[2].Value
                }
            }
            if ($item -eq 'boot-pending') {
                $policyReceipts = @([regex]::Matches($output, '(?m)^BOOT_INTERRUPT_POLICY_RESULT rejections=(17|18) late_rejections=2 irqs=2 align=true pending_preserved=true debug_monitor_supported=(false|true) valid=true\s*$'))
                $pass = $pass -and $policyReceipts.Count -eq 1
                if ($policyReceipts.Count -eq 1) {
                    $supported = $policyReceipts[0].Groups[2].Value -eq 'true'
                    $unsupported = @([regex]::Matches($output, '(?m)^UNSUPPORTED_INTERRUPT_POLICY stimulus=debug-monitor-enable observed=0 required=F411\s*$'))
                    $pass = $pass -and [int]$policyReceipts[0].Groups[1].Value -eq $(if($supported){18}else{17}) -and $unsupported.Count -eq $(if($supported){0}else{1})
                    $execute | Add-Member -NotePropertyName interrupt_policy_debug_monitor -NotePropertyValue $(if($supported){'passed'}else{'unsupported-required-F411'})
                }
                $irqReceipts = @([regex]::Matches($output, '(?m)^BOOT_IRQ_CONFIG_RESULT rejections=9 irqs=2 group=0 priorities=0,0 pending_preserved=true unchanged=true\s*$'))
                $pass = $pass -and $irqReceipts.Count -eq 1
                $bindings = @([regex]::Matches($output, '(?m)^BOOT_IMAGE_BINDING role=(command|rx|tx|health|sender) pid=(\d+) arena=(0x[0-9a-f]+) priority=(\d+) header=(0x[0-9a-f]+) state=(0x[0-9a-f]+) worker=(0x[0-9a-f]+) trampoline=(0x[0-9a-f]+) sp=(0x[0-9a-f]+) control=0x3 exc=0xfffffffd valid=true\s*$'))
                $roles = @('command','rx','tx','health','sender')
                $arenas = @(0x20018000,0x2001C000,0x2001D000,0x2001A000,0x20010000)
                $ends = @(0x2001A000,0x2001D000,0x2001E000,0x2001C000,0x20018000)
                $pass = $pass -and $bindings.Count -eq 5 -and $output.Contains('BOOT_BINDING_RESULT images=5 frames=5 negative_controls=40 headers_unchanged=5 valid=true')
                foreach ($i in 0..4) {
                    $row = @($bindings | Where-Object { $_.Groups[1].Value -eq $roles[$i] })
                    if ($row.Count -ne 1) { $pass = $false; continue }
                    $g = $row[0].Groups
                    $arena = [Convert]::ToUInt32($g[3].Value.Substring(2),16)
                    $header = [Convert]::ToUInt32($g[5].Value.Substring(2),16)
                    $state = [Convert]::ToUInt32($g[6].Value.Substring(2),16)
                    $worker = [Convert]::ToUInt32($g[7].Value.Substring(2),16)
                    $trampoline = [Convert]::ToUInt32($g[8].Value.Substring(2),16)
                    $sp = [Convert]::ToUInt32($g[9].Value.Substring(2),16)
                    $pass = $pass -and [int]$g[2].Value -eq $i + 2 -and [int]$g[4].Value -eq $i + 1 -and
                        $arena -eq $arenas[$i] -and $header -eq $arena -and $state -eq $arena + 8 -and $sp -eq $ends[$i] - 72 -and
                        $worker -ge 0x08000000 -and $worker -lt 0x08080000 -and $trampoline -ge 0x08000000 -and $trampoline -lt 0x08080000
                }
            }
            if ($item -eq 'boot-rollback') {
                $rollback = @([regex]::Matches($output, '(?m)^BOOT_ROLLBACK case=(\d+) rejected=true arena_words=14336 live=2 claimed=0 starts=0 traces=0 tick=0\s*$'))
                $pass = $pass -and $rollback.Count -eq 14 -and
                    @([regex]::Matches($output,'(?m)^BOOT_ROLLBACK\b')).Count -eq 14 -and
                    @([regex]::Matches($output,'(?m)^BOOT_ROLLBACK_COMMIT rejections=14 traces_after_commit=5 claimed=3 starts=1\s*$')).Count -eq 1 -and
                    @([regex]::Matches($output,'(?m)^BOOT_PREFLIGHT_NO_MPU rejected=true arena_words=14336 live=1 traces=0 valid=true\s*$')).Count -eq 1 -and
                    @([regex]::Matches($output,'(?m)^BOOT_PREFLIGHT_RUNNING rejected=true task=1 state_unchanged=true valid=true\s*$')).Count -eq 1
                foreach($tag in @('BOOT_ROLLBACK_COMMIT','BOOT_PREFLIGHT_NO_MPU','BOOT_PREFLIGHT_RUNNING')) {
                    $pass=$pass -and @([regex]::Matches($output,"(?m)^$tag\b")).Count -eq 1
                }
                $coordinator=@([regex]::Matches($output,'(?m)^BOOT_PREFLIGHT_COORDINATOR total_words=256 free_low_words=(\d+) warn=false valid=true\s*$'))
                $pass=$pass -and $coordinator.Count -eq 1 -and @([regex]::Matches($output,'(?m)^BOOT_PREFLIGHT_COORDINATOR\b')).Count -eq 1
                if($coordinator.Count -eq 1){$pass=$pass -and [int]$coordinator[0].Groups[1].Value -gt 64 -and [int]$coordinator[0].Groups[1].Value -le 256}
                foreach ($i in 0..13) {
                    $pass = $pass -and @($rollback | Where-Object { [int]$_.Groups[1].Value -eq $i }).Count -eq 1
                }
                $resource=@([regex]::Matches($output,'(?m)^BOOT_PREFLIGHT_RESOURCE case=(\d+) error=(InvalidResource|ResourceCapacity) restored=true valid=true\s*$'))
                $pass=$pass -and $resource.Count -eq 7 -and @([regex]::Matches($output,'(?m)^BOOT_PREFLIGHT_RESOURCE\b')).Count -eq 7
                foreach($i in 7..13) {
                    $r=@($resource|Where-Object{[int]$_.Groups[1].Value -eq $i})
                    $pass=$pass -and $r.Count -eq 1
                    if($r.Count -eq 1){$pass=$pass -and $r[0].Groups[2].Value -eq $(if($i -eq 12){'ResourceCapacity'}else{'InvalidResource'})}
                }
            }
            if ($TimingHooks) {
                if($SvcEnvelope){$pass=$pass -and (Test-SvcEnvelopeOutput $output) -and (Test-SvcEnvelopeSwitchOutput $output) -and (Test-SvcEnvelopeWitnessOutput $output) -and (Test-SvcHandlerOutput $output) -and (Test-SvcHandlerLocalOutput $output) -and (Test-SvcDeferredOutput $output)}
                elseif($output -match '(?m)^(?:TIMING_SVC_ENVELOPE(?:_SWITCH|_WITNESS)?|TIMING_SVC_HANDLER)\b'){$pass=$false}
                if($LseReference){$pass=$pass -and (Test-LseReferenceOutput $output)}
                elseif($output -match '(?m)^TIMING_LSE_'){$pass=$false}
                if($SvcEntryScratch){$pass=$pass -and (Test-SvcEntryScratchOutput $output)}
                elseif($output -match '(?m)^(?:TIMING_SVC_ENTRY_SCRATCH|SVC_ENTRY_SCRATCH_)'){$pass=$false}
                $cost=@([regex]::Matches($output,'(?m)^TIMING_SVC_COST_WINDOW maximum=(\d+) frozen=true source=test-io target_timing=false\s*$'))
                $pass=$pass -and $cost.Count -eq 1 -and @([regex]::Matches($output,'(?m)^TIMING_SVC_COST_WINDOW\b')).Count -eq 1 -and
                    @([regex]::Matches($output,'(?m)^TIMING_SVC_COST_LOCAL cases=10 native_asm=true bytes=32 source=test-io target_timing=false\s*$')).Count -eq 1 -and
                    @([regex]::Matches($output,'(?m)^TIMING_SVC_COST_LOCAL\b')).Count -eq 1
                if($cost.Count -eq 1){$pass=$pass -and [uint32]$cost[0].Groups[1].Value -gt 0 -and [uint32]$cost[0].Groups[1].Value -lt 65535}
                $published=@([regex]::Matches($output,'(?m)^TIMING_SVC_PUBLISHED_WINDOW maximum_upper_cycles=(\d+) quantum=64 frozen=true source=test-io target_timing=false\s*$'))
                $pass=$pass -and $published.Count -eq 1 -and @([regex]::Matches($output,'(?m)^TIMING_SVC_PUBLISHED_WINDOW\b')).Count -eq 1 -and
                    @([regex]::Matches($output,'(?m)^TIMING_SVC_PUBLISHED_LOCAL boundaries=7 invalid=5 maximum=true owner=true native_asm=true source=test-io target_timing=false\s*$')).Count -eq 1 -and
                    @([regex]::Matches($output,'(?m)^TIMING_SVC_PUBLISHED_LOCAL\b')).Count -eq 1
                if($published.Count -eq 1 -and $cost.Count -eq 1){
                    $upper=[uint32]$published[0].Groups[1].Value
                    $pass=$pass -and $upper -ge [uint32]$cost[0].Groups[1].Value -and $upper -le 16256 -and $upper -gt 0 -and $upper%64 -eq 0
                }
                $workers=if($item -eq 'reference-app'){4}else{5}
                $tasks=$workers+1
                $stack=@([regex]::Matches($output,"(?m)^TIMING_HOOK_STACK tasks=$tasks minimum_free_words=(\d+) warning=false gate=64 source=test-io\s*$"))
                $pass=$pass -and $stack.Count -eq 1 -and @([regex]::Matches($output,'(?m)^TIMING_HOOK_STACK\b')).Count -eq 1
                if($stack.Count -eq 1){$pass=$pass -and [uint32]$stack[0].Groups[1].Value -gt 64}
                $hook=@([regex]::Matches($output,"(?m)^TIMING_HOOK_RESULT invalid=false svc=(\d+) blocked=(\d+) masks=(\d+) published=(\d+) selected=(\d+) started=(\d+) completed=(\d+) queued=0 responses=0 observed=$workers conserved=true source=trusted-test-io target_timing=false\s*$"))
                $pass=$pass -and $hook.Count -eq 1 -and
                    @([regex]::Matches($output,'(?m)^TIMING_HOOK_RESULT\b')).Count -eq 1 -and
                    @([regex]::Matches($output,'(?m)^TIMING_HOOK_SOURCE trusted-test-io target_timing=false mpu=true span=10000-sequence-units\s*$')).Count -eq 1
                if($hook.Count -eq 1) {
                    $g=$hook[0].Groups
                    $pass=$pass -and [uint64]$g[1].Value -gt 0 -and [uint64]$g[2].Value -gt 0 -and
                        [uint64]$g[3].Value -gt 0 -and [uint64]$g[4].Value -eq [uint64]$g[5].Value -and
                        [uint64]$g[6].Value -eq [uint64]$g[7].Value
                }
                if($item -eq 'reference-app') {
                    $pass=$pass -and @([regex]::Matches($output,'(?m)^TIMING_REFERENCE_MASK union=true nested=true restored=true max_preserved=true noop=true pendsv_preserved=true samples=1 target_timing=false\s*$')).Count -eq 1
                    $pass=$pass -and (Test-SvcNestedOutput $output)
                }
            }
            $results.Add([pscustomobject]@{case=$item;id=$label;parameters=$variant;passed=$pass;build=$build;execution=$execute;firmware_sha256=(Get-FileHash -LiteralPath $elf -Algorithm SHA256).Hash})
            if (-not $pass) { throw "MPU validation failed: $label" }
        }
    }
    foreach ($source in $metadata.sources) {
        if ((Get-FileHash -LiteralPath (Join-Path $root $source.path) -Algorithm SHA256).Hash -ne $source.sha256) {
            throw "Source changed during validation: $($source.path)"
        }
    }
    $metadata.status = 'passed'
    $exitCode = 0
} catch {
    $metadata.status = 'failed'
    $metadata.error = $_.Exception.Message
    Write-Host "ERROR: $($_.Exception.Message)"
} finally {
    $metadata.results = @($results.ToArray())
    $metadata.finished_at = (Get-Date).ToString('o')
    $metadata | ConvertTo-Json -Depth 9 | Set-Content -LiteralPath (Join-Path $run 'result.json') -Encoding UTF8
    Write-Host "Artifacts: $run"
}
exit $exitCode
