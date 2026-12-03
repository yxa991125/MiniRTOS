. (Join-Path $PSScriptRoot 'app_serial.ps1')

function New-BridgeProtocol {
    [pscustomobject]@{Pending=[Collections.Generic.Queue[object]]::new();NextId=[long]1;LastNowMs=[long]0;
        Sent=[long]0;Completed=[long]0;ExpectedRejections=[long]0;Poisoned=$false;Reason=$null;LastSequence=$null}
}
function Stop-BridgeProtocol {
    param($State,[string]$Reason)
    $State.Poisoned=$true;$State.Reason=$Reason
    throw "BRIDGE_PROTOCOL: $Reason"
}
function Assert-BridgeProtocolTime {
    param($State,[long]$NowMs)
    if ($State.Poisoned) { throw "BRIDGE_PROTOCOL: Session is poisoned: $($State.Reason)" }
    if ($NowMs -lt $State.LastNowMs) { Stop-BridgeProtocol $State 'Host clock moved backwards' }
    $State.LastNowMs=$NowMs
    if ($State.Pending.Count -gt 0 -and $NowMs -ge $State.Pending.Peek().DeadlineMs) {
        $State.Pending.Peek().Status='timeout'
        Stop-BridgeProtocol $State 'Reply deadline reached; command outcome is unknown, do not replay'
    }
}
function Add-BridgeProtocolCommand {
    param($State,[string]$Command,[ValidateSet('command','rx')][string]$Origin='command',
        [long]$NowMs,[ValidateRange(1,2147483647)][int]$TimeoutMs,[string]$ExpectedReply='OK')
    Assert-BridgeProtocolTime $State $NowMs
    if (!$Command.StartsWith('CNC ') -or $Command.Length -gt 192 -or $Command -cmatch '[^\x20-\x7e]') {
        Stop-BridgeProtocol $State 'Invalid command framing/length'
    }
    $allowed=($ExpectedReply -ceq 'OK')
    if($Origin -ceq 'command') {
        $load=$Command.StartsWith('CNC LOAD LINE ')
        $allowed=$allowed -or ($ExpectedReply -ceq 'ERR job_full' -and $load -and $Command.Length -le 134) -or
            ($ExpectedReply -ceq 'ERR line_too_long' -and $load -and $Command.Length -gt 134) -or
            ($ExpectedReply -ceq 'ERR not_loading' -and ($load -or $Command -ceq 'CNC LOAD END')) -or
            ($ExpectedReply -ceq 'ERR no_job' -and @('CNC START','CNC START NORESET') -ccontains $Command)
    }
    if(!$allowed){Stop-BridgeProtocol $State 'Invalid expected business rejection for command/origin'}
    if ($State.Pending.Count -ge 64) { Stop-BridgeProtocol $State 'Host outstanding reply budget exhausted before write' }
    if ($State.NextId -eq [long]::MaxValue -or $NowMs -gt [long]::MaxValue-$TimeoutMs) {
        Stop-BridgeProtocol $State 'Host token/deadline overflow'
    }
    $token=[pscustomobject]@{Id=$State.NextId;Command=$Command;Origin=$Origin;
        Kind=$(if($Command -ceq 'CNC STAT'){'snapshot'}else{'ack'});Status='pending';Reply=$null;
        Lines=[Collections.Generic.List[string]]::new();Snapshot=$null;DeadlineMs=($NowMs+$TimeoutMs);ExpectedReply=$ExpectedReply}
    $State.Pending.Enqueue($token);$State.NextId++;$State.Sent++
    return $token
}
function Convert-BridgeSnapshot {
    param([string[]]$Lines,[ValidateSet('numeric','boolean')][string]$LoadingForm='numeric',[switch]$AllowUart)
    if ($Lines.Count -ne 3) { throw 'Snapshot requires exactly three lines' }
    $keys=@(@('state','machine','loading','runtime','link'),@('lines','sent','acked','inflight','inflight_lines'),@('errors','last_error','last_resp_len'))
    $result=[ordered]@{}
    for($i=0;$i -lt 3;$i++) {
        $parts=$Lines[$i].Split(' ')
        if($parts.Count -ne $keys[$i].Count+1 -or $parts[0] -cne 'CNC'){throw 'Malformed snapshot field count'}
        for($j=0;$j -lt $keys[$i].Count;$j++) {
            $pair=$parts[$j+1].Split('=',2)
            if($pair.Count -ne 2 -or $pair[0] -cne $keys[$i][$j] -or !$pair[1]){throw 'Malformed snapshot field order'}
            if($i -gt 0) {
                $n=[uint32]0
                if($pair[1] -cnotmatch '^(0|[1-9][0-9]*)$' -or ![uint32]::TryParse($pair[1],[ref]$n)){throw 'Invalid snapshot number'}
                $result[$pair[0]]=$n
            } else {$result[$pair[0]]=$pair[1]}
        }
    }
    if(@('disconnected','idle','await_banner','streaming','hold','aborting','completed','faulted') -cnotcontains $result.state -or
        @('unknown','idle','run','hold','queue','alarm','check','door','home','sleep') -cnotcontains $result.machine -or
        $(if($LoadingForm -eq 'boolean'){@('false','true')}else{@('0','1')}) -cnotcontains $result.loading -or
        $result.runtime -cne 'online' -or $(if($AllowUart){@('bridge','uart')}else{@('bridge')}) -cnotcontains $result.link) {
        throw 'Unexpected protected snapshot state/transport'
    }
    return $result
}
function Receive-BridgeProtocolLine {
    param($State,[AllowEmptyString()][string]$Line,[long]$NowMs)
    Assert-BridgeProtocolTime $State $NowMs
    try {$Line=Convert-AppSerialLine -Line $Line -Mode protected-app}
    catch {Stop-BridgeProtocol $State 'Invalid raw line'}
    if (!$Line) { return [pscustomobject]@{Kind='background';Token=$null} }
    if ($Line -cmatch '^fault:') { Stop-BridgeProtocol $State 'Firmware fault output' }
    if ($Line -cmatch '^CNCOUT (LINE|RT) (0|[1-9][0-9]*) (.+)$') {
        $kind=$Matches[1];$sequence=[uint32]0;$text=$Matches[3]
        if(![uint32]::TryParse($Matches[2],[ref]$sequence) -or ($kind -ceq 'RT' -and $text -cnotmatch '^[0-9A-F]{2}$')) {
            Stop-BridgeProtocol $State 'Invalid CNCOUT payload/sequence'
        }
        if($null -ne $State.LastSequence -and $sequence -ne (([uint64]$State.LastSequence+1)-band [uint64]4294967295)) {
            Stop-BridgeProtocol $State 'Duplicate or discontinuous CNCOUT sequence'
        }
        $State.LastSequence=$sequence
        return [pscustomobject]@{Kind='output';Token=$null}
    }
    if($Line -cmatch '^(health:|health_sample:|health_task |health_fault:|health_uart |diag:)') {
        return [pscustomobject]@{Kind='background';Token=$null}
    }
    $isReply=($Line -ceq 'OK' -or $Line.StartsWith('ERR ') -or $Line.StartsWith('CNC '))
    if(!$isReply) {
        if($State.Sent -gt 0 -or $Line.StartsWith('CNCOUT')) {Stop-BridgeProtocol $State 'Unexpected protocol line or reset after activity'}
        return [pscustomobject]@{Kind='background';Token=$null}
    }
    if($State.Pending.Count -eq 0){Stop-BridgeProtocol $State 'Unsolicited/stale command reply'}
    $token=$State.Pending.Peek()
    if($Line.StartsWith('ERR ')) {
        if($Line -ceq $token.ExpectedReply) {
            $token.Status='expected-rejection';$token.Reply=$Line
            [void]$State.Pending.Dequeue();$State.Completed++;$State.ExpectedRejections++
            return [pscustomobject]@{Kind='reply';Token=$token}
        }
        $token.Reply=$Line;$token.Status=if($Line -ceq 'ERR outcome_unknown'){'outcome_unknown'}else{'rejected'}
        Stop-BridgeProtocol $State "$($token.Status) for token $($token.Id); do not replay"
    }
    if($token.Kind -eq 'ack') {
        if($Line -cne 'OK' -or $token.ExpectedReply -cne 'OK'){Stop-BridgeProtocol $State 'Unexpected success/non-ACK for command expectation'}
    } else {
        $prefix=@('CNC state=','CNC lines=','CNC errors=')[$token.Lines.Count]
        if(!$Line.StartsWith($prefix)){Stop-BridgeProtocol $State 'Out-of-order/incomplete snapshot'}
        $token.Lines.Add($Line)
        if($token.Lines.Count -lt 3){return [pscustomobject]@{Kind='snapshot-part';Token=$token}}
        try {$token.Snapshot=Convert-BridgeSnapshot -Lines @($token.Lines)}
        catch {Stop-BridgeProtocol $State 'Malformed snapshot'}
    }
    $token.Status='ok';$token.Reply=$Line;[void]$State.Pending.Dequeue();$State.Completed++
    return [pscustomobject]@{Kind='reply';Token=$token}
}
