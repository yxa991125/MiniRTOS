function New-BridgeControlPeer($Plan,[ValidateSet('hold-abort','grbl-error')][string]$Case) {
    [pscustomobject]@{Plan=$Plan;Case=$Case;Phase='job';MaxOutputs=1;Outputs=0;Held=[Collections.Generic.Queue[string]]::new();
        OkResponses=0;ErrorResponses=0;Cancelled=0;Controls=[Collections.Generic.List[string]]::new();ResetAt=$null;
        RecoveryOutputs=0;RecoveryResets=0;AbortIssued=$null;Snapshots=[ordered]@{};Accepted=$false}
}
function Receive-BridgeControlOutput($Peer,[string]$Line) {
    if($Peer.Phase -eq 'recovery') {
        Assert-BridgeCapacity ($Peer.RecoveryOutputs -eq 0 -and $Line -ceq '$I') 'Unexpected recovery payload'
        $Peer.RecoveryOutputs++;return
    }
    Assert-BridgeCapacity ($Peer.Phase -eq 'job' -and $Peer.Outputs -lt $Peer.MaxOutputs -and $Peer.Held.Count -eq 0 -and
        $Line -ceq $Peer.Plan.Lines[$Peer.Outputs]) 'Unexpected/extra/held control-job output'
    $Peer.Held.Enqueue($Line);$Peer.Outputs++
}
function Receive-BridgeControlRealtime($Peer,[string]$Hex,[long]$NowMs) {
    if($Hex -ceq '3F'){return}
    if($Peer.Phase -eq 'recovery') {
        Assert-BridgeCapacity ($Hex -ceq '18' -and $Peer.RecoveryResets -eq 0) 'Unexpected recovery realtime control'
        $Peer.RecoveryResets++;return
    }
    $expected=if($Peer.Case -eq 'hold-abort'){@('21','7E','21','18')}else{@('21','18')}
    Assert-BridgeCapacity ($Peer.Controls.Count -lt $expected.Count -and $Hex -ceq $expected[$Peer.Controls.Count]) 'Unexpected realtime control order'
    $Peer.Controls.Add($Hex)
    if($Hex -ceq '18'){
        Assert-BridgeCapacity ($null -ne $Peer.AbortIssued -and $NowMs -ge $Peer.AbortIssued -and $NowMs-$Peer.AbortIssued -lt 1000) 'Abort reset absent/late or fallback-bound exceeded'
        $Peer.ResetAt=$NowMs
    }
}
function Assert-BridgeControlSnapshot($Peer,$Snapshot,[ValidateSet('first','held','third','faulted','aborting','idle','recovery')][string]$Phase) {
    $errorCase=$Peer.Case -eq 'grbl-error'
    $errors=if($errorCase -and $Phase -ne 'first'){1}else{0}
    $last=if($errorCase -and $Phase -in @('faulted','aborting')){7}else{0}
    $lines=32
    $row=switch($Phase){
        first {@('streaming','unknown',1,0,1)}
        held {@('hold','unknown',1,1,0)}
        third {@('streaming','unknown',3,2,1)}
        faulted {@('faulted','unknown',1,1,0)}
        aborting {if($errorCase){@('aborting','hold',1,1,0)}else{@('aborting','hold',3,2,1)}}
        idle {@('idle','idle',0,0,0)}
        recovery {$lines=1;@('completed','idle',1,1,0)}
    }
    Assert-BridgeCapacity ($Snapshot.state -ceq $row[0] -and $Snapshot.machine -ceq $row[1] -and
        $Snapshot.lines -eq $lines -and $Snapshot.loading -ceq '0' -and $Snapshot.runtime -ceq 'online' -and $Snapshot.link -ceq 'bridge' -and
        $Snapshot.sent -eq $row[2] -and $Snapshot.acked -eq $row[3] -and $Snapshot.inflight_lines -eq $row[4] -and
        $Snapshot.inflight -eq 65*$row[4] -and $Snapshot.errors -eq $errors -and $Snapshot.last_error -eq $last) "Control snapshot mismatch: $Phase"
}
