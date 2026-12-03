if(!(Get-Variable -Scope Script -Name AppSerialLogWriters -ErrorAction SilentlyContinue)) {
    $script:AppSerialLogWriters=[Collections.Generic.Dictionary[string,IO.StreamWriter]]::new([StringComparer]::OrdinalIgnoreCase)
}
if(!(Get-Variable -Scope Script -Name AppSerialByteReaders -ErrorAction SilentlyContinue)) {
    $script:AppSerialByteReaders=[Collections.Generic.Dictionary[object,object]]::new()
}
function Open-AppSerialLog([string]$Path) {
    $key=[IO.Path]::GetFullPath($Path)
    if($script:AppSerialLogWriters.ContainsKey($key) -or $script:AppSerialLogWriters.Count -ge 4){throw 'APP_SERIAL_PROTOCOL: Duplicate/too many open log writers'}
    $stream=[IO.File]::Open($key,[IO.FileMode]::Append,[IO.FileAccess]::Write,[IO.FileShare]::Read)
    try {
        $writer=[IO.StreamWriter]::new($stream,[Text.UTF8Encoding]::new($false),4096,$false)
        $writer.AutoFlush=$true
        $script:AppSerialLogWriters.Add($key,$writer)
    } catch {$stream.Dispose();throw}
}
function Close-AppSerialLog([string]$Path) {
    if(!$Path){return}
    $key=[IO.Path]::GetFullPath($Path)
    if($script:AppSerialLogWriters.ContainsKey($key)) {
        try {$script:AppSerialLogWriters[$key].Dispose()} finally {[void]$script:AppSerialLogWriters.Remove($key)}
    }
}
function Convert-AppSerialLine {
    param([AllowNull()][AllowEmptyString()][string]$Line,
        [ValidateSet('app','protected-app','protected-reference')][string]$Mode='app',
        [ValidateSet('smoke','soak','bridge')][string]$Style='smoke')
    if ($null -eq $Line) { return $null }
    if ($Mode -in @('protected-app','protected-reference')) {
        $value = if ($Line.EndsWith("`r")) { $Line.Substring(0,$Line.Length-1) } else { $Line }
        if ($value -cmatch '[^\x20-\x7e]') { throw 'APP_SERIAL_PROTOCOL: Non-ASCII/control character in received line' }
        return $value
    }
    switch ($Style) {
        'smoke' { return $Line.TrimEnd("`r","`n") }
        'soak' { return ($Line -replace '[\u0000-\u0008\u000B\u000C\u000E-\u001F\u007F]','').Trim() }
        'bridge' { return ($Line -replace "`r|`n",'').Trim() }
    }
}

function New-AppSerialStartup {
    param([ValidateSet('protected-app','protected-reference')][string]$Mode='protected-app')
    [pscustomobject]@{Mode=$Mode;Closed=$false;ValidLines=0;QuarantinedLines=0;
        Challenge=$null;ChannelSynchronized=$false;QuarantinedTailBytes=0}
}

function Test-AppSerialBootBanner {
    param([AllowNull()][AllowEmptyString()][string]$Line,
        [ValidateSet('app','protected-app','protected-reference')][string]$Mode='app')
    if($Mode -in @('protected-app','protected-reference')) { return [String]::Equals($Line,'boot ok (F411)',[StringComparison]::Ordinal) }
    return $Line -like '*boot ok*'
}

function Read-AppSerialBeforeReset {
    param($Serial,[string]$Path)
    if(!$Path -or !$Serial.IsOpen -or $Serial.Encoding.CodePage -ne 28591) {
        throw 'APP_SERIAL_STARTUP: Pre-reset capture requires an open binary-preserving port and raw log'
    }
    $watch=[Diagnostics.Stopwatch]::StartNew()
    $total=0
    do {
        $pending=$Serial.BytesToRead
        if($pending -lt 0 -or $pending -gt 65536) { throw 'APP_SERIAL_STARTUP: Oversized pre-reset queue' }
        $tail=$Serial.ReadExisting()
        if($tail.Length -gt 65536-$total) { throw 'APP_SERIAL_STARTUP: Oversized pre-reset capture' }
        if($tail.Length -gt 0) {
            Add-AppSerialRecord -Path $Path -Endpoint app -Phase pre-reset-drain -Text $tail -Encoding iso-8859-1 `
                -Scope 'Old-epoch input before the requested reset; never a boot banner or command reply'
            $total+=$tail.Length
        }
        if($watch.ElapsedMilliseconds -ge 250) { break }
        Start-Sleep -Milliseconds 10
    } while($true)
    return $total
}

function Receive-AppSerialStartupLine {
    param($State,[AllowEmptyString()][string]$Line,[string]$Path)
    if($State.Closed){throw 'APP_SERIAL_STARTUP: Startup observation already closed'}
    try {$value=Convert-AppSerialLine -Line $Line -Mode $State.Mode}
    catch {
        if(!$_.Exception.Message.StartsWith('APP_SERIAL_PROTOCOL:')){throw}
        # Only pre-request startup data may be quarantined, never a reply.
        $State.QuarantinedLines++
        Add-AppSerialRecord -Path $Path -Endpoint app -Phase startup-quarantined -Text $Line -Encoding iso-8859-1
        return $null
    }
    $State.ValidLines++
    return $value
}

function Start-AppSerialAdmission {
    param($State,$Serial,[string]$Path)
    if($State.Closed){throw 'APP_SERIAL_STARTUP: Admission cannot be replayed'}
    $State.Closed=$true
    if($null -ne $Serial) {
        if(!$Serial.IsOpen -or $Serial.Encoding.CodePage -ne 28591 -or
           $Serial.BytesToRead -lt 0 -or $Serial.BytesToRead -gt 65536) {
            throw 'APP_SERIAL_STARTUP: Invalid or oversized startup tail'
        }
        # ReadLine retains an unterminated prefix on timeout. Preserve it before
        # creating the challenge; never drain or normalize bytes after the request.
        $tail=if($script:AppSerialByteReaders.ContainsKey($Serial)){Read-AppSerialByteTail $Serial $Path}else{$Serial.ReadExisting()}
        if($tail.Length -gt 65536){throw 'APP_SERIAL_STARTUP: Oversized startup tail'}
        if($tail.Length -gt 0) {
            if(!$Path){throw 'APP_SERIAL_STARTUP: Startup tail requires a raw log'}
            Add-AppSerialRecord -Path $Path -Endpoint app -Phase startup-tail -Text $tail -Encoding iso-8859-1 `
                -Scope 'Pre-request startup tail, including unterminated cached input; not a command reply or wire timing'
            $State.QuarantinedTailBytes=$tail.Length
        }
    }
    $State.Challenge='ECHO admit-'+[guid]::NewGuid().ToString('N')
    return $State.Challenge
}

function Add-AppSerialRecord {
    param([string]$Path,[string]$Endpoint,[string]$Phase,[AllowEmptyString()][string]$Text,[string]$Encoding,
        [string]$Scope='Completed decoded ReadLine or command write; not partial/wire capture',
        [long]$ByteOffset=-1,[int]$ByteCount=-1)
    if (!$Path) { return }
    $record=[ordered]@{at_utc=[datetime]::UtcNow.ToString('o');endpoint=$Endpoint;phase=$Phase;text=$Text;
        encoding=$Encoding;scope=$Scope}
    if($ByteOffset -ge 0 -or $ByteCount -ge 0) {
        if($Phase -cne 'rx-bytes' -or $Encoding -cne 'base64' -or $ByteOffset -lt 0 -or $ByteCount -le 0) { throw 'APP_SERIAL_BYTES: Invalid chunk metadata' }
        $record['offset']=$ByteOffset;$record['count']=$ByteCount
    }
    $record=$record | ConvertTo-Json -Compress
    $key=[IO.Path]::GetFullPath($Path)
    if($script:AppSerialLogWriters.ContainsKey($key)){$script:AppSerialLogWriters[$key].WriteLine($record)}
    else {Add-Content -LiteralPath $Path -Value $record -Encoding UTF8}
}

function Read-AppSerialLine {
    param($Serial,[string]$Path,[string]$Endpoint='app')
    if($script:AppSerialByteReaders.ContainsKey($Serial)) {
        $line=Read-AppSerialByteLine $Serial $Path
        Add-AppSerialRecord -Path $Path -Endpoint $Endpoint -Phase 'rx-line' -Text $line -Encoding $Serial.Encoding.WebName `
            -Scope 'Diagnostic line from preceding raw byte chunks; not SerialPort.ReadLine or wire timing'
    } else {
        $line=$Serial.ReadLine()
        Add-AppSerialRecord -Path $Path -Endpoint $Endpoint -Phase 'rx-line' -Text $line -Encoding $Serial.Encoding.WebName
    }
    return $line
}

function Open-AppSerialByteCapture($Serial,[string]$Path) {
    if(!$Path -or !$Serial.IsOpen -or $Serial.Encoding.CodePage -ne 28591 -or $Serial.ReadTimeout -ne 50 -or
       $script:AppSerialByteReaders.Count -ne 0 -or !$script:AppSerialLogWriters.ContainsKey([IO.Path]::GetFullPath($Path))) {
        throw 'APP_SERIAL_BYTES: Exclusive open pressure port and raw writer required'
    }
    if($null -eq ('CortexOSSerialByteBuffer' -as [type])) { Add-Type -Path (Join-Path $PSScriptRoot 'app_serial_bytes.cs') }
    $script:AppSerialByteReaders.Add($Serial,[pscustomobject]@{Buffer=[CortexOSSerialByteBuffer]::new();Offset=[long]0;Chunks=0;Path=[IO.Path]::GetFullPath($Path)})
}
function Read-AppSerialByteChunk($Serial,[string]$Path,[int]$Count=512) {
    $state=$script:AppSerialByteReaders[$Serial]
    if([IO.Path]::GetFullPath($Path) -cne $state.Path -or $state.Offset -ge 1048576) { throw 'APP_SERIAL_BYTES: Wrong log or capture byte limit' }
    $bytes=[byte[]]::new([Math]::Min($Count,[Math]::Min(512,1048576-$state.Offset)))
    $n=$Serial.Read($bytes,0,$bytes.Length)
    if($n -le 0 -or $n -gt $bytes.Length){throw 'APP_SERIAL_BYTES: Invalid completed read count'}
    Add-AppSerialRecord -Path $Path -Endpoint app -Phase rx-bytes -Text ([Convert]::ToBase64String($bytes,0,$n)) `
        -Encoding base64 -Scope 'Unmodified SerialPort.Read bytes before line decoding; not UART wire capture' -ByteOffset $state.Offset -ByteCount $n
    $state.Offset+=$n;$state.Chunks++
    $state.Buffer.Append($bytes,$n)
    return $n
}
function Read-AppSerialByteLine($Serial,[string]$Path) {
    $state=$script:AppSerialByteReaders[$Serial]
    if([IO.Path]::GetFullPath($Path) -cne $state.Path){throw 'APP_SERIAL_BYTES: Wrong line log'}
    $saved=$Serial.ReadTimeout
    if($saved -le 0){throw 'APP_SERIAL_BYTES: Finite original read timeout required'}
    $watch=[Diagnostics.Stopwatch]::StartNew()
    try {
        while($true) {
            $line=$state.Buffer.NextLine()
            if($null -ne $line){return $line}
            $remaining=$saved-$watch.ElapsedMilliseconds
            if($remaining -le 0){throw [TimeoutException]::new()}
            $Serial.ReadTimeout=[int]$remaining
            $null=Read-AppSerialByteChunk $Serial $Path
        }
    } finally {$Serial.ReadTimeout=$saved;$watch.Stop()}
}
function Read-AppSerialByteTail($Serial,[string]$Path) {
    $state=$script:AppSerialByteReaders[$Serial]
    if([IO.Path]::GetFullPath($Path) -cne $state.Path){throw 'APP_SERIAL_BYTES: Wrong startup log'}
    $pending=$Serial.BytesToRead
    if($pending -lt 0 -or $pending+$state.Buffer.Pending -gt 65536){throw 'APP_SERIAL_BYTES: Oversized startup tail'}
    while($pending -gt 0) { $n=Read-AppSerialByteChunk $Serial $Path $pending;$pending-=$n }
    return $state.Buffer.TakeTail()
}
function Close-AppSerialByteCapture($Serial,[string]$SummaryPath) {
    if($null -ne $Serial -and $script:AppSerialByteReaders.ContainsKey($Serial)) {
        $state=$script:AppSerialByteReaders[$Serial]
        try {
            [ordered]@{protocol='serial-byte-diagnostic-v1';diagnostic_only=$true;bytes=$state.Offset;chunks=$state.Chunks;
                pending_bytes=$state.Buffer.Pending;reader='SerialPort.Read plus bounded Latin1 LF splitter';
                original_ReadLine_used=$false;full_resource_accepted=$false;timing_performance_accepted=$false} |
                ConvertTo-Json | Set-Content -Encoding UTF8 -LiteralPath $SummaryPath
        } finally {$null=$script:AppSerialByteReaders.Remove($Serial)}
    }
}

function Write-AppSerialCommand {
    param($Serial,[string]$Path,[string]$Endpoint='app',[string]$Command,
        [ValidateSet('app','protected-app','protected-reference')][string]$Mode='app')
    if ($Mode -in @('protected-app','protected-reference') -and ($Command.Length -gt 192 -or $Command -cmatch '[^\x20-\x7e]')) {
        throw 'APP_SERIAL_PROTOCOL: Invalid or oversized command; no write attempted'
    }
    $frame=$Command+"`r`n"
    Add-AppSerialRecord -Path $Path -Endpoint $Endpoint -Phase 'tx-attempt' -Text $frame -Encoding $Serial.Encoding.WebName
    $Serial.Write($frame)
    Add-AppSerialRecord -Path $Path -Endpoint $Endpoint -Phase 'tx-written' -Text $frame -Encoding $Serial.Encoding.WebName
}

function Test-AppSerialReply {
    param([string]$Command,[AllowEmptyString()][string]$Line)
    if ($Command -ceq 'PING') { return $Line -ceq 'PONG' }
    if ($Command.StartsWith('ECHO ')) { return $Line -ceq $Command.Substring(5) }
    if ($Command.StartsWith('LED ')) { return $Line -ceq 'OK' -or $Line -ceq 'ERR led_unavailable' }
    if ($Command.StartsWith('PWM ')) { return $Line -ceq 'OK' -or $Line -ceq 'ERR pwm_unavailable' }
    if ($Command -ceq 'STAT') { return $Line.StartsWith('STAT ') }
    throw 'APP_SERIAL_PROTOCOL: Unsupported basic reply matcher'
}
