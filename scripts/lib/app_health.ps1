. (Join-Path $PSScriptRoot 'bridge_protocol.ps1')

function Assert-AppHealth($Condition, [string]$Message) {
    if (!$Condition) { throw "APP_HEALTH: $Message" }
}
function Convert-AppHealthNumber([string]$Value, [string]$Suffix='') {
    if ($Suffix) {
        Assert-AppHealth ($Value.EndsWith($Suffix)) 'Missing numeric unit'
        $Value=$Value.Substring(0,$Value.Length-$Suffix.Length)
    }
    $number=[uint32]0
    Assert-AppHealth ($Value -cmatch '^(0|[1-9][0-9]*)$' -and [uint32]::TryParse($Value,[ref]$number)) 'Invalid u32 field'
    return $number
}
function Convert-AppHealthBoolean([string]$Value) {
    Assert-AppHealth (@('true','false') -ccontains $Value) 'Invalid boolean field'
    return $Value -ceq 'true'
}
function Convert-AppHealthFields([string]$Line, [string]$Prefix, [string[]]$Keys) {
    $parts=$Line.Split(' ')
    Assert-AppHealth ($parts.Count -eq $Keys.Count+1 -and $parts[0] -ceq $Prefix) 'Invalid record prefix/field count'
    $record=[ordered]@{}
    for($i=0;$i -lt $Keys.Count;$i++) {
        $pair=$parts[$i+1].Split('=',2)
        Assert-AppHealth ($pair.Count -eq 2 -and $pair[0] -ceq $Keys[$i] -and $pair[1].Length -gt 0) 'Invalid field name/order/value'
        $record[$pair[0]]=$pair[1]
    }
    return $record
}
function Convert-AppHealthHeader([string]$Line, [switch]$Periodic,
    [ValidateSet('protected-app','protected-reference')][string]$Mode='protected-app') {
    $keys=@('uptime','reset','wd','feeds','live','hb','stale','stack_warn','rx','tx','rxov','txov','rxerr','txerr','txrec')
    $keys+=if($Periodic){@('line_drop','cmd_drop','queue')}else{@('rx_pending','tx_pending','line_drop','cmd_drop','queue')}
    $r=Convert-AppHealthFields $Line $(if($Periodic){'health:'}else{'STAT'}) $keys
    $r.uptime=Convert-AppHealthNumber $r.uptime 'ms'
    $r.wd=Convert-AppHealthBoolean $r.wd
    Assert-AppHealth (@('power_on','pin_reset','software','iwdg','wwdg','brownout','low_power') -ccontains $r.reset) 'Unknown reset reason'
    foreach($key in $keys | Where-Object {$_ -notin @('uptime','reset','wd')}) { $r[$key]=Convert-AppHealthNumber $r[$key] }
    $workers=if($Mode -eq 'protected-reference'){4}else{5}
    Assert-AppHealth ($r.wd -and $r.feeds -gt 0 -and $r.live -eq ($workers+1) -and $r.hb -eq $workers) 'Watchdog/liveness contract not established'
    foreach($key in @('stale','stack_warn','rxov','txov','rxerr','txerr','txrec','line_drop','cmd_drop')) {
        Assert-AppHealth ($r[$key] -eq 0) "Unhealthy counter: $key"
    }
    Assert-AppHealth ($r.queue -le 8) 'Command queue occupancy exceeds capacity'
    if(!$Periodic) {
        Assert-AppHealth ($r.rx_pending -le 256 -and $r.tx_pending -le 1024) 'UART occupancy exceeds native capacity'
    }
    return $r
}
function Convert-AppHealthTask([string]$Line,
    [ValidateSet('protected-app','protected-reference')][string]$Mode='protected-app') {
    $r=Convert-AppHealthFields $Line 'TASK' @('pid','state','prio','runtime','stack_used','stack_free_low','hb','age','timeout','stale','warn')
    foreach($key in @('pid','runtime','age','timeout')) { $r[$key]=Convert-AppHealthNumber $r[$key] }
    Assert-AppHealth ($r.pid -lt 8 -and @('Ready','Running','Blocked','Sleeping') -ccontains $r.state) 'Invalid task pid/state'
    $prio=$r.prio.Split('/')
    Assert-AppHealth ($prio.Count -eq 2) 'Invalid priority pair'
    $r.prio=Convert-AppHealthNumber $prio[0];$r['base_priority']=Convert-AppHealthNumber $prio[1]
    $stack=$r.stack_used.Split('/')
    Assert-AppHealth ($stack.Count -eq 2) 'Invalid stack pair'
    $r.stack_used=Convert-AppHealthNumber $stack[0];$r['stack_words']=Convert-AppHealthNumber $stack[1] 'w'
    $r.stack_free_low=Convert-AppHealthNumber $r.stack_free_low 'w'
    foreach($key in @('hb','stale','warn')) { $r[$key]=Convert-AppHealthBoolean $r[$key] }
    Assert-AppHealth ($r.stack_used -le $r.stack_words -and $r.stack_free_low -le $r.stack_words -and
        [uint64]$r.stack_used+$r.stack_free_low -eq $r.stack_words -and !$r.warn -and $r.stack_free_low -gt 64) 'Invalid/warning cached stack watermark'
    Assert-AppHealth (!$r.stale -and $r.prio -eq $r.base_priority) 'Stale heartbeat or changed priority'
    if($r.pid -eq 0) {
        $role='idle';$words=128
        Assert-AppHealth ($r.prio -eq 7 -and !$r.hb -and $r.timeout -eq 0) 'Idle contract mismatch'
    } else {
        $roles=@{1='command';2='rx';3='tx';4='health'}
        if($Mode -eq 'protected-app'){$roles[5]='sender'}
        Assert-AppHealth ($roles.ContainsKey([int]$r.prio)) 'Unexpected normal task priority'
        $role=$roles[[int]$r.prio];$words=@{command=1016;rx=504;tx=504;health=1016;sender=2040}[$role]
        Assert-AppHealth ($r.hb -and $r.timeout -eq 1000 -and $r.age -le $r.timeout) 'Task heartbeat contract mismatch'
    }
    Assert-AppHealth ($r.stack_words -eq $words) 'Frozen usable stack size mismatch'
    $r['role']=$role
    return $r
}
function New-AppHealthSession {
    param([ValidateSet('protected-app','protected-reference')][string]$Mode='protected-app')
    $roles=@('idle','command','rx','tx','health')
    if($Mode -eq 'protected-app'){$roles+=@('sender')}
    [pscustomobject]@{Mode=$Mode;ExpectedRoles=$roles;LastNow=[long]0;Pending=$null;Frames=[long]0;Periodic=[long]0;Samples=[long]0;
        FirstStat=$null;LastStat=$null;FirstHealth=$null;LastHealth=$null;Roles=@{};MinFree=@{};
        LastTasks=@{};Failure=$null;LastFrame=$null;Sample=$null}
}
function Assert-AppHealthTime($Session,[long]$NowMs) {
    Assert-AppHealth (!$Session.Failure) 'Observation already failed'
    Assert-AppHealth ($NowMs -ge 0 -and $NowMs -ge $Session.LastNow) 'Host clock moved backwards'
    $Session.LastNow=$NowMs
    if($Session.Pending) { Assert-AppHealth ($NowMs -lt $Session.Pending.Deadline) 'STAT deadline reached before complete reply' }
}
function Start-AppHealthStat($Session,[long]$NowMs,[int]$TimeoutMs) {
    Assert-AppHealthTime $Session $NowMs
    Assert-AppHealth (!$Session.Pending -and $TimeoutMs -gt 0 -and $NowMs -le [long]::MaxValue-$TimeoutMs) 'Invalid/overlapping STAT request'
    $Session.Pending=[pscustomobject]@{Header=$null;Cnc=[Collections.Generic.List[string]]::new();Snapshot=$null;Tasks=@{};Started=$NowMs;Deadline=$NowMs+$TimeoutMs}
}
function Assert-AppHealthForward($Before,$After,[string[]]$Counters) {
    if(!$Before){return}
    Assert-AppHealth ($Before.reset -ceq $After.reset) 'Reset reason changed during observation'
    foreach($key in $Counters) {
        $delta=([uint64]$After[$key]+[uint64]4294967296-[uint64]$Before[$key])-band [uint64]4294967295
        Assert-AppHealth ($delta -lt 2147483648) "Counter moved backwards/reset: $key"
    }
}
function Receive-AppHealthLine($Session,[AllowEmptyString()][string]$Line,[long]$NowMs) {
    try {
        Assert-AppHealthTime $Session $NowMs
        $Line=Convert-AppSerialLine $Line -Mode $Session.Mode
        if(!$Line){return 'background'}
        if($Line.StartsWith('health:')) {
            $h=Convert-AppHealthHeader $Line -Periodic -Mode $Session.Mode
            Assert-AppHealthForward $Session.LastHealth $h @('uptime','feeds','rx','tx')
            if(!$Session.FirstHealth){$Session.FirstHealth=$h}
            $Session.LastHealth=$h;$Session.Periodic++;return 'health'
        }
        if($Line.StartsWith('health_sample:')) {
            $r=Convert-AppHealthFields $Line 'health_sample:' @('known','unknown','stale','oldest_age','steps','log_drop')
            foreach($key in @('known','unknown','stale','steps','log_drop')){$r[$key]=Convert-AppHealthNumber $r[$key]}
            $r.oldest_age=Convert-AppHealthNumber $r.oldest_age 'ms'
            Assert-AppHealth ($r.known -eq $Session.ExpectedRoles.Count -and $r.unknown -eq 0 -and $r.stale -eq 0 -and $r.oldest_age -le 10000 -and $r.steps -eq 8 -and $r.log_drop -eq 0) 'Incomplete/stale/dropped stack samples'
            $Session.Sample=$r;$Session.Samples++;return 'sample'
        }
        if($Line.StartsWith('diag:') -or $Line.StartsWith('health_task ')){return 'diagnostic-unaccepted'}
        if($Line.StartsWith('STAT ')) {
            Assert-AppHealth ($Session.Pending -and !$Session.Pending.Header) 'Unsolicited/duplicate STAT header'
            $h=Convert-AppHealthHeader $Line -Mode $Session.Mode
            Assert-AppHealthForward $Session.LastStat $h @('uptime','feeds','rx','tx')
            $Session.Pending.Header=$h;return 'stat-part'
        }
        if($Line.StartsWith('CNC ')) {
            Assert-AppHealth ($Session.Mode -eq 'protected-app') 'CNC report in reference configuration'
            $p=$Session.Pending
            Assert-AppHealth ($p -and $p.Header -and !$p.Snapshot -and $p.Tasks.Count -eq 0) 'Unexpected CNC report'
            $prefix=@('CNC state=','CNC lines=','CNC errors=')[$p.Cnc.Count]
            Assert-AppHealth ($Line.StartsWith($prefix)) 'Out-of-order CNC report'
            $p.Cnc.Add($Line)
            if($p.Cnc.Count -eq 3) {
                $p.Snapshot=Convert-BridgeSnapshot -Lines @($p.Cnc) -LoadingForm boolean -AllowUart
                Assert-AppHealth ($p.Snapshot.errors -eq 0 -and $p.Snapshot.last_error -eq 0 -and
                    $p.Snapshot.acked -le $p.Snapshot.sent -and $p.Snapshot.sent -le $p.Snapshot.lines) 'Unhealthy/inconsistent CNC report'
            }
            return 'stat-part'
        }
        if($Line.StartsWith('TASK ')) {
            $p=$Session.Pending
            Assert-AppHealth ($p -and $p.Header -and ($Session.Mode -eq 'protected-reference' -or $p.Snapshot)) 'Unsolicited/out-of-order TASK'
            $t=Convert-AppHealthTask $Line -Mode $Session.Mode
            Assert-AppHealth (!$p.Tasks.ContainsKey($t.role)) 'Duplicate task role/PID'
            Assert-AppHealth (@($p.Tasks.Values | Where-Object {$_.pid -eq $t.pid}).Count -eq 0) 'Duplicate task PID'
            if($Session.Roles.ContainsKey($t.role)) {
                Assert-AppHealth ($Session.Roles[$t.role] -eq $t.pid) 'Task role/PID changed'
                Assert-AppHealth ($t.stack_free_low -le $Session.MinFree[$t.role]) 'Cached stack watermark increased'
                $delta=([uint64]$t.runtime+[uint64]4294967296-[uint64]$Session.LastTasks[$t.role].runtime)-band [uint64]4294967295
                Assert-AppHealth ($delta -lt 2147483648) 'Task runtime moved backwards'
            }
            $p.Tasks[$t.role]=$t
            if($p.Tasks.Count -ne $Session.ExpectedRoles.Count){return 'stat-part'}
            foreach($role in $Session.ExpectedRoles) {
                Assert-AppHealth ($p.Tasks.ContainsKey($role)) 'Missing normal task role'
                $row=$p.Tasks[$role];$Session.Roles[$role]=$row.pid;$Session.MinFree[$role]=$row.stack_free_low;$Session.LastTasks[$role]=$row
            }
            if(!$Session.FirstStat){$Session.FirstStat=$p.Header}
            $Session.LastStat=$p.Header;$Session.Frames++;$Session.LastFrame=$p;$Session.Pending=$null
            return 'stat-complete'
        }
        if($Line.StartsWith('ERR') -or $Line.StartsWith('fault:') -or $Line.Contains('boot ok') -or $Line.StartsWith('reset=')) {
            throw 'APP_HEALTH: Error/fault/reset during accepted observation'
        }
        Assert-AppHealth (!$Session.Pending -and @('PONG','OK','soak') -ccontains $Line) 'Unexpected line during accepted observation'
        return 'basic-reply'
    } catch { $Session.Failure=$_.Exception.Message;throw }
}
function Complete-AppHealthSession($Session,[long]$NowMs,[long]$MinimumMs) {
    Assert-AppHealthTime $Session $NowMs
    Assert-AppHealth (!$Session.Pending -and $NowMs -ge $MinimumMs -and $Session.Frames -ge 2 -and $Session.Periodic -ge 2 -and $Session.Samples -ge 2) 'Incomplete observation coverage'
    foreach($pair in @(@($Session.FirstStat,$Session.LastStat),@($Session.FirstHealth,$Session.LastHealth))) {
        foreach($key in @('uptime','feeds')) {
            $delta=([uint64]$pair[1][$key]+[uint64]4294967296-[uint64]$pair[0][$key])-band [uint64]4294967295
            Assert-AppHealth ($delta -gt 0 -and $delta -lt 2147483648) "No observed $key progress"
        }
    }
}
