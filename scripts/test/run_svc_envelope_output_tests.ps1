param()
$ErrorActionPreference='Stop'
$root=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
. (Join-Path $root 'scripts/lib/svc_envelope_output.ps1')
$run=Join-Path $root ('runs/svc-envelope-output-tests/{0}-{1}' -f (Get-Date -Format 'yyyyMMdd-HHmmss'),([guid]::NewGuid().ToString('N').Substring(0,6)))
$null=New-Item -ItemType Directory -Path $run
$envelope='TIMING_SVC_ENVELOPE calls=100 admitted=80 returned=50 rejected=0 blocked=30 frozen=20 roles=15 maximum=420 pending=0 immutable=true source=test-io target_timing=false'
$hook='TIMING_HOOK_RESULT invalid=false svc=80 blocked=30 masks=10 published=4 selected=4 started=4 completed=4 queued=0 responses=0 observed=4 conserved=true source=trusted-test-io target_timing=false'
$sample=$envelope+"`n"+$hook
$cases=@(
    @('valid',$sample,$true),
    @('missing','',$false),
    @('duplicate',($sample+"`n"+$sample),$false),
    @('zero-maximum',($sample -replace 'maximum=420','maximum=0'),$false),
    @('overflow-maximum',($sample -replace 'maximum=420','maximum=16777216'),$false),
    @('overflow-counter',($sample -replace 'calls=100','calls=4294967296'),$false),
    @('wrong-accounting',($sample -replace 'admitted=80','admitted=79'),$false),
    @('missing-blocking',($sample -replace 'blocked=30','blocked=0'),$false),
    @('missing-freeze',($sample -replace 'frozen=20','frozen=0'),$false),
    @('calls-too-small',($sample -replace 'calls=100','calls=99'),$false),
    @('incomplete-roles',($sample -replace 'roles=15','roles=7'),$false),
    @('outstanding',($sample -replace 'pending=0','pending=1'),$false),
    @('changed-frozen',($sample -replace 'immutable=true','immutable=false'),$false),
    @('wrong-source',($sample -replace 'source=test-io','source=hardware'),$false),
    @('false-physical-claim',($sample -replace 'target_timing=false','target_timing=true'),$false),
    @('failure',($sample+"`nFAIL protocol"),$false),
    @('malformed-extra',($sample+"`nTIMING_SVC_ENVELOPE forged"),$false)
    @('missing-hook',$envelope,$false),
    @('duplicated-hook',($sample+"`n"+$hook),$false),
    @('target-count-exceeds-starts',($sample -replace 'svc=80','svc=81'),$false),
    @('unbounded-extra-starts',($sample -replace 'svc=80','svc=75'),$false),
    @('cutoff-four-outstanding',($sample -replace 'svc=80','svc=76' -replace 'blocked=30 masks','blocked=26 masks'),$true),
    @('reordered',($hook+"`n"+$envelope),$false)
)
$rows=@()
foreach($case in $cases){
    $actual=Test-SvcEnvelopeOutput $case[1]
    $rows += [ordered]@{name=$case[0];expected=$case[2];actual=$actual;passed=($actual -eq $case[2])}
    if($actual -ne $case[2]){throw "Unexpected receipt verdict: $($case[0])"}
}
$witness='TIMING_SVC_ENVELOPE_WITNESS maximum=420 ticks=5 slot=1 switches=3 frozen=true same_maximum=true source=test-io target_timing=false'
$witnessSample=$witness+"`n"+$sample
$witnessCases=@(
    @('witness-valid',$witnessSample,$true),
    @('witness-zero-switches',($witnessSample -replace 'switches=3','switches=0'),$true),
    @('witness-wrapped-counter',($witnessSample -replace 'switches=3','switches=4294967295'),$true),
    @('witness-missing',$sample,$false),
    @('witness-duplicate',($witness+"`n"+$witnessSample),$false),
    @('witness-malformed',($witnessSample+"`nTIMING_SVC_ENVELOPE_WITNESS forged"),$false),
    @('witness-counter-overflow',($witnessSample -replace 'switches=3','switches=4294967296'),$false),
    @('witness-different-maximum',($witnessSample -replace 'WITNESS maximum=420','WITNESS maximum=421'),$false),
    @('witness-bad-slot',($witnessSample -replace 'slot=1','slot=4'),$false),
    @('witness-clock-ratio',($witnessSample -replace 'ticks=5','ticks=0'),$false),
    @('witness-tick-capacity',($witnessSample -replace 'ticks=5','ticks=1000001'),$false),
    @('witness-late',($sample+"`n"+$witness),$false),
    @('witness-not-frozen',($witnessSample -replace 'frozen=true same','frozen=false same'),$false),
    @('witness-not-same-sample',($witnessSample -replace 'same_maximum=true','same_maximum=false'),$false),
    @('witness-physical-claim',($witnessSample -replace 'target_timing=false','target_timing=true'),$false)
)
foreach($case in $witnessCases){
    $actual=Test-SvcEnvelopeWitnessOutput $case[1]
    $rows += [ordered]@{name=$case[0];expected=$case[2];actual=$actual;passed=($actual -eq $case[2])}
    if($actual -ne $case[2]){throw "Unexpected witness verdict: $($case[0])"}
}
$armed='SVC_ENTRY_SCRATCH_ARMED saved_r0=251 action=clear-live-r0 frame_unchanged=true source=test-io target_timing=false'
$done='TIMING_SVC_ENTRY_SCRATCH ends=100 live_r0=0 saved_r0=251 frame_unchanged=true source=test-io target_timing=false'
$scratch=$armed+"`n"+$done+"`n"+$sample
$scratchCases=@(
    @('scratch-valid',$scratch,$true),
    @('scratch-missing-armed',($done+"`n"+$sample),$false),
    @('scratch-duplicate-armed',($armed+"`n"+$scratch),$false),
    @('scratch-missing-done',($armed+"`n"+$sample),$false),
    @('scratch-duplicate-done',($scratch+"`n"+$done),$false),
    @('scratch-zero-ends',($scratch -replace 'ends=100','ends=0'),$false),
    @('scratch-overflow',($scratch -replace 'ends=100','ends=4294967296'),$false),
    @('scratch-wrong-live',($scratch -replace 'live_r0=0','live_r0=1'),$false),
    @('scratch-wrong-saved',($scratch -replace 'saved_r0=251','saved_r0=250'),$false),
    @('scratch-frame-changed',($scratch -replace 'frame_unchanged=true','frame_unchanged=false'),$false),
    @('scratch-physical-claim',($scratch -replace 'target_timing=false','target_timing=true'),$false),
    @('scratch-wrong-source',($scratch -replace 'source=test-io','source=hardware'),$false),
    @('scratch-misroute',($scratch+"`nSVC_ENTRY_SCRATCH_MISROUTED saved_r0=251"),$false),
    @('scratch-reject',($scratch+"`nSVC_ENTRY_SCRATCH_REJECT reason=2"),$false),
    @('scratch-reordered',($done+"`n"+$armed+"`n"+$sample),$false),
    @('scratch-late-report',($armed+"`n"+$sample+"`n"+$done),$false)
)
foreach($case in $scratchCases){
    $actual=Test-SvcEntryScratchOutput $case[1]
    $rows += [ordered]@{name=$case[0];expected=$case[2];actual=$actual;passed=($actual -eq $case[2])}
    if($actual -ne $case[2]){throw "Unexpected scratch verdict: $($case[0])"}
}
$switched='TIMING_SVC_ENVELOPE_SWITCH count=3 from=2 to=1 psp=536977408 pc=134250000 outcome=0 site=target-return pending=true frame_checked=true source=test-io target_timing=false'
$switchSample=$switched+"`n"+$sample
$switchCases=@(
    @('switch-valid',$switchSample,$true),
    @('switch-rejected-nonblocking',($switchSample -replace 'outcome=0','outcome=1'),$true),
    @('switch-missing',$sample,$false),
    @('switch-duplicate',($switched+"`n"+$switchSample),$false),
    @('switch-malformed',($switchSample+"`nTIMING_SVC_ENVELOPE_SWITCH forged"),$false),
    @('switch-zero',($switchSample -replace 'count=3','count=0'),$false),
    @('switch-overflow',($switchSample -replace 'count=3','count=4294967296'),$false),
    @('switch-same-task',($switchSample -replace 'to=1','to=2'),$false),
    @('switch-trusted-from',($switchSample -replace 'from=2','from=0'),$false),
    @('switch-unknown-task',($switchSample -replace 'to=1','to=5'),$false),
    @('switch-low-psp',($switchSample -replace 'psp=536977408','psp=536870912'),$false),
    @('switch-high-psp',($switchSample -replace 'psp=536977408','psp=536993792'),$false),
    @('switch-misaligned-psp',($switchSample -replace 'psp=536977408','psp=536977412'),$false),
    @('switch-low-pc',($switchSample -replace 'pc=134250000','pc=0'),$false),
    @('switch-odd-pc',($switchSample -replace 'pc=134250000','pc=134250001'),$false),
    @('switch-blocked',($switchSample -replace 'outcome=0','outcome=2'),$false),
    @('switch-cleared-envelope',($switchSample -replace 'pending=true','pending=false'),$false),
    @('switch-unchecked-frame',($switchSample -replace 'frame_checked=true','frame_checked=false'),$false),
    @('switch-wrong-site',($switchSample -replace 'site=target-return','site=entry'),$false),
    @('switch-physical-claim',($switchSample -replace 'target_timing=false','target_timing=true'),$false),
    @('switch-wrong-source',($switchSample -replace 'source=test-io','source=hardware'),$false),
    @('switch-late',($sample+"`n"+$switched),$false),
    @('switch-bad-envelope',($switchSample -replace 'maximum=420','maximum=0'),$false)
)
foreach($case in $switchCases){
    $actual=Test-SvcEnvelopeSwitchOutput $case[1]
    $rows += [ordered]@{name=$case[0];expected=$case[2];actual=$actual;passed=($actual -eq $case[2])}
    if($actual -ne $case[2]){throw "Unexpected switch verdict: $($case[0])"}
}
$handler='TIMING_SVC_HANDLER immediate=840 wait=1008 frozen=true scope=handler-software complete_exception=false source=test-io target_timing=false'
$view='TIMING_SVC_VIEW fast=1 deferred=1 basepri=0 thread_denied=true irq_denied=true bounds=5 borrowed=true released=true source=test-io target_timing=false'
$handlerSample=$view+"`n"+$handler+"`n"+$switchSample
$handlerCases=@(
    @('handler-valid',$handlerSample,$true),
    @('handler-missing',$switchSample,$false),
    @('handler-duplicate',($handler+"`n"+$handlerSample),$false),
    @('handler-malformed',($handlerSample+"`nTIMING_SVC_HANDLER forged"),$false),
    @('handler-zero-immediate',($handlerSample -replace 'immediate=840','immediate=0'),$false),
    @('handler-zero-wait',($handlerSample -replace 'wait=1008','wait=0'),$false),
    @('handler-capacity',($handlerSample -replace 'wait=1008','wait=65535'),$false),
    @('handler-overflow',($handlerSample -replace 'immediate=840','immediate=4294967296'),$false),
    @('handler-not-frozen',($handlerSample -replace 'frozen=true scope','frozen=false scope'),$false),
    @('handler-false-completeness',($handlerSample -replace 'complete_exception=false','complete_exception=true'),$false),
    @('handler-false-physical',($handlerSample -replace 'target_timing=false','target_timing=true'),$false),
    @('handler-wrong-source',($handlerSample -replace 'source=test-io','source=hardware'),$false),
    @('handler-late',($switchSample+"`n"+$handler),$false),
    @('view-missing',($handler+"`n"+$switchSample),$false),
    @('view-duplicate',($view+"`n"+$handlerSample),$false),
    @('view-wrong-mask',($handlerSample -replace 'basepri=0','basepri=16'),$false),
    @('view-thread-allowed',($handlerSample -replace 'thread_denied=true','thread_denied=false'),$false),
    @('view-irq-allowed',($handlerSample -replace 'irq_denied=true','irq_denied=false'),$false),
    @('view-no-bounds',($handlerSample -replace 'bounds=5','bounds=0'),$false),
    @('view-no-borrow',($handlerSample -replace 'borrowed=true','borrowed=false'),$false),
    @('view-not-released',($handlerSample -replace 'released=true','released=false'),$false)
)
foreach($case in $handlerCases){
    $actual=Test-SvcHandlerOutput $case[1]
    $rows += [ordered]@{name=$case[0];expected=$case[2];actual=$actual;passed=($actual -eq $case[2])}
    if($actual -ne $case[2]){throw "Unexpected handler verdict: $($case[0])"}
}
$local='TIMING_SVC_HANDLER_LOCAL cases=2000 phases=5 guards=true maxima=true native_asm=true source=test-io target_timing=false'
$hook='TIMING_HOOK_SOURCE trusted-test-io target_timing=false mpu=true span=10000-sequence-units'
$localSample=$local+"`n"+$hook
$localCases=@(
    @('handler-local-valid',$localSample,$true),
    @('handler-local-missing',$hook,$false),
    @('handler-local-duplicate',($local+"`n"+$localSample),$false),
    @('handler-local-unknown',($localSample+"`nTIMING_SVC_HANDLER_LOCAL forged"),$false),
    @('handler-local-wrong-count',($localSample -replace 'cases=2000','cases=1999'),$false),
    @('handler-local-wrong-phases',($localSample -replace 'phases=5','phases=4'),$false),
    @('handler-local-guard',($localSample -replace 'guards=true','guards=false'),$false),
    @('handler-local-maxima',($localSample -replace 'maxima=true','maxima=false'),$false),
    @('handler-local-physical',($localSample -replace 'target_timing=false','target_timing=true'),$false),
    @('handler-local-late',($hook+"`n"+$local),$false),
    @('handler-local-missing-hook',$local,$false),
    @('handler-local-duplicate-hook',($localSample+"`n"+$hook),$false)
)
foreach($case in $localCases){
    $actual=Test-SvcHandlerLocalOutput $case[1]
    $rows += [ordered]@{name=$case[0];expected=$case[2];actual=$actual;passed=($actual -eq $case[2])}
    if($actual -ne $case[2]){throw "Unexpected local handler verdict: $($case[0])"}
}
$invalidOptions=@(
    @{SvcEntryScratch=$true},
    @{Case=@('reference-app');SvcEntryScratch=$true;SvcEnvelope=$true;ClockMode='instruction'},
    @{Case=@('reference-app');SvcEntryScratch=$true;SvcEnvelope=$true;TimingHooks=$true;ClockMode='host'},
    @{Case=@('kernel');SvcEntryScratch=$true;SvcEnvelope=$true;TimingHooks=$true;ClockMode='instruction'},
    @{Case=@('reference-app');SvcEntryScratch=$true;SvcEnvelope=$true;TimingHooks=$true;ClockMode='instruction';ReferencePressure=$true}
)
$lse='TIMING_LSE_REFERENCE captures=129 windows=1 periods=1024 delta=2667520 irqs=131 basepri=16 wrap=true thread_denied=true svc_denied=true drain_rejected=true frozen_immutable=true source=test-io target_timing=false'
$lseCases=@(
    @('lse-valid',$lse,$true),
    @('lse-missing','',$false),
    @('lse-duplicate',($lse+"`n"+$lse),$false),
    @('lse-forged',($lse+"`nTIMING_LSE_REFERENCE forged"),$false)
)
foreach($replacement in @('captures=129|captures=128','windows=1|windows=0','periods=1024|periods=1023',
    'delta=2667520|delta=0','irqs=131|irqs=129','basepri=16|basepri=0','wrap=true|wrap=false',
    'thread_denied=true|thread_denied=false','svc_denied=true|svc_denied=false',
    'drain_rejected=true|drain_rejected=false','frozen_immutable=true|frozen_immutable=false',
    'source=test-io|source=hardware','target_timing=false|target_timing=true')){
    $parts=$replacement.Split('|')
    $lseCases+=,@(('lse-'+$parts[0]),$lse.Replace($parts[0],$parts[1]),$false)
}
foreach($case in $lseCases){
    $actual=Test-LseReferenceOutput $case[1]
    $rows += [ordered]@{name=$case[0];expected=$case[2];actual=$actual;passed=($actual -eq $case[2])}
    if($actual -ne $case[2]){throw "Unexpected LSE verdict: $($case[0])"}
}
foreach($options in $invalidOptions){
    $rejected=$false
    try { & (Join-Path $root 'scripts/test/run_qemu_mpu.ps1') @options }
    catch { $rejected=$true }
    if(-not $rejected){throw 'Scratch selectors reached execution without required admission'}
    $rows += [ordered]@{name='scratch-invalid-options';expected=$true;actual=$rejected;passed=$rejected}
}
$unknownRejected=$false
try {
    & (Join-Path $root 'scripts/test/run_qemu_mpu.ps1') -Case reference-app -TimingHooks -SvcEnvelope -ClockMode instruction -Profile release
} catch {$unknownRejected=$true}
if(-not $unknownRejected){throw 'Unbound profile option reached SvcEnvelope execution'}
$rows += [ordered]@{name='envelope-unbound-profile';expected=$true;actual=$unknownRejected;passed=$unknownRejected}
$tokens=$null;$errors=$null
$null=[Management.Automation.Language.Parser]::ParseFile((Join-Path $root 'scripts/test/run_qemu_mpu.ps1'),[ref]$tokens,[ref]$errors)
if($errors.Count){throw 'QEMU runner parse failed'}
$inputs=@{}
$deferred='TIMING_SVC_DEFERRED maximum=400 pending=0 frozen=true paired=true immutable=true complete_exception=false source=test-io target_timing=false'
$deferredSample=$deferred+"`n"+$sample
foreach($case in @(
    @('deferred-valid',$deferredSample,$true),
    @('deferred-missing',$sample,$false),
    @('deferred-duplicate',($deferred+"`n"+$deferredSample),$false),
    @('deferred-malformed',($deferredSample+"`nTIMING_SVC_DEFERRED forged"),$false),
    @('deferred-zero',($deferredSample -replace 'maximum=400','maximum=0'),$false),
    @('deferred-outside-envelope',($deferredSample -replace 'maximum=400','maximum=421'),$false),
    @('deferred-overflow',($deferredSample -replace 'maximum=400','maximum=4294967296'),$false),
    @('deferred-pending',($deferredSample -replace 'pending=0 frozen','pending=1 frozen'),$false),
    @('deferred-unpaired',($deferredSample -replace 'paired=true','paired=false'),$false),
    @('deferred-false-complete',($deferredSample -replace 'complete_exception=false','complete_exception=true'),$false),
    @('deferred-late',($sample+"`n"+$deferred),$false)
)){
    $actual=Test-SvcDeferredOutput $case[1]
    $rows += [ordered]@{name=$case[0];expected=$case[2];actual=$actual;passed=($actual -eq $case[2])}
    if($actual -ne $case[2]){throw "Unexpected deferred verdict: $($case[0])"}
}
$nested='TIMING_SVC_NESTED_LOCAL cases=15 wrappers=4 context=svc context_denied=true state_preserved=true source=test-io target_timing=false'
foreach($case in @(
    @('nested-valid',$nested,$true),
    @('nested-missing','',$false),
    @('nested-duplicate',($nested+"`n"+$nested),$false),
    @('nested-malformed',($nested+"`nTIMING_SVC_NESTED_LOCAL forged"),$false),
    @('nested-missing-cases',($nested -replace 'cases=15','cases=14'),$false),
    @('nested-missing-wrapper',($nested -replace 'wrappers=4','wrappers=3'),$false),
    @('nested-wrong-context',($nested -replace 'context=svc','context=thread'),$false),
    @('nested-context-unchecked',($nested -replace 'context_denied=true','context_denied=false'),$false),
    @('nested-state-changed',($nested -replace 'state_preserved=true','state_preserved=false'),$false),
    @('nested-physical-claim',($nested -replace 'target_timing=false','target_timing=true'),$false),
    @('nested-wrong-source',($nested -replace 'source=test-io','source=hardware'),$false),
    @('nested-failure',($nested+"`nFAIL protocol"),$false)
)){
    $actual=Test-SvcNestedOutput $case[1]
    $rows += [ordered]@{name=$case[0];expected=$case[2];actual=$actual;passed=($actual -eq $case[2])}
    if($actual -ne $case[2]){throw "Unexpected nested verdict: $($case[0])"}
}
foreach($name in @('scripts/lib/svc_envelope_output.ps1','scripts/test/run_svc_envelope_output_tests.ps1','scripts/test/run_qemu_mpu.ps1')){
    $inputs[$name]=(Get-FileHash -LiteralPath (Join-Path $root $name) -Algorithm SHA256).Hash
}
$result=[ordered]@{passed=$true;checks=$rows.Count;cases=$rows;inputs=$inputs;hardware_access=$false}
$json=$result|ConvertTo-Json -Depth 8
[IO.File]::WriteAllText((Join-Path $run 'result.json'),$json,[Text.UTF8Encoding]::new($false))
Write-Output "PASS SVC envelope output checks=$($rows.Count) result=$run"
