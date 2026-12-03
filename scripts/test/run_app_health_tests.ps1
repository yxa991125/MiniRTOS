Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
$root=(Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
. "$root/scripts/lib/app_health.ps1"
$run=Join-Path $root ('runs/app-health-tests/'+(Get-Date -Format 'yyyyMMdd-HHmmss')+'-'+[guid]::NewGuid().ToString('N').Substring(0,6))
[void][IO.Directory]::CreateDirectory($run)
$checks=[Collections.Generic.List[object]]::new();$completed=$false
function Require($Value,[string]$Message){if(!$Value){throw $Message}}
function Check([string]$Name,[scriptblock]$Body){
    try{& $Body;$checks.Add([ordered]@{name=$Name;passed=$true});Write-Host "PASS $Name"}
    catch{$checks.Add([ordered]@{name=$Name;passed=$false;error=$_.Exception.Message});throw}
}
function Reject([scriptblock]$Body){
    $rejected=$false
    try{& $Body}catch{Require ($_.Exception.Message -match 'APP_HEALTH:|snapshot') "Wrong rejection: $_";$rejected=$true}
    Require $rejected 'Invalid observation accepted'
}
$header='STAT uptime=15000ms reset=software wd=true feeds=60 live=6 hb=5 stale=0 stack_warn=0 rx=100 tx=200 rxov=0 txov=0 rxerr=0 txerr=0 txrec=0 rx_pending=0 tx_pending=0 line_drop=0 cmd_drop=0 queue=0'
$periodic='health: uptime=15000ms reset=software wd=true feeds=60 live=6 hb=5 stale=0 stack_warn=0 rx=100 tx=200 rxov=0 txov=0 rxerr=0 txerr=0 txrec=0 line_drop=0 cmd_drop=0 queue=0'
$sample='health_sample: known=6 unknown=0 stale=0 oldest_age=4000ms steps=8 log_drop=0'
$cnc=@('CNC state=disconnected machine=unknown loading=false runtime=online link=uart',
    'CNC lines=0 sent=0 acked=0 inflight=0 inflight_lines=0','CNC errors=0 last_error=0 last_resp_len=0')
$tasks=@(
    'TASK pid=0 state=Ready prio=7/7 runtime=1 stack_used=40/128w stack_free_low=88w hb=false age=15000 timeout=0 stale=false warn=false',
    'TASK pid=3 state=Running prio=1/1 runtime=1 stack_used=116/1016w stack_free_low=900w hb=true age=0 timeout=1000 stale=false warn=false',
    'TASK pid=5 state=Blocked prio=2/2 runtime=1 stack_used=104/504w stack_free_low=400w hb=true age=100 timeout=1000 stale=false warn=false',
    'TASK pid=2 state=Sleeping prio=3/3 runtime=1 stack_used=104/504w stack_free_low=400w hb=true age=1000 timeout=1000 stale=false warn=false',
    'TASK pid=1 state=Sleeping prio=4/4 runtime=1 stack_used=216/1016w stack_free_low=800w hb=true age=10 timeout=1000 stale=false warn=false',
    'TASK pid=4 state=Blocked prio=5/5 runtime=1 stack_used=240/2040w stack_free_low=1800w hb=true age=20 timeout=1000 stale=false warn=false')
function Feed-Frame($Session,[string]$Header=$header,[long]$Now=1,[long]$Start=0) {
    Start-AppHealthStat $Session $Start 100
    [void](Receive-AppHealthLine $Session $Header $Now)
    foreach($line in $cnc){[void](Receive-AppHealthLine $Session $line $Now)}
    foreach($line in $tasks){[void](Receive-AppHealthLine $Session $line $Now)}
}
try {
    Check 'canonical-full-header-and-periodic' {
        Require ((Convert-AppHealthHeader $header).live -eq 6) 'Header count'
        Require ((Convert-AppHealthHeader $periodic -Periodic).wd) 'Periodic watchdog'
    }
    $firstBadHeader='STAT uptime=01ms'+$header.Substring('STAT uptime=15000ms'.Length)
    $badHeaders=@($firstBadHeader,
        $header.Replace('feeds=60','feeds=4294967296'),$header.Replace('wd=true','wd=True'),
        $header.Replace('line_drop=0','line_drop=unknown'),$header.Replace('reset=software','reset=unknown'),
        $header.Replace('live=6','live=5'),$header.Replace('hb=5','hb=4'),$header.Replace('stale=0','stale=1'),
        $header.Replace('stack_warn=0','stack_warn=1'),$header.Replace('rxerr=0','rxerr=1'),
        $header.Replace('txrec=0','txrec=1'),$header.Replace('queue=0','queue=0 extra=0'),$header.Replace(' rx=','  rx='),
        $header.Replace(' rx=100 tx=200',' tx=200 rx=100'),$header.TrimEnd('0'),$header.Replace('15000ms','15000'))
    Require ($badHeaders.Count -eq 16) 'Header mutation cases accidentally collapsed'
    foreach($bad in $badHeaders) {
        Check "reject-header-$($checks.Count)" {Reject {Convert-AppHealthHeader $bad}}
    }
    Check 'task-roles-do-not-assume-pid-order' {
        $roles=@($tasks|ForEach-Object {Convert-AppHealthTask $_})
        Require ($roles[1].role -eq 'command' -and $roles[1].pid -eq 3 -and $roles[5].role -eq 'sender' -and $roles[5].pid -eq 4) 'Hardcoded slots'
    }
    foreach($bad in @($tasks[1].Replace('pid=3','pid=8'),$tasks[1].Replace('Running','unknown'),
        $tasks[1].Replace('prio=1/1','prio=1/2'),$tasks[1].Replace('116/1016w','116/1024w'),
        $tasks[1].Replace('900w','901w'),$tasks[1].Replace('hb=true','hb=false'),$tasks[1].Replace('timeout=1000','timeout=999'),
        $tasks[1].Replace('age=0','age=1001'),$tasks[1].Replace('stale=false','stale=true'),$tasks[1].Replace('warn=false','warn=true'),
        $tasks[1].Replace('116/1016w','952/1016w').Replace('900w','64w'),$tasks[0].Replace('hb=false','hb=true'),
        $tasks[0].Replace('prio=7/7','prio=6/6'),$tasks[0].Replace('128w','129w'))) {
        Check "reject-task-$($checks.Count)" {Reject {Convert-AppHealthTask $bad}}
    }
    Check 'header-not-completion-and-all-six-required' {
        $s=New-AppHealthSession;Start-AppHealthStat $s 0 100
        [void](Receive-AppHealthLine $s $header 1)
        foreach($line in $cnc+$tasks[0..4]){[void](Receive-AppHealthLine $s $line 2)}
        Require ($s.Frames -eq 0 -and $s.Pending.Tasks.Count -eq 5) 'Premature completion'
        Require ((Receive-AppHealthLine $s $tasks[5] 3) -eq 'stat-complete' -and $s.Frames -eq 1 -and !$s.Pending) 'Missing completion'
    }
    Check 'interleaved-healthy-records-do-not-complete-stat' {
        $s=New-AppHealthSession;Start-AppHealthStat $s 0 100
        [void](Receive-AppHealthLine $s $header 1)
        [void](Receive-AppHealthLine $s $periodic 2);[void](Receive-AppHealthLine $s $sample 3)
        Require ($s.Frames -eq 0 -and $s.Periodic -eq 1 -and $s.Samples -eq 1) 'Background ownership'
    }
    Check 'deadline-minus-one-completes' {$s=New-AppHealthSession;Feed-Frame $s -Now 99;Require ($s.Frames -eq 1) 'No frame'}
    foreach($at in @(100,101)) {
        Check "deadline-$at-rejects" {Reject {$s=New-AppHealthSession;Start-AppHealthStat $s 0 100;Receive-AppHealthLine $s $header $at}}
    }
    Check 'missing-tail-deadline-even-with-background' {Reject {$s=New-AppHealthSession;Start-AppHealthStat $s 0 100;Receive-AppHealthLine $s $periodic 100}}
    foreach($line in @($header,$cnc[0],$tasks[0],'TASK pid=1 unavailable','fault: fatal','boot ok (F411)','ERR outcome_unknown','nonsense')) {
        Check "unsolicited-or-error-$($checks.Count)" {Reject {Receive-AppHealthLine (New-AppHealthSession) $line 1}}
    }
    Check 'duplicate-pid-rejected' {Reject {
        $s=New-AppHealthSession;Start-AppHealthStat $s 0 100;[void](Receive-AppHealthLine $s $header 1)
        foreach($line in $cnc){[void](Receive-AppHealthLine $s $line 1)}
        [void](Receive-AppHealthLine $s $tasks[1] 1);Receive-AppHealthLine $s $tasks[2].Replace('pid=5','pid=3') 1
    }}
    Check 'duplicate-role-rejected' {Reject {
        $s=New-AppHealthSession;Start-AppHealthStat $s 0 100;[void](Receive-AppHealthLine $s $header 1)
        foreach($line in $cnc){[void](Receive-AppHealthLine $s $line 1)}
        [void](Receive-AppHealthLine $s $tasks[1] 1);Receive-AppHealthLine $s $tasks[1].Replace('pid=3','pid=7') 1
    }}
    foreach($bad in @($sample.Replace('known=6','known=5'),$sample.Replace('unknown=0','unknown=1'),$sample.Replace('stale=0','stale=1'),
        $sample.Replace('4000ms','10001ms'),$sample.Replace('steps=8','steps=9'),$sample.Replace('log_drop=0','log_drop=1'))) {
        Check "reject-sample-$($checks.Count)" {Reject {Receive-AppHealthLine (New-AppHealthSession) $bad 1}}
    }
    Check 'backwards-counter-or-reset-rejected' {
        foreach($bad in @($header.Replace('15000ms','14999ms'),$header.Replace('feeds=60','feeds=59'),$header.Replace('software','iwdg'))) {
            Reject {$s=New-AppHealthSession;Feed-Frame $s;Start-AppHealthStat $s 3 100;Receive-AppHealthLine $s $bad 4}
        }
    }
    Check 'backwards-host-clock-rejected' {Reject {$s=New-AppHealthSession;Receive-AppHealthLine $s $periodic 2;Receive-AppHealthLine $s $periodic 1}}
    Check 'u32-counters-can-wrap-with-forward-delta' {
        $before=Convert-AppHealthHeader $header.Replace('15000ms','4294967290ms').Replace('feeds=60','feeds=4294967290')
        $after=Convert-AppHealthHeader $header.Replace('15000ms','5ms').Replace('feeds=60','feeds=5')
        Assert-AppHealthForward $before $after @('uptime','feeds','rx','tx')
    }
    Check 'cached-watermark-increase-rejected' {Reject {
        $s=New-AppHealthSession;Feed-Frame $s;Start-AppHealthStat $s 3 100
        [void](Receive-AppHealthLine $s $header 4)
        foreach($line in $cnc){[void](Receive-AppHealthLine $s $line 4)}
        Receive-AppHealthLine $s $tasks[1].Replace('116/1016w','115/1016w').Replace('900w','901w') 4
    }}
    Check 'changed-role-pid-rejected' {Reject {
        $s=New-AppHealthSession;Feed-Frame $s;Start-AppHealthStat $s 3 100
        [void](Receive-AppHealthLine $s $header 4)
        foreach($line in $cnc){[void](Receive-AppHealthLine $s $line 4)}
        Receive-AppHealthLine $s $tasks[1].Replace('pid=3','pid=7') 4
    }}
    Check 'no-basic-reply-can-complete-stat' {Reject {$s=New-AppHealthSession;Start-AppHealthStat $s 0 100;Receive-AppHealthLine $s 'OK' 1}}
    Check 'no-reuse-after-poison' {Reject {$s=New-AppHealthSession;try{Receive-AppHealthLine $s 'ERR unknown' 1}catch{};Receive-AppHealthLine $s $periodic 2}}
    Check 'numeric-versus-boolean-cnc-forms' {
        $v=Convert-BridgeSnapshot $cnc -LoadingForm boolean -AllowUart
        Require ($v.loading -ceq 'false' -and $v.link -ceq 'uart') 'Bad report parser'
        Reject {Convert-BridgeSnapshot $cnc}
        Reject {Convert-BridgeSnapshot @($cnc[0].Replace('loading=false','loading=0'),$cnc[1],$cnc[2]) -LoadingForm boolean -AllowUart}
    }
    Check 'complete-observation-needs-coverage-and-progress' {
        $s=New-AppHealthSession;Feed-Frame $s
        [void](Receive-AppHealthLine $s $periodic 2);[void](Receive-AppHealthLine $s $sample 3)
        Reject {Complete-AppHealthSession $s 15000 15000}
        Feed-Frame $s -Header $header.Replace('15000ms','30000ms').Replace('feeds=60','feeds=120') -Now 15001 -Start 15000
        [void](Receive-AppHealthLine $s $periodic.Replace('15000ms','30000ms').Replace('feeds=60','feeds=120') 15002)
        [void](Receive-AppHealthLine $s $sample 15003)
        Complete-AppHealthSession $s 30000 15000
        Require ($s.Roles.command -eq 3 -and $s.MinFree.command -eq 900) 'Resource observation missing'
        Reject {Complete-AppHealthSession $s 30001 60000}
    }
    Check 'feed-freeze-is-not-watchdog-progress' {Reject {
        $s=New-AppHealthSession;Feed-Frame $s
        [void](Receive-AppHealthLine $s $periodic 2);[void](Receive-AppHealthLine $s $sample 3)
        Feed-Frame $s -Header $header.Replace('15000ms','30000ms') -Now 15001 -Start 15000
        [void](Receive-AppHealthLine $s $periodic.Replace('15000ms','30000ms') 15002);[void](Receive-AppHealthLine $s $sample 15003)
        Complete-AppHealthSession $s 30000 15000
    }}
    $refHeader=$header.Replace('live=6 hb=5','live=5 hb=4')
    $refPeriodic=$periodic.Replace('live=6 hb=5','live=5 hb=4')
    $refSample=$sample.Replace('known=6','known=5')
    function Feed-ReferenceFrame($Session,[string]$Header=$refHeader,[long]$Now=1,[long]$Start=0) {
        Start-AppHealthStat $Session $Start 100
        [void](Receive-AppHealthLine $Session $Header $Now)
        foreach($line in $tasks[0..4]){[void](Receive-AppHealthLine $Session $line $Now)}
    }
    Check 'reference-four-worker-header-and-no-sender-task' {
        Require ((Convert-AppHealthHeader $refHeader -Mode protected-reference).hb -eq 4) 'Reference worker count'
        Require ((Convert-AppHealthHeader $refPeriodic -Mode protected-reference -Periodic).live -eq 5) 'Reference live count'
        Reject {Convert-AppHealthHeader $header -Mode protected-reference}
        Reject {Convert-AppHealthHeader $refHeader}
        Reject {Convert-AppHealthTask $tasks[5] -Mode protected-reference}
    }
    Check 'reference-completes-only-five-roles-without-CNC' {
        $s=New-AppHealthSession -Mode protected-reference
        Feed-ReferenceFrame $s
        Require ($s.Frames -eq 1 -and !$s.Pending -and $s.Roles.Count -eq 5 -and !$s.Roles.ContainsKey('sender')) 'Reference role completion'
        Require ($s.Roles.command -eq 3 -and $s.Roles.rx -eq 5) 'Reference assumed PID order'
    }
    Check 'reference-CNC-record-is-not-background' {Reject {
        $s=New-AppHealthSession -Mode protected-reference;Start-AppHealthStat $s 0 100
        [void](Receive-AppHealthLine $s $refHeader 1);Receive-AppHealthLine $s $cnc[0] 2
    }}
    Check 'reference-missing-last-task-cannot-complete' {Reject {
        $s=New-AppHealthSession -Mode protected-reference;Start-AppHealthStat $s 0 100
        [void](Receive-AppHealthLine $s $refHeader 1)
        foreach($line in $tasks[0..3]){[void](Receive-AppHealthLine $s $line 2)}
        Require ($s.Frames -eq 0 -and $s.Pending) 'Partial reference frame completed'
        Receive-AppHealthLine $s $refPeriodic 100
    }}
    foreach($kind in @('duplicate-pid','duplicate-role','sender','task-before-header','late-tail','extra-tail')) {
        Check "reference-reject-$kind" {Reject {
            $s=New-AppHealthSession -Mode protected-reference;Start-AppHealthStat $s 0 100
            if($kind -eq 'task-before-header'){Receive-AppHealthLine $s $tasks[0] 1;return}
            [void](Receive-AppHealthLine $s $refHeader 1)
            if($kind -eq 'sender'){Receive-AppHealthLine $s $tasks[5] 2;return}
            [void](Receive-AppHealthLine $s $tasks[1] 2)
            switch($kind) {
                'duplicate-pid' {Receive-AppHealthLine $s $tasks[2].Replace('pid=5','pid=3') 3}
                'duplicate-role' {Receive-AppHealthLine $s $tasks[1].Replace('pid=3','pid=7') 3}
                'late-tail' {foreach($line in $tasks[0,2,3]){[void](Receive-AppHealthLine $s $line 3)};Receive-AppHealthLine $s $tasks[4] 100}
                'extra-tail' {foreach($line in $tasks[0,2,3,4]){[void](Receive-AppHealthLine $s $line 3)};Receive-AppHealthLine $s $tasks[4] 4}
            }
        }}
    }
    Check 'reference-background-sample-count-is-five' {
        $s=New-AppHealthSession -Mode protected-reference
        [void](Receive-AppHealthLine $s $refSample 1)
        Require ($s.Samples -eq 1) 'Reference sample not accepted'
        Reject {Receive-AppHealthLine (New-AppHealthSession -Mode protected-reference) $sample 1}
    }
    Check 'reference-full-observation-needs-progress-and-preserves-watermarks' {
        $s=New-AppHealthSession -Mode protected-reference;Feed-ReferenceFrame $s
        [void](Receive-AppHealthLine $s $refPeriodic 2);[void](Receive-AppHealthLine $s $refSample 3)
        Reject {Complete-AppHealthSession $s 15000 15000}
        Feed-ReferenceFrame $s -Header $refHeader.Replace('15000ms','30000ms').Replace('feeds=60','feeds=120') -Now 15001 -Start 15000
        [void](Receive-AppHealthLine $s $refPeriodic.Replace('15000ms','30000ms').Replace('feeds=60','feeds=120') 15002)
        [void](Receive-AppHealthLine $s $refSample 15003)
        Complete-AppHealthSession $s 30000 15000
        Require ($s.MinFree.command -eq 900 -and $s.LastTasks.Count -eq 5) 'Reference resource samples lost'
    }
    Check 'reference-feed-freeze-still-fails' {Reject {
        $s=New-AppHealthSession -Mode protected-reference;Feed-ReferenceFrame $s
        [void](Receive-AppHealthLine $s $refPeriodic 2);[void](Receive-AppHealthLine $s $refSample 3)
        Feed-ReferenceFrame $s -Header $refHeader.Replace('15000ms','30000ms') -Now 15001 -Start 15000
        [void](Receive-AppHealthLine $s $refPeriodic.Replace('15000ms','30000ms') 15002);[void](Receive-AppHealthLine $s $refSample 15003)
        Complete-AppHealthSession $s 30000 15000
    }}
    foreach($mode in @('protected-app','protected-reference')) {
        $capacityHeader=if($mode -eq 'protected-reference'){$header.Replace('live=6','live=5').Replace('hb=5','hb=4')}else{$header}
        $capacityPeriodic=if($mode -eq 'protected-reference'){$periodic.Replace('live=6','live=5').Replace('hb=5','hb=4')}else{$periodic}
        Check "exact-native-capacity-$mode" {
            $full=$capacityHeader.Replace('rx_pending=0','rx_pending=256').Replace('tx_pending=0','tx_pending=1024').Replace('queue=0','queue=8')
            $record=Convert-AppHealthHeader $full -Mode $mode
            Require ($record.rx_pending -eq 256 -and $record.tx_pending -eq 1024 -and $record.queue -eq 8) 'Exact native capacity rejected'
            Require ((Convert-AppHealthHeader $capacityPeriodic.Replace('queue=0','queue=8') -Periodic -Mode $mode).queue -eq 8) 'Full periodic command queue rejected'
        }
        foreach($field in @('rx_pending','tx_pending','queue')) {
            $over=@{rx_pending=257;tx_pending=1025;queue=9}[$field]
            Check "reject-native-capacity-$mode-$field" {
                Reject {Convert-AppHealthHeader $capacityHeader.Replace("$field=0","$field=$over") -Mode $mode}
            }
        }
        Check "reject-periodic-command-capacity-$mode" {
            Reject {Convert-AppHealthHeader $capacityPeriodic.Replace('queue=0','queue=9') -Periodic -Mode $mode}
        }
    }
    $completed=$true
} finally {
    if(!$completed -and $Error.Count){$Error[0]|Out-String|Set-Content -LiteralPath "$run/failure.log" -Encoding UTF8}
    $files=@('scripts/lib/app_health.ps1','scripts/lib/bridge_protocol.ps1','scripts/lib/app_serial.ps1','scripts/test/run_app_health_tests.ps1',
        'src/command_output.rs','src/cnc_output.rs','src/command_worker.rs','src/health_worker.rs','src/protected_boot.rs',
        'src/task/domain.rs','src/task/scheduler.rs','src/task/health.rs','src/task/stack_sample.rs','src/timer/systick.rs',
        'src/reference_app.rs','src/reference_app_config.rs','src/reference_boot.rs')
    $hashes=@(foreach($path in $files){$dest=Join-Path $run ('source/'+$path);[void][IO.Directory]::CreateDirectory((Split-Path $dest));
        Copy-Item -LiteralPath (Join-Path $root $path) -Destination $dest;[ordered]@{path=$path;sha256=(Get-FileHash -LiteralPath (Join-Path $root $path)).Hash}})
    $hashes|ConvertTo-Json -Depth 5|Set-Content -LiteralPath "$run/source_hashes.json" -Encoding UTF8
    [ordered]@{completed=$completed;passed=@($checks|Where-Object passed).Count;failed=@($checks|Where-Object {!$_.passed}).Count;checks=@($checks);
        hardware_access=$false;firmware_executed=$false;fixture_kind='handwritten production-format transcripts, not real CPU executions'} |
        ConvertTo-Json -Depth 7|Set-Content -LiteralPath "$run/result.json" -Encoding UTF8
    Write-Host "Artifacts: $run"
}
