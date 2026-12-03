function Test-SvcHandlerLocalOutput([string]$Output) {
    $pattern='(?m)^TIMING_SVC_HANDLER_LOCAL cases=2000 phases=5 guards=true maxima=true native_asm=true source=test-io target_timing=false\r?$'
    $rows=@([regex]::Matches($Output,$pattern))
    $hook=@([regex]::Matches($Output,'(?m)^TIMING_HOOK_SOURCE trusted-test-io target_timing=false mpu=true span=10000-sequence-units\r?$'))
    return $rows.Count -eq 1 -and @([regex]::Matches($Output,'(?m)^TIMING_SVC_HANDLER_LOCAL\b')).Count -eq 1 -and
        $hook.Count -eq 1 -and @([regex]::Matches($Output,'(?m)^TIMING_HOOK_SOURCE\b')).Count -eq 1 -and
        $rows[0].Index -lt $hook[0].Index
}

function Test-LseReferenceOutput([string]$Output) {
    $pattern='(?m)^TIMING_LSE_REFERENCE captures=129 windows=1 periods=1024 delta=2667520 irqs=131 basepri=16 wrap=true thread_denied=true svc_denied=true drain_rejected=true frozen_immutable=true source=test-io target_timing=false\r?$'
    return @([regex]::Matches($Output,$pattern)).Count -eq 1 -and
        @([regex]::Matches($Output,'(?m)^TIMING_LSE_')).Count -eq 1
}

function Test-SvcEnvelopeOutput([string]$Output) {
    $pattern='(?m)^TIMING_SVC_ENVELOPE calls=(\d+) admitted=(\d+) returned=(\d+) rejected=(\d+) blocked=(\d+) frozen=(\d+) roles=15 maximum=(\d+) pending=0 immutable=true source=test-io target_timing=false\r?$'
    $matches=@([regex]::Matches($Output,$pattern))
    if($matches.Count -ne 1 -or @([regex]::Matches($Output,'(?m)^TIMING_SVC_ENVELOPE\b')).Count -ne 1){return $false}
    if($Output -match '(?m)^FAIL\b|^MPU_FAULT\b|panic:'){return $false}
    $values=@()
    foreach($index in 1..7){
        [uint32]$value=0
        if(-not [uint32]::TryParse($matches[0].Groups[$index].Value,[ref]$value)){return $false}
        $values+=([uint64]$value)
    }
    $calls,$admitted,$returned,$rejected,$blocked,$frozen,$maximum=$values
    $hook=@([regex]::Matches($Output,'(?m)^TIMING_HOOK_RESULT invalid=false svc=(\d+) blocked=(\d+) masks=\d+ published=\d+ selected=\d+ started=\d+ completed=\d+ queued=0 responses=0 observed=4 conserved=true source=trusted-test-io target_timing=false\r?$'))
    if($hook.Count -ne 1 -or @([regex]::Matches($Output,'(?m)^TIMING_HOOK_RESULT\b')).Count -ne 1 -or
       $matches[0].Index -ge $hook[0].Index){return $false}
    [uint32]$svc=0;[uint32]$svcBlocked=0
    if(-not [uint32]::TryParse($hook[0].Groups[1].Value,[ref]$svc) -or
       -not [uint32]::TryParse($hook[0].Groups[2].Value,[ref]$svcBlocked)){return $false}
    # START may precede the capture cutoff while its target SVC follows it.
    # At most one such outstanding envelope exists per protected worker.
    if($admitted -lt $svc -or $admitted -gt ([uint64]$svc+4) -or
       $blocked -lt $svcBlocked -or $blocked -gt ([uint64]$svcBlocked+4)){return $false}
    return $returned -gt 0 -and $blocked -gt 0 -and $frozen -gt 0 -and
        $admitted -eq ($returned+$rejected+$blocked) -and $calls -ge ($admitted+$frozen) -and
        $maximum -gt 0 -and $maximum -le 0x00ffffff
}

function Test-SvcEnvelopeWitnessOutput([string]$Output) {
    $pattern='(?m)^TIMING_SVC_ENVELOPE_WITNESS maximum=(\d+) ticks=(\d+) slot=(\d+) switches=(\d+) frozen=true same_maximum=true source=test-io target_timing=false\r?$'
    $rows=@([regex]::Matches($Output,$pattern))
    if($rows.Count -ne 1 -or @([regex]::Matches($Output,'(?m)^TIMING_SVC_ENVELOPE_WITNESS\b')).Count -ne 1){return $false}
    $values=@()
    foreach($index in 1..4){
        [uint32]$value=0
        if(-not [uint32]::TryParse($rows[0].Groups[$index].Value,[ref]$value)){return $false}
        $values+=([uint64]$value)
    }
    $maximum,$ticks,$slot,$switches=$values
    $envelope=[regex]::Match($Output,'(?m)^TIMING_SVC_ENVELOPE .*maximum=(\d+) pending=0')
    [uint32]$original=0
    if(-not $envelope.Success -or -not [uint32]::TryParse($envelope.Groups[1].Value,[ref]$original)){return $false}
    return (Test-SvcEnvelopeOutput $Output) -and $maximum -eq $original -and
        $ticks -le 1000000 -and $maximum -le (($ticks+1)*84) -and $slot -lt 4 -and
        $rows[0].Index -lt $envelope.Index
}

function Test-SvcEntryScratchOutput([string]$Output) {
    $armed=@([regex]::Matches($Output,'(?m)^SVC_ENTRY_SCRATCH_ARMED saved_r0=251 action=clear-live-r0 frame_unchanged=true source=test-io target_timing=false\r?$'))
    $done=@([regex]::Matches($Output,'(?m)^TIMING_SVC_ENTRY_SCRATCH ends=(\d+) live_r0=0 saved_r0=251 frame_unchanged=true source=test-io target_timing=false\r?$'))
    if($armed.Count -ne 1 -or $done.Count -ne 1 -or
       @([regex]::Matches($Output,'(?m)^SVC_ENTRY_SCRATCH_ARMED\b')).Count -ne 1 -or
       @([regex]::Matches($Output,'(?m)^TIMING_SVC_ENTRY_SCRATCH\b')).Count -ne 1 -or
       $armed[0].Index -ge $done[0].Index -or $Output -match '(?m)^SVC_ENTRY_SCRATCH_(?:REJECT|MISROUTED)\b'){return $false}
    [uint32]$ends=0
    if(-not [uint32]::TryParse($done[0].Groups[1].Value,[ref]$ends) -or $ends -eq 0){return $false}
    return (Test-SvcEnvelopeOutput $Output) -and
        $done[0].Index -lt [regex]::Match($Output,'(?m)^TIMING_SVC_ENVELOPE\b').Index
}

function Test-SvcEnvelopeSwitchOutput([string]$Output) {
    $pattern='(?m)^TIMING_SVC_ENVELOPE_SWITCH count=(\d+) from=(\d+) to=(\d+) psp=(\d+) pc=(\d+) outcome=(\d+) site=target-return pending=true frame_checked=true source=test-io target_timing=false\r?$'
    $rows=@([regex]::Matches($Output,$pattern))
    if($rows.Count -ne 1 -or @([regex]::Matches($Output,'(?m)^TIMING_SVC_ENVELOPE_SWITCH\b')).Count -ne 1){return $false}
    $values=@()
    foreach($index in 1..6){
        [uint32]$value=0
        if(-not [uint32]::TryParse($rows[0].Groups[$index].Value,[ref]$value)){return $false}
        $values+=([uint64]$value)
    }
    $count,$from,$to,$psp,$pc,$outcome=$values
    if($count -eq 0 -or $from -eq $to -or $from -lt 1 -or $from -gt 4 -or $to -gt 4 -or
       $psp -lt 0x20010000 -or $psp -ge 0x2001e000 -or $psp%8 -ne 0 -or
       $pc -lt 0x08000002 -or $pc -ge 0x08100000 -or $pc%2 -ne 0 -or $outcome -gt 1){return $false}
    $envelope=[regex]::Match($Output,'(?m)^TIMING_SVC_ENVELOPE\b')
    return (Test-SvcEnvelopeOutput $Output) -and $envelope.Success -and $rows[0].Index -lt $envelope.Index
}

function Test-SvcHandlerOutput([string]$Output) {
    $pattern='(?m)^TIMING_SVC_HANDLER immediate=(\d+) wait=(\d+) frozen=true scope=handler-software complete_exception=false source=test-io target_timing=false\r?$'
    $rows=@([regex]::Matches($Output,$pattern))
    if($rows.Count -ne 1 -or @([regex]::Matches($Output,'(?m)^TIMING_SVC_HANDLER\b')).Count -ne 1){return $false}
    foreach($index in 1..2){
        [uint32]$value=0
        if(-not [uint32]::TryParse($rows[0].Groups[$index].Value,[ref]$value) -or $value -eq 0 -or $value -ge 65535){return $false}
    }
    return (Test-SvcEnvelopeSwitchOutput $Output) -and (Test-SvcViewOutput $Output) -and
        $rows[0].Index -lt [regex]::Match($Output,'(?m)^TIMING_SVC_ENVELOPE_SWITCH\b').Index
}

function Test-SvcViewOutput([string]$Output) {
    $rows=@([regex]::Matches($Output,'(?m)^TIMING_SVC_VIEW fast=1 deferred=1 basepri=0 thread_denied=true irq_denied=true bounds=5 borrowed=true released=true source=test-io target_timing=false\r?$'))
    return $rows.Count -eq 1 -and @([regex]::Matches($Output,'(?m)^TIMING_SVC_VIEW\b')).Count -eq 1 -and
        $rows[0].Index -lt [regex]::Match($Output,'(?m)^TIMING_SVC_HANDLER\b').Index
}

function Test-SvcDeferredOutput([string]$Output) {
    $pattern='(?m)^TIMING_SVC_DEFERRED maximum=(\d+) pending=0 frozen=true paired=true immutable=true complete_exception=false source=test-io target_timing=false\r?$'
    $rows=@([regex]::Matches($Output,$pattern))
    if($rows.Count -ne 1 -or @([regex]::Matches($Output,'(?m)^TIMING_SVC_DEFERRED\b')).Count -ne 1){return $false}
    [uint32]$maximum=0
    if(-not [uint32]::TryParse($rows[0].Groups[1].Value,[ref]$maximum) -or $maximum -eq 0){return $false}
    $envelope=[regex]::Match($Output,'(?m)^TIMING_SVC_ENVELOPE .*maximum=(\d+) pending=0')
    [uint32]$upper=0
    if(-not $envelope.Success -or -not [uint32]::TryParse($envelope.Groups[1].Value,[ref]$upper)){return $false}
    return (Test-SvcEnvelopeOutput $Output) -and $maximum -le $upper -and $rows[0].Index -lt $envelope.Index
}

function Test-SvcNestedOutput([string]$Output) {
    $rows=@([regex]::Matches($Output,'(?m)^TIMING_SVC_NESTED_LOCAL cases=15 wrappers=4 context=svc context_denied=true state_preserved=true source=test-io target_timing=false\r?$'))
    return $rows.Count -eq 1 -and @([regex]::Matches($Output,'(?m)^TIMING_SVC_NESTED_LOCAL\b')).Count -eq 1 -and
        -not [regex]::IsMatch($Output,'(?m)^FAIL\b')
}
