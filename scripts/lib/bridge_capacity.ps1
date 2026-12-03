function Assert-BridgeCapacity($Condition,[string]$Message) {
    if(!$Condition){throw "BRIDGE_CAPACITY: $Message"}
}
function Open-BridgeCapacityFixture([string]$Path,[ValidateSet('capacity','control')][string]$Purpose='capacity') {
    $lease=$null
    try {
        $path=(Resolve-Path -LiteralPath $Path).Path
        Assert-BridgeCapacity ((Get-Item -LiteralPath $path).Length -le 32768) 'Fixture exceeds bounded input size'
        $lease=[IO.File]::Open($path,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
        $reader=[IO.StreamReader]::new($lease,[Text.Encoding]::UTF8,$true,1024,$true)
        try {$data=$reader.ReadToEnd()|ConvertFrom-Json} finally {$reader.Dispose()}
        Assert-BridgeCapacity (($data.psobject.Properties|Measure-Object).Count -eq 4 -and
            @($data.psobject.Properties.Name|Where-Object {$_ -notin @('schema','case','total_bytes','lines')}).Count -eq 0) 'Invalid fixture fields'
        $cases=if($Purpose -eq 'control'){@('control')}else{@('lines','bytes')}
        Assert-BridgeCapacity (($data.schema -is [int] -or $data.schema -is [long]) -and $data.schema -eq 1 -and $cases -ccontains $data.case) 'Invalid fixture schema/case'
        Assert-BridgeCapacity (($data.total_bytes -is [int] -or $data.total_bytes -is [long]) -and $data.lines -is [array]) 'Invalid fixture field types'
        $seen=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal);$bytes=0
        foreach($line in $data.lines) {
            Assert-BridgeCapacity ($line -is [string] -and $line.Length -ge 1 -and $line.Length -le 120 -and
                $line -cnotmatch '[^\x20-\x7e]|[();]' -and $line -ceq $line.Trim().ToUpperInvariant() -and $seen.Add($line)) 'Invalid/duplicate/noncanonical payload'
            $bytes+=$line.Length
        }
        Assert-BridgeCapacity ($bytes -eq $data.total_bytes) 'Fixture byte count differs'
        if($Purpose -eq 'control') {
            Assert-BridgeCapacity ($data.lines.Count -eq 32 -and $bytes -eq 2048 -and @($data.lines|Where-Object {$_.Length -ne 64}).Count -eq 0) 'Control fixture must isolate one 65-byte inflight line'
        }elseif($data.case -ceq 'lines') {
            Assert-BridgeCapacity ($data.lines.Count -eq 128 -and $bytes -lt 8192) 'Fixture does not isolate line limit'
        } else {
            Assert-BridgeCapacity ($data.lines.Count -lt 128 -and $data.lines.Count -gt 0 -and $bytes -eq 8192) 'Fixture does not isolate byte limit'
        }
        return [pscustomobject]@{Path=$path;Lease=$lease;Case=$data.case;Lines=[string[]]$data.lines;Bytes=$bytes;Sha256=(Get-FileHash -LiteralPath $path).Hash}
    } catch {if($lease){$lease.Dispose()};throw}
}
function New-BridgeCapacityOutput([string[]]$Lines) {
    $queue=[Collections.Generic.Queue[string]]::new()
    foreach($line in $Lines){$queue.Enqueue($line)}
    [pscustomobject]@{Pending=$queue;Count=0;Bytes=0}
}
function Receive-BridgeCapacityOutput($State,[string]$Line) {
    Assert-BridgeCapacity ($State -and $State.Pending.Count -gt 0) 'Unexpected/extra output line'
    Assert-BridgeCapacity ($Line -ceq $State.Pending.Peek()) 'Missing/reordered/corrupt output payload'
    [void]$State.Pending.Dequeue();$State.Count++;$State.Bytes+=$Line.Length
}
function Assert-BridgeCapacitySnapshot($Plan,$Snapshot,[ValidateSet('loading','ended','completed')][string]$Phase) {
    Assert-BridgeCapacity ($Snapshot.lines -eq $Plan.Lines.Count -and $Snapshot.runtime -ceq 'online' -and
        $Snapshot.link -ceq 'bridge' -and $Snapshot.errors -eq 0 -and $Snapshot.last_error -eq 0 -and
        $Snapshot.inflight -eq 0 -and $Snapshot.inflight_lines -eq 0) 'Invalid capacity snapshot/resources'
    if($Phase -eq 'completed') {
        Assert-BridgeCapacity ($Snapshot.state -ceq 'completed' -and $Snapshot.machine -ceq 'idle' -and $Snapshot.loading -ceq '0' -and
            $Snapshot.sent -eq $Plan.Lines.Count -and $Snapshot.acked -eq $Plan.Lines.Count) 'Incomplete capacity job'
    } else {
        Assert-BridgeCapacity ($Snapshot.state -ceq 'idle' -and $Snapshot.loading -ceq $(if($Phase -eq 'loading'){'1'}else{'0'}) -and
            $Snapshot.sent -eq 0 -and $Snapshot.acked -eq 0) 'Load state/counters changed'
    }
}
