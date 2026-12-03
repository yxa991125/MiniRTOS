param([Parameter(Mandatory=$true)][string]$BuildMeta,[Parameter(Mandatory=$true)][string]$TrustedBuildMeta)
Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
$root=(Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
. "$root/scripts/lib/app_serial.ps1"
. "$root/scripts/lib/bridge_protocol.ps1"
. "$root/scripts/lib/bridge_capacity.ps1"
. "$root/scripts/lib/bridge_control.ps1"
$run=Join-Path $root ('runs/app-protocol-tests/'+(Get-Date -Format 'yyyyMMdd-HHmmss')+'-'+[guid]::NewGuid().ToString('N').Substring(0,6))
[void][IO.Directory]::CreateDirectory($run)
$checks=[Collections.Generic.List[object]]::new()
$completed=$false
function Require($Value,[string]$Message){if(!$Value){throw $Message}}
function Check([string]$Name,[scriptblock]$Body){
    try{& $Body;$checks.Add([ordered]@{name=$Name;passed=$true});Write-Host "PASS $Name"}
    catch{$checks.Add([ordered]@{name=$Name;passed=$false;error=$_.Exception.Message});throw}
}
function Reject([scriptblock]$Body,[string]$Expected){
    $rejected=$false
    try{& $Body}catch{Require ($_.Exception.Message.Contains($Expected)) "Wrong rejection: $_";$rejected=$true}
    Require $rejected 'Invalid protocol accepted'
}
function New-AdmissionPort([AllowEmptyString()][string]$Tail='') {
    $port=[pscustomobject]@{Encoding=[Text.Encoding]::GetEncoding(28591);IsOpen=$true;
        BytesToRead=$Tail.Length;Buffer=$Tail;Drains=0;Writes=[Collections.Generic.List[string]]::new()}
    $port | Add-Member ScriptMethod ReadLine {
        $end=$this.Buffer.IndexOf("`n")
        if($end -lt 0){throw [TimeoutException]::new('fixture: partial line retained')}
        $line=$this.Buffer.Substring(0,$end);$this.Buffer=$this.Buffer.Substring($end+1)
        $this.BytesToRead=$this.Buffer.Length
        return $line
    }
    $port | Add-Member ScriptMethod ReadExisting {
        $this.Drains++;$tail=$this.Buffer;$this.Buffer='';$this.BytesToRead=0
        return $tail
    }
    $port | Add-Member ScriptMethod Write {
        param($text)
        $this.Writes.Add($text);$this.Buffer+=$text.Substring(5);$this.BytesToRead=$this.Buffer.Length
    }
    return $port
}
function Invoke-HostFixtureTool([string]$Name,[string]$Executable,[string[]]$Arguments) {
    $info=[Diagnostics.ProcessStartInfo]::new();$info.FileName=$Executable
    $info.Arguments=($Arguments|ForEach-Object {'"'+$_+'"'})-join ' '
    $info.WorkingDirectory=$root;$info.UseShellExecute=$false;$info.CreateNoWindow=$true
    $info.RedirectStandardOutput=$true;$info.RedirectStandardError=$true
    $p=[Diagnostics.Process]::new();$p.StartInfo=$info
    try{
        [void]$p.Start();$stdout=$p.StandardOutput.ReadToEndAsync();$stderr=$p.StandardError.ReadToEndAsync();$p.WaitForExit()
        $out=$stdout.GetAwaiter().GetResult();$err=$stderr.GetAwaiter().GetResult()
        [IO.File]::WriteAllText("$run/$Name.stdout.log",$out);[IO.File]::WriteAllText("$run/$Name.stderr.log",$err)
        [ordered]@{executable=$Executable;executable_sha256=(Get-FileHash -LiteralPath $Executable).Hash;arguments=$Arguments;exit_code=$p.ExitCode}|
            ConvertTo-Json -Depth 5|Set-Content -LiteralPath "$run/$Name.command.json" -Encoding UTF8
        Require ($p.ExitCode -eq 0) "Host fixture tool failed: $err"
        return $out
    }finally{$p.Dispose()}
}
function Command($State,[string]$Text='CNC START NORESET',[long]$Now=0,[int]$Timeout=100){
    Add-BridgeProtocolCommand -State $State -Command $Text -NowMs $Now -TimeoutMs $Timeout
}
function Line($State,[string]$Text,[long]$Now=1){Receive-BridgeProtocolLine -State $State -Line $Text -NowMs $Now}
$snapshot=@('CNC state=completed machine=idle loading=0 runtime=online link=bridge',
    'CNC lines=1 sent=1 acked=1 inflight=0 inflight_lines=0','CNC errors=0 last_error=0 last_resp_len=2')
function Invoke-BridgeCliControl([string]$Name,[string]$Arguments,[string]$Expected,[bool]$Boundary=$false){
    Check $Name {
        $script=(Join-Path $root 'scripts/test/cnc_bridge.ps1').Replace("'","''")
        $tokens=$null;$errors=$null;$ast=[Management.Automation.Language.Parser]::ParseFile($script,[ref]$tokens,[ref]$errors)
        Require ($errors.Count -eq 0) 'Bridge syntax errors'
        Require (@($ast.FindAll({param($n) $n -is [Management.Automation.Language.InvokeMemberExpressionAst] -and $n.Extent.Text -match '(?i)SerialPort.*::new'},$true)).Count -eq 0) 'Serial constructor escapes offline stub'
        $attempt="$run/$Name.device-attempt.json"
        $code="`$ErrorActionPreference='Stop'; `$ProgressPreference='SilentlyContinue'; [Console]::OutputEncoding=[Text.UTF8Encoding]::new(`$false); "
        $code+="function global:probe-rs { throw 'OFFLINE_DEVICE_FORBIDDEN' }; function global:powershell { throw 'OFFLINE_DEVICE_FORBIDDEN' }; function global:Start-Process { throw 'OFFLINE_DEVICE_FORBIDDEN' }; "
        $code+="function global:New-Object { if (`$args -contains 'System.IO.Ports.SerialPort') { 'constructor-blocked' | Set-Content -LiteralPath '$($attempt.Replace("'","''"))'; throw 'OFFLINE_DEVICE_FORBIDDEN' }; Microsoft.PowerShell.Utility\New-Object @args }; "
        $code+="& '$script' $Arguments -OutputRoot '$run/cli-output'"
        $info=[Diagnostics.ProcessStartInfo]::new();$info.FileName=Join-Path $PSHOME 'powershell.exe'
        $info.Arguments='-NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand '+[Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($code))
        $info.UseShellExecute=$false;$info.CreateNoWindow=$true;$info.RedirectStandardOutput=$true;$info.RedirectStandardError=$true
        $info.StandardOutputEncoding=[Text.Encoding]::UTF8;$info.StandardErrorEncoding=[Text.Encoding]::UTF8
        $info.EnvironmentVariables['PATH']="$env:SystemRoot/System32;$PSHOME;$(Split-Path (Get-Command git -CommandType Application).Source)"
        $p=[Diagnostics.Process]::new();$p.StartInfo=$info
        try {
            [void]$p.Start();$stdout=$p.StandardOutput.ReadToEndAsync();$stderr=$p.StandardError.ReadToEndAsync()
            if(!$p.WaitForExit(20000)){$p.Kill();$p.WaitForExit();throw 'Offline bridge CLI timed out'}
            $out=$stdout.GetAwaiter().GetResult();$err=$stderr.GetAwaiter().GetResult()
            [IO.File]::WriteAllText("$run/$Name.stdout.log",$out);[IO.File]::WriteAllText("$run/$Name.stderr.log",$err)
            $code | Set-Content -LiteralPath "$run/$Name.command.txt" -Encoding UTF8
            Require ($p.ExitCode -ne 0 -and ($out+$err).Contains($Expected)) "CLI outcome differs: $err"
            Require ((Test-Path -LiteralPath $attempt) -eq $Boundary) 'Unexpected device constructor access'
        } finally {$p.Dispose()}
    }
}
try {
    Check 'protected-banner-requires-exact-complete-line-not-a-substring' {
        foreach($mode in @('protected-app','protected-reference')) {
            Require (Test-AppSerialBootBanner 'boot ok (F411)' -Mode $mode) 'Exact protected banner rejected'
            foreach($bad in @('health: partial boot ok (F411)','boot ok (F411) extra','boot ok','BOOT OK (F411)',"`0boot ok (F411)")) {
                Require (!(Test-AppSerialBootBanner $bad -Mode $mode)) 'A prefix/suffix/corrupt banner became accepted'
            }
        }
        Require (Test-AppSerialBootBanner 'prefix boot ok suffix' -Mode app) 'Trusted legacy matching changed'
    }
    Check 'pre-reset-drain-preserves-old-partial-bytes-without-validating-or-writing-them' {
        $old=([string][char]0)*3+'partial health'
        $port=New-AdmissionPort $old
        $path="$run/pre-reset.jsonl"
        $count=Read-AppSerialBeforeReset -Serial $port -Path $path
        Require ($count -eq $old.Length -and $port.Buffer -ceq '' -and $port.Writes.Count -eq 0) 'Pre-reset capture discarded/sent data'
        $rows=@(Get-Content -LiteralPath $path -Encoding UTF8|ForEach-Object{$_|ConvertFrom-Json})
        Require ($rows.Count -eq 1 -and $rows[0].phase -ceq 'pre-reset-drain' -and $rows[0].text -ceq $old) 'Pre-reset bytes were normalized'
        $port.Buffer="boot ok (F411)`r`n";$port.BytesToRead=$port.Buffer.Length
        $fresh=Convert-AppSerialLine ($port.ReadLine()) -Mode protected-reference
        Require (Test-AppSerialBootBanner $fresh -Mode protected-reference) 'Fresh exact line contaminated by old input'
    }
    Check 'pre-reset-capture-refuses-invalid-port-or-unbounded-input' {
        foreach($case in @('closed','encoding','no-log','oversized','read-error')) {
            $port=New-AdmissionPort 'old';$path="$run/pre-reset-bad-$case.jsonl"
            switch($case) {
                closed {$port.IsOpen=$false}
                encoding {$port.Encoding=[Text.Encoding]::UTF8}
                no-log {$path=$null}
                oversized {$port.BytesToRead=65537}
                read-error {$port|Add-Member -Force ScriptMethod ReadExisting {throw 'APP_SERIAL_STARTUP: injected pre-reset read failure'}}
            }
            Reject {Read-AppSerialBeforeReset -Serial $port -Path $path} 'APP_SERIAL_STARTUP'
            Require ($port.Writes.Count -eq 0) 'Failed pre-reset capture sent a command'
        }
    }
    Check 'strict-one-terminal-CR-no-space-trimming' {
        Require ((Convert-AppSerialLine " PONG `r" -Mode protected-app) -ceq ' PONG ') 'Meaningful spaces were removed'
        Require ((Convert-AppSerialLine "PONG`r" -Mode protected-app) -ceq 'PONG') 'CRLF line failed'
    }
    foreach($case in @(@{name='nul';text="PO`0NG"},@{name='escape';text="PONG$([char]27)"},@{name='tab';text="PO`tNG"},
        @{name='embedded-CR';text="PO`rNG"},@{name='double-CR';text="PONG`r`r"},@{name='LF';text="PONG`n"},
        @{name='DEL';text="PONG$([char]127)"},@{name='high-byte';text="PONG$([char]128)"})){
        Check "strict-reject-$($case.name)" {Reject {Convert-AppSerialLine $case.text -Mode protected-app} 'APP_SERIAL_PROTOCOL'}
    }
    Check 'trusted-line-normalization-retained' {
        Require ((Convert-AppSerialLine " PO`0NG `r" -Style soak) -ceq 'PONG') 'Trusted soak normalization changed'
        Require ((Convert-AppSerialLine " PONG `r`n" -Style bridge) -ceq 'PONG') 'Trusted bridge normalization changed'
        Require ((Convert-AppSerialLine " PONG `r`n" -Style smoke) -ceq ' PONG ') 'Trusted smoke normalization changed'
    }
    Check 'basic-replies-case-and-spaces-exact' {
        Require (Test-AppSerialReply PING PONG) 'Valid PONG rejected'
        Require (!(Test-AppSerialReply PING pong)) 'Case-corrupt PONG accepted'
        Require (!(Test-AppSerialReply PING ' PONG')) 'Whitespace-corrupt PONG accepted'
        Require (Test-AppSerialReply 'LED TOGGLE' 'ERR led_unavailable') 'Unavailable result lost'
        Require (Test-AppSerialReply 'ECHO x y' 'x y') 'Echo payload altered'
    }
    Check 'raw-decoded-line-saved-before-rejection' {
        $reader=[pscustomobject]@{Encoding=[Text.Encoding]::GetEncoding(28591)}
        $reader | Add-Member ScriptMethod ReadLine {return "PO`0NG`r"}
        $raw=Read-AppSerialLine -Serial $reader -Path "$run/raw.jsonl"
        Reject {Convert-AppSerialLine $raw -Mode protected-app} 'APP_SERIAL_PROTOCOL'
        $record=Get-Content -LiteralPath "$run/raw.jsonl" -Raw -Encoding UTF8|ConvertFrom-Json
        Require ($record.text -ceq "PO`0NG`r" -and $record.phase -eq 'rx-line') 'Raw decoded value was cleaned'
    }
    Check 'writes-attempt-versus-local-completion' {
        $writer=[pscustomobject]@{Encoding=[Text.Encoding]::ASCII;Writes=[Collections.Generic.List[string]]::new()}
        $writer | Add-Member ScriptMethod Write {param($text) $this.Writes.Add($text)}
        Write-AppSerialCommand $writer "$run/tx.jsonl" app PING protected-app
        Require ($writer.Writes.Count -eq 1 -and $writer.Writes[0] -ceq "PING`r`n") 'Wrong frame'
        $records=@(Get-Content -LiteralPath "$run/tx.jsonl" -Encoding UTF8|ForEach-Object {$_|ConvertFrom-Json})
        Require ($records.Count -eq 2 -and $records[0].phase -eq 'tx-attempt' -and $records[1].phase -eq 'tx-written') 'Write evidence conflated'
        Reject {Write-AppSerialCommand $writer "$run/invalid-tx.jsonl" app "PING`nCNC ABORT" protected-app} 'Invalid or oversized'
        Require ($writer.Writes.Count -eq 1 -and !(Test-Path "$run/invalid-tx.jsonl")) 'Invalid command was written'
    }
    Check 'failed-write-is-not-local-completion' {
        $writer=[pscustomobject]@{Encoding=[Text.Encoding]::ASCII}
        $writer | Add-Member ScriptMethod Write {param($text) throw 'WRITE_FAILED'}
        Reject {Write-AppSerialCommand $writer "$run/failed-tx.jsonl" app PING protected-app} 'WRITE_FAILED'
        $record=Get-Content -LiteralPath "$run/failed-tx.jsonl" -Raw -Encoding UTF8|ConvertFrom-Json
        Require ($record.phase -eq 'tx-attempt') 'Failed write became a completed write'
    }
    Check 'CNC-RX-ACK-cannot-complete-later-command' {
        $s=New-BridgeProtocol;$rx=Add-BridgeProtocolCommand $s 'CNC RX ok' rx 0 100;$command=Command $s
        $event=Line $s OK
        Require ($event.Token.Id -eq $rx.Id -and $command.Status -eq 'pending') 'RX ACK stole command completion'
        $event=Line $s OK 2
        Require ($event.Token.Id -eq $command.Id -and $s.Pending.Count -eq 0 -and $s.Completed -eq 2) 'Own reply not completed'
    }
    Check 'command-ACK-cannot-complete-later-RX' {
        $s=New-BridgeProtocol;$c=Command $s;$rx=Add-BridgeProtocolCommand $s 'CNC RX ok' rx 0 100
        $null=Line $s OK
        Require ($c.Status -eq 'ok' -and $rx.Status -eq 'pending') 'Command ACK stole RX completion'
    }
    Check 'CNCOUT-health-do-not-consume-reply' {
        $s=New-BridgeProtocol;$c=Command $s
        $event=Line $s 'CNCOUT LINE 1 $I';$null=Line $s 'health: feeds=2' 2
        Require ($event.Kind -eq 'output' -and $c.Status -eq 'pending' -and $s.Completed -eq 0) 'Background completed command'
    }
    Check 'CNCOUT-u32-sequence-wrap' {
        $s=New-BridgeProtocol;$null=Line $s 'CNCOUT RT 4294967295 3F';$null=Line $s 'CNCOUT RT 0 3F' 2
        Require ($s.LastSequence -eq 0) 'Sequence wrap rejected'
    }
    foreach($text in @('CNCOUT RT 1 3f','CNCOUT RT 4294967296 3F','CNCOUT LINE 01 G1','CNCOUT RT 1 000')){
        Check ('bad-output-'+($checks.Count)) {$s=New-BridgeProtocol;Reject {Line $s $text} 'BRIDGE_PROTOCOL'}
    }
    Check 'duplicate-output-is-fatal' {$s=New-BridgeProtocol;$null=Line $s 'CNCOUT RT 1 3F';Reject {Line $s 'CNCOUT RT 1 3F' 2} 'Duplicate or discontinuous'}
    Check 'snapshot-only-completes-after-three-lines' {
        $s=New-BridgeProtocol;$c=Command $s 'CNC STAT'
        $null=Line $s $snapshot[0];$null=Line $s 'diag: background' 2;$null=Line $s $snapshot[1] 3
        Require ($c.Status -eq 'pending' -and $c.Lines.Count -eq 2) 'Partial snapshot completed'
        $event=Line $s $snapshot[2] 4
        Require ($c.Status -eq 'ok' -and $event.Token.Id -eq $c.Id -and $c.Snapshot.acked -eq 1) 'Coherent snapshot missing'
    }
    foreach($bad in @('CNC lines=1 sent=1 acked=1 inflight=0 inflight_lines=0','OK','CNC state=completed machine=idle loading=false runtime=online link=bridge')){
        Check ('bad-snapshot-'+($checks.Count)) {
            $s=New-BridgeProtocol;$c=Command $s 'CNC STAT'
            if($bad.StartsWith('CNC state=')){
                $null=Line $s $bad;$null=Line $s $snapshot[1] 2;Reject {Line $s $snapshot[2] 3} 'Malformed snapshot'
            }else{Reject {Line $s $bad} 'Out-of-order/incomplete snapshot'}
            Require ($c.Status -ne 'ok') 'Bad snapshot accepted'
        }
    }
    foreach($n in @('4294967296','-1','01')) {
        Check "bad-snapshot-number-$n" {
            $bad=@($snapshot[0],"CNC lines=$n sent=1 acked=1 inflight=0 inflight_lines=0",$snapshot[2])
            Reject {Convert-BridgeSnapshot $bad} 'Invalid snapshot number'
        }
    }
    foreach($replyError in @('ERR outcome_unknown','ERR timeout_not_submitted','ERR job_full')){
        Check $replyError {
            $s=New-BridgeProtocol;$c=Command $s
            Reject {Line $s $replyError} 'do not replay'
            Require ($s.Poisoned -and $c.Status -ne 'ok') 'Uncertain session still usable'
            Reject {Command $s 'CNC START NORESET' 2} 'Session is poisoned'
        }
    }
    Check 'deadline-minus-one-accepts' {$s=New-BridgeProtocol;$c=Command $s;$null=Line $s OK 99;Require ($c.Status -eq 'ok') 'Early reply refused'}
    foreach($time in @(100,101)){Check "deadline-$time-rejects" {$s=New-BridgeProtocol;$c=Command $s;Reject {Line $s OK $time} 'deadline reached';Require ($c.Status -eq 'timeout') 'Timeout status missing'}}
    Check 'background-cannot-hide-timeout' {$s=New-BridgeProtocol;$null=Command $s;Reject {Line $s 'health: feeds=2' 100} 'deadline reached'}
    Check 'backwards-host-clock-rejected' {$s=New-BridgeProtocol;$null=Command $s 'CNC CLEAR' 10;Reject {Line $s OK 9} 'clock moved backwards'}
    Check 'host-outstanding-budget' {$s=New-BridgeProtocol;1..64|ForEach-Object {$null=Command $s};Reject {Command $s} 'outstanding reply budget'}
    Check 'host-token-overflow' {$s=New-BridgeProtocol;$s.NextId=[long]::MaxValue;Reject {Command $s} 'overflow'}
    Check 'unsolicited-reply-rejected' {$s=New-BridgeProtocol;Reject {Line $s OK} 'Unsolicited/stale'}
    Check 'duplicate-reply-rejected' {$s=New-BridgeProtocol;$null=Command $s;$null=Line $s OK;Reject {Line $s OK 2} 'Unsolicited/stale'}
    Check 'bad-case-ACK-and-runtime-reset-rejected' {
        foreach($bad in @('ok','boot ok (F411)')){$s=New-BridgeProtocol;$null=Command $s;Reject {Line $s $bad} 'Unexpected protocol'}
    }
    Check 'scripted-fake-workflow-accounting-not-firmware-execution' {
        $s=New-BridgeProtocol;$now=0
        foreach($text in @('CNC LINK BRIDGE','CNC CLEAR','CNC LOAD BEGIN','CNC LOAD LINE $I','CNC LOAD END','CNC START NORESET')){
            $c=Command $s $text $now 1000;$now++;$null=Line $s OK $now;$now++
        }
        $null=Line $s 'CNCOUT LINE 1 $I' $now
        foreach($text in @('CNC RX [VER:1.1f.fake:]','CNC RX [OPT:VZ,15,128]','CNC RX ok')){
            $null=Add-BridgeProtocolCommand $s $text rx $now 1000
        }
        $c=Command $s 'CNC STAT' $now 1000
        1..3|ForEach-Object {$now++;$null=Line $s OK $now;Require ($c.Status -eq 'pending') 'RX ACK became final snapshot'}
        foreach($text in $snapshot){$now++;$null=Line $s $text $now}
        Require ($s.Sent -eq 10 -and $s.Completed -eq 10 -and $s.Pending.Count -eq 0 -and $c.Snapshot.acked -eq 1) 'Scripted request/reply accounting differs'
    }
    Check 'persistent-raw-writer-is-flushed-and-readable-while-open' {
        $path="$run/persistent-raw.jsonl"
        Open-AppSerialLog $path
        try {
            Add-AppSerialRecord $path controller rx-line ("bad"+[char]0+"`r") 'iso-8859-1'
            $rows=@(Get-Content -LiteralPath $path -Encoding UTF8|ForEach-Object {$_|ConvertFrom-Json})
            Require ($rows.Count -eq 1 -and $rows[0].text -ceq ("bad"+[char]0+"`r")) 'Raw content not flushed/preserved'
            Reject {Open-AppSerialLog $path} 'Duplicate/too many'
        }finally{Close-AppSerialLog $path}
    }
    Check 'raw-writer-close-releases-file-and-append-does-not-overwrite' {
        $path="$run/persistent-raw.jsonl"
        $lease=[IO.File]::Open($path,[IO.FileMode]::Open,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None);$lease.Dispose()
        Open-AppSerialLog $path
        try{Add-AppSerialRecord $path controller tx-written 'next' utf-8}finally{Close-AppSerialLog $path}
        Require (@(Get-Content -LiteralPath $path -Encoding UTF8).Count -eq 2) 'Prior records overwritten'
        Close-AppSerialLog $path
    }
    Check 'raw-writer-session-count-is-bounded' {
        $paths=@(0..3|ForEach-Object {"$run/bounded-raw-$_.jsonl"})
        try{foreach($path in $paths){Open-AppSerialLog $path};Reject {Open-AppSerialLog "$run/extra-raw.jsonl"} 'Duplicate/too many'}
        finally{foreach($path in $paths){Close-AppSerialLog $path}}
    }
    Check 'expected-business-rejections-are-owned-and-complete-once' {
        $longCapacityCommand='CNC LOAD LINE '+('Z'*121)
        foreach($case in @(@('CNC START NORESET','ERR no_job'),@('CNC LOAD LINE X','ERR not_loading'),
            @($longCapacityCommand,'ERR line_too_long'),@('CNC LOAD LINE X','ERR job_full'))) {
            Require ($case.Count -eq 2) 'Business expectation cases collapsed'
            $s=New-BridgeProtocol;$token=Add-BridgeProtocolCommand $s -Command $case[0] -NowMs 0 -TimeoutMs 100 -ExpectedReply $case[1]
            $event=Receive-BridgeProtocolLine $s $case[1] 1
            Require ($event.Token -eq $token -and $token.Status -ceq 'expected-rejection' -and $s.ExpectedRejections -eq 1 -and $s.Completed -eq 1 -and $s.Pending.Count -eq 0 -and !$s.Poisoned) 'Wrong rejection ownership'
            Reject {Receive-BridgeProtocolLine $s $case[1] 2} 'Unsolicited'
        }
    }
    Check 'unexpected-success-or-error-still-poisons' {
        foreach($reply in @('OK','ERR no_job','ERR outcome_unknown','ERR timeout_not_submitted')) {
            $s=New-BridgeProtocol;$null=Add-BridgeProtocolCommand $s -Command 'CNC LOAD LINE X' -NowMs 0 -TimeoutMs 100 -ExpectedReply 'ERR job_full'
            Reject {Receive-BridgeProtocolLine $s $reply 1} 'BRIDGE_PROTOCOL:'
            Require ($s.Completed -eq 0 -and $s.ExpectedRejections -eq 0 -and $s.Poisoned) 'Unexpected outcome completed'
        }
    }
    Check 'cannot-whitelist-unknown-transport-rx-or-wrong-command-errors' {
        foreach($case in @(@('CNC START','command','ERR outcome_unknown'),@('CNC START','command','ERR timeout_not_submitted'),
            @('CNC RX ok','rx','ERR job_full'),@('CNC STAT','command','ERR job_full'),@('CNC START','command','ERR line_too_long'))) {
            Reject {Add-BridgeProtocolCommand (New-BridgeProtocol) -Command $case[0] -Origin $case[1] -NowMs 0 -TimeoutMs 100 -ExpectedReply $case[2]} 'Invalid expected business'
        }
    }
    $fixtureExe=Join-Path $run 'bridge_capacity_fixture.exe'
    Check 'export-existing-rust-capacity-program' {
        $null=Invoke-HostFixtureTool 'fixture-build' (Get-Command rustc -CommandType Application).Source @('--edition=2024','--target','x86_64-pc-windows-msvc','-O',
            "$root/scripts/test/bridge_capacity_fixture.rs",'-o',$fixtureExe)
        foreach($case in @('lines','bytes','control')) {
            $text=Invoke-HostFixtureTool "fixture-$case" $fixtureExe @($case)
            $lines=[string[]]($text.TrimEnd("`r","`n") -split '\r?\n')
            $bytes=($lines|ForEach-Object {$_.Length}|Measure-Object -Sum).Sum
            [ordered]@{schema=1;case=$case;total_bytes=[int]$bytes;lines=$lines}|ConvertTo-Json -Depth 5|
                Set-Content -LiteralPath "$run/capacity-$case.json" -Encoding UTF8
        }
    }
    foreach($case in @('lines','bytes')) {
        Check "capacity-$case-load-stream-and-read-lease" {
            $plan=Open-BridgeCapacityFixture "$run/capacity-$case.json"
            try{
                $denied=$false;try{$w=[IO.File]::Open($plan.Path,[IO.FileMode]::Open,[IO.FileAccess]::Write,[IO.FileShare]::ReadWrite);$w.Dispose()}catch{$denied=$true}
                Require $denied 'Fixture can change while in use'
                $outputs=New-BridgeCapacityOutput $plan.Lines
                foreach($payload in $plan.Lines){Receive-BridgeCapacityOutput $outputs $payload}
                Require ($outputs.Pending.Count -eq 0 -and $outputs.Count -eq $plan.Lines.Count -and $outputs.Bytes -eq $plan.Bytes) 'Lost or duplicated output'
                Reject {Receive-BridgeCapacityOutput $outputs $plan.Lines[0]} 'Unexpected/extra'
                $outputs=New-BridgeCapacityOutput $plan.Lines
                Reject {Receive-BridgeCapacityOutput $outputs $plan.Lines[1]} 'reordered'
                $s=[ordered]@{lines=$plan.Lines.Count;sent=0;acked=0;state='idle';machine='unknown';loading='1';runtime='online';link='bridge';errors=0;last_error=0;inflight=0;inflight_lines=0}
                Assert-BridgeCapacitySnapshot $plan $s loading
                Reject {Assert-BridgeCapacitySnapshot $plan $s completed} 'Incomplete capacity'
                $s.state='completed';$s.machine='idle';$s.loading='0';$s.sent=$plan.Lines.Count;$s.acked=$plan.Lines.Count
                Assert-BridgeCapacitySnapshot $plan $s completed
                $s.acked--;Reject {Assert-BridgeCapacitySnapshot $plan $s completed} 'Incomplete capacity'
            }finally{$plan.Lease.Dispose()}
        }
    }
    $mutations=@(
        @{name='string-schema';change={param($d)$d.schema='1'}},
        @{name='wrong-case';change={param($d)$d.case='LINES'}},
        @{name='wrong-total';change={param($d)$d.total_bytes++}},
        @{name='string-total';change={param($d)$d.total_bytes='1024'}},
        @{name='wrong-count';change={param($d)$d.lines=$d.lines[1..127];$d.total_bytes=1016}},
        @{name='duplicate-payload';change={param($d)$d.lines[1]=$d.lines[0]}},
        @{name='lowercase';change={param($d)$d.lines[0]=$d.lines[0].ToLowerInvariant()}},
        @{name='comment';change={param($d)$d.lines[0]=';1234567'}},
        @{name='control-byte';change={param($d)$d.lines[0]='X'+[char]0+'123456'}},
        @{name='long-line';change={param($d)$d.lines[0]='X'*121}},
        @{name='extra-field';change={param($d)$d|Add-Member NoteProperty extra 1}})
    foreach($mutation in $mutations) {
        Check ("capacity-reject-"+$mutation.name) {
            $d=Get-Content -LiteralPath "$run/capacity-lines.json" -Raw -Encoding UTF8|ConvertFrom-Json
            & $mutation.change $d
            $path="$run/capacity-bad-$($mutation.name).json";$d|ConvertTo-Json -Depth 5|Set-Content -LiteralPath $path -Encoding UTF8
            Reject {$p=Open-BridgeCapacityFixture $path;$p.Lease.Dispose()} 'BRIDGE_CAPACITY:'
        }
    }
    Check 'control-fixture-uses-existing-one-line-window-program' {
        $p=Open-BridgeCapacityFixture "$run/capacity-control.json" -Purpose control
        try {
            Require ($p.Lines.Count -eq 32 -and $p.Bytes -eq 2048 -and @($p.Lines|Where-Object {$_.Length -ne 64}).Count -eq 0) 'Control geometry differs'
            Reject {$bad=Open-BridgeCapacityFixture $p.Path;$bad.Lease.Dispose()} 'Invalid fixture schema/case'
            $d=Get-Content -LiteralPath $p.Path -Raw -Encoding UTF8|ConvertFrom-Json
            $d.lines[0]='X'*63;$d.total_bytes=2047
            $d|ConvertTo-Json -Depth 5|Set-Content -LiteralPath "$run/control-bad-size.json" -Encoding UTF8
            Reject {$bad=Open-BridgeCapacityFixture "$run/control-bad-size.json" -Purpose control;$bad.Lease.Dispose()} 'one 65-byte'
        }finally{$p.Lease.Dispose()}
    }
    foreach($case in @('hold-abort','grbl-error')) {
        Check "control-$case-payload-and-realtime-gates" {
            $p=Open-BridgeCapacityFixture "$run/capacity-control.json" -Purpose control
            try{
                $peer=New-BridgeControlPeer $p $case
                Receive-BridgeControlOutput $peer $p.Lines[0]
                Reject {Receive-BridgeControlOutput $peer $p.Lines[1]} 'Unexpected/extra/held'
                $peer.Held.Clear();$peer.MaxOutputs=2
                Receive-BridgeControlOutput $peer $p.Lines[1]
                $peer.AbortIssued=1
                $bytes=if($case -eq 'hold-abort'){@('21','7E','21','18')}else{@('21','18')}
                foreach($hex in $bytes){Receive-BridgeControlRealtime $peer $hex 10}
                Require ($peer.ResetAt -eq 10) 'Reset not observed'
                Reject {Receive-BridgeControlRealtime $peer '18' 11} 'Unexpected realtime'
                $peer.Phase='recovery'
                Receive-BridgeControlRealtime $peer '18' 12
                Receive-BridgeControlOutput $peer '$I'
                Reject {Receive-BridgeControlOutput $peer '$I'} 'Unexpected recovery'
            }finally{$p.Lease.Dispose()}
        }
    }
    Check 'control-reset-before-abort-or-at-fallback-bound-rejected' {
        foreach($at in @(1000,1001)){
            $peer=New-BridgeControlPeer $null grbl-error;$peer.AbortIssued=0
            Receive-BridgeControlRealtime $peer '21' 0
            Reject {Receive-BridgeControlRealtime $peer '18' $at} 'fallback-bound'
        }
        $peer=New-BridgeControlPeer $null grbl-error
        Receive-BridgeControlRealtime $peer '21' 0
        Reject {Receive-BridgeControlRealtime $peer '18' 1} 'absent/late'
    }
    Check 'control-error-acked-is-terminal-response-not-success' {
        $peer=New-BridgeControlPeer $null grbl-error
        $s=[ordered]@{state='faulted';machine='unknown';lines=32;loading='0';runtime='online';link='bridge';sent=1;acked=1;inflight=0;inflight_lines=0;errors=1;last_error=7}
        Assert-BridgeControlSnapshot $peer $s faulted
        $s.acked=0;Reject {Assert-BridgeControlSnapshot $peer $s faulted} 'snapshot mismatch'
        $s.acked=1;$s.errors=0;Reject {Assert-BridgeControlSnapshot $peer $s faulted} 'snapshot mismatch'
        $s.state='completed';$s.machine='idle';$s.lines=1;$s.last_error=0
        Reject {Assert-BridgeControlSnapshot $peer $s recovery} 'snapshot mismatch'
        $s.errors=1;Assert-BridgeControlSnapshot $peer $s recovery
    }
    Check 'control-held-and-aborting-snapshots-are-exact' {
        $peer=New-BridgeControlPeer $null hold-abort
        $s=[ordered]@{state='hold';machine='unknown';lines=32;loading='0';runtime='online';link='bridge';sent=1;acked=1;inflight=0;inflight_lines=0;errors=0;last_error=0}
        Assert-BridgeControlSnapshot $peer $s held
        $s.sent=2;Reject {Assert-BridgeControlSnapshot $peer $s held} 'snapshot mismatch'
        $s.state='aborting';$s.machine='hold';$s.sent=3;$s.acked=2;$s.inflight=65;$s.inflight_lines=1
        Assert-BridgeControlSnapshot $peer $s aborting
        $s.inflight=64;Reject {Assert-BridgeControlSnapshot $peer $s aborting} 'snapshot mismatch'
        $s.state='idle';$s.machine='idle';$s.sent=0;$s.acked=0;$s.inflight=0;$s.inflight_lines=0
        Assert-BridgeControlSnapshot $peer $s idle
    }
    $normal=(Resolve-Path -LiteralPath $BuildMeta).Path.Replace("'","''")
    $trusted=(Resolve-Path -LiteralPath $TrustedBuildMeta).Path.Replace("'","''")
    $base="-Board f411-nucleo -ControllerPort OFFLINE_FORBIDDEN -Mode protected-app -FakeGrbl"
    Invoke-BridgeCliControl 'bridge-missing-receipt' $base 'protected-app requires -BuildMeta'
    Invoke-BridgeCliControl 'bridge-wrong-receipt' "$base -BuildMeta '$trusted'" 'does not match selection'
    Invoke-BridgeCliControl 'bridge-wrong-board' "-Board f407-c63a -ControllerPort OFFLINE_FORBIDDEN -Mode protected-app -FakeGrbl -BuildMeta '$normal'" 'requires f411'
    Invoke-BridgeCliControl 'bridge-missing-board' "-ControllerPort OFFLINE_FORBIDDEN -Mode protected-app -FakeGrbl -BuildMeta '$normal'" 'explicit F411 board'
    Invoke-BridgeCliControl 'bridge-no-real-GRBL' "$base -BuildMeta '$normal' -GrblPort OFFLINE_FORBIDDEN" 'PC FakeGrbl only'
    Invoke-BridgeCliControl 'bridge-no-readonly-bypass' "$base -BuildMeta '$normal' -ReadOnlyProbe" 'PC FakeGrbl only'
    Invoke-BridgeCliControl 'bridge-no-legacy-reset' "$base -BuildMeta '$normal' -ResetF103" 'PC FakeGrbl only'
    Invoke-BridgeCliControl 'bridge-no-replay' "$base -BuildMeta '$normal' -ControllerCommandRetries 2" 'requires one attempt'
    Invoke-BridgeCliControl 'bridge-positive-deadline-required' "$base -BuildMeta '$normal' -ControllerCommandAckMs 0" 'positive ACK deadline'
    Invoke-BridgeCliControl 'bridge-final-snapshot-required' "$base -BuildMeta '$normal' -FinalStatMs 0" 'final snapshot window'
    Invoke-BridgeCliControl 'bridge-no-chip-override' "$base -BuildMeta '$normal' -Chip STM32F103RC" 'Chip does not match'
    Invoke-BridgeCliControl 'bridge-oversized-job-before-device' "$base -BuildMeta '$normal' -AutoSafeJob -AutoJobLines ('X'*179)" 'Invalid protected job command'
    Invoke-BridgeCliControl 'bridge-injected-job-before-device' "$base -BuildMeta '$normal' -AutoSafeJob -AutoJobLines ('X'+[char]0+'Y')" 'Invalid protected job command'
    Invoke-BridgeCliControl 'bridge-protected-constructor-boundary' "$base -BuildMeta '$normal'" 'OFFLINE_DEVICE_FORBIDDEN' $true
    Invoke-BridgeCliControl 'bridge-trusted-default-boundary' '-ControllerPort OFFLINE_FORBIDDEN -FakeGrbl' 'OFFLINE_DEVICE_FORBIDDEN' $true
    Invoke-BridgeCliControl 'bridge-trusted-legacy-boundary' '-F103Port OFFLINE_FORBIDDEN -FakeGrbl' 'OFFLINE_DEVICE_FORBIDDEN' $true
    Invoke-BridgeCliControl 'bridge-trusted-readonly-boundary' '-GrblPort OFFLINE_FORBIDDEN -ReadOnlyProbe' 'OFFLINE_DEVICE_FORBIDDEN' $true
    $capacity="$base -BuildMeta '$normal' -CapacityFixture '$run/capacity-lines.json' -RunMs 10000 -BridgeResponseDelayMs 0 -ControllerRxGapMs 0"
    Invoke-BridgeCliControl 'capacity-protected-constructor-boundary' $capacity 'OFFLINE_DEVICE_FORBIDDEN' $true
    Invoke-BridgeCliControl 'capacity-no-real-grbl' "$capacity -GrblPort OFFLINE_FORBIDDEN" 'PC FakeGrbl only'
    Invoke-BridgeCliControl 'capacity-no-trusted-mode' "-ControllerPort OFFLINE_FORBIDDEN -FakeGrbl -CapacityFixture '$run/capacity-lines.json'" 'CapacityFixture requires protected'
    Invoke-BridgeCliControl 'capacity-no-autojob-mixture' "$capacity -AutoSafeJob" 'without auto/timed'
    Invoke-BridgeCliControl 'capacity-no-timed-mixture' "$capacity -TimedControllerCommands '1:CNC STAT'" 'without auto/timed'
    Invoke-BridgeCliControl 'capacity-fixed-workload-required' "$base -BuildMeta '$normal' -CapacityFixture '$run/capacity-lines.json'" 'CapacityFixture requires fixed'
    Invoke-BridgeCliControl 'capacity-corrupt-fixture-before-device' "$base -BuildMeta '$normal' -CapacityFixture '$run/capacity-bad-string-schema.json' -RunMs 10000 -BridgeResponseDelayMs 0 -ControllerRxGapMs 0" 'BRIDGE_CAPACITY:'
    $control="$base -BuildMeta '$normal' -ControlFixture '$run/capacity-control.json' -ControlCase hold-abort -RunMs 10000 -BridgeResponseDelayMs 0 -ControllerRxGapMs 0"
    Invoke-BridgeCliControl 'control-protected-constructor-boundary' $control 'OFFLINE_DEVICE_FORBIDDEN' $true
    Invoke-BridgeCliControl 'control-no-real-grbl' "$control -GrblPort OFFLINE_FORBIDDEN" 'PC FakeGrbl only'
    Invoke-BridgeCliControl 'control-no-trusted-mode' "-ControllerPort OFFLINE_FORBIDDEN -FakeGrbl -ControlCase hold-abort -ControlFixture '$run/capacity-control.json'" 'ControlFixture and ControlCase require protected'
    Invoke-BridgeCliControl 'control-no-capacity-mixture' "$control -CapacityFixture '$run/capacity-lines.json'" 'without other job/timed'
    Invoke-BridgeCliControl 'control-no-timed-mixture' "$control -TimedControllerCommands '1:CNC PAUSE'" 'without other job/timed'
    Invoke-BridgeCliControl 'control-fixed-workload-required' "$base -BuildMeta '$normal' -ControlFixture '$run/capacity-control.json' -ControlCase hold-abort" 'ControlFixture requires fixed'
    Invoke-BridgeCliControl 'control-wrong-fixture-before-device' "$base -BuildMeta '$normal' -ControlFixture '$run/capacity-lines.json' -ControlCase hold-abort -RunMs 10000 -BridgeResponseDelayMs 0 -ControllerRxGapMs 0" 'Invalid fixture schema/case'
    Invoke-BridgeCliControl 'control-case-required' "$base -BuildMeta '$normal' -ControlFixture '$run/capacity-control.json'" 'ControlFixture and ControlCase require protected'
    Check 'reference-strict-lines-keep-spaces-and-reject-control-bytes' {
        Require ((Convert-AppSerialLine " PONG `r" -Mode protected-reference) -ceq ' PONG ') 'Reference spaces trimmed'
        foreach($bad in @("PO`0NG","PO`tNG","PONG`r`r","PONG`n","PONG$([char]128)")) {
            Reject {Convert-AppSerialLine $bad -Mode protected-reference} 'APP_SERIAL_PROTOCOL'
        }
    }
    Check 'reference-write-192-boundary-and-no-invalid-write' {
        $writer=[pscustomobject]@{Encoding=[Text.Encoding]::GetEncoding(28591);Writes=[Collections.Generic.List[string]]::new()}
        $writer | Add-Member ScriptMethod Write {param($text) $this.Writes.Add($text)}
        $text='ECHO '+('X'*187)
        Write-AppSerialCommand -Serial $writer -Command $text -Mode protected-reference
        Require ($writer.Writes.Count -eq 1 -and $writer.Writes[0] -ceq ($text+"`r`n")) 'Reference boundary bytes differ'
        Reject {Write-AppSerialCommand -Serial $writer -Command ($text+'X') -Mode protected-reference} 'Invalid or oversized'
        Reject {Write-AppSerialCommand -Serial $writer -Command "PING`nCNC START" -Mode protected-reference} 'Invalid or oversized'
        Require ($writer.Writes.Count -eq 1) 'Reference invalid command written'
    }
    Check 'startup-quarantine-keeps-raw-bytes-and-does-not-invent-banner' {
        $s=New-AppSerialStartup -Mode protected-reference
        $bad=([string][char]0)*14+'boot ok (F411)'
        $value=Receive-AppSerialStartupLine $s $bad "$run/startup-quarantine.jsonl"
        Require ($null -eq $value -and $s.QuarantinedLines -eq 1 -and $s.ValidLines -eq 0 -and !$s.ChannelSynchronized) 'Corrupt startup became accepted data'
        $record=Get-Content -Raw -Encoding UTF8 "$run/startup-quarantine.jsonl"|ConvertFrom-Json
        Require ($record.phase -ceq 'startup-quarantined' -and $record.text -ceq $bad) 'Startup raw data was cleaned'
        Require ((Receive-AppSerialStartupLine $s 'boot ok (F411)') -ceq 'boot ok (F411)') 'Clean startup banner lost'
    }
    Check 'startup-admission-is-single-use-fresh-exact-ECHO' {
        $s=New-AppSerialStartup -Mode protected-reference
        $challenge=Start-AppSerialAdmission $s
        Require ($s.Closed -and !$s.ChannelSynchronized -and $challenge -cmatch '^ECHO admit-[0-9a-f]{32}$') 'Admission shape/state'
        $other=Start-AppSerialAdmission (New-AppSerialStartup -Mode protected-reference)
        Require ($challenge -cne $other -and !(Test-AppSerialReply $challenge $other.Substring(5))) 'Stale admission can match'
        Require (Test-AppSerialReply $challenge $challenge.Substring(5)) 'Exact admission echo rejected'
        Reject {Start-AppSerialAdmission $s} 'Admission cannot be replayed'
        Reject {Receive-AppSerialStartupLine $s "bad`0line"} 'Startup observation already closed'
    }
    Check 'startup-partial-tail-is-recorded-before-request-not-prefixed-to-reply' {
        $port=New-AdmissionPort (([string][char]0)*14+'partial startup')
        $tail=$port.Buffer
        Reject {$port.ReadLine()} 'partial line retained'
        $s=New-AppSerialStartup -Mode protected-reference
        $challenge=Start-AppSerialAdmission $s -Serial $port -Path "$run/startup-tail.jsonl"
        Require ($port.Writes.Count -eq 0 -and $port.Drains -eq 1) 'Tail boundary writes or repeats drain'
        $record=Get-Content -Raw -Encoding UTF8 "$run/startup-tail.jsonl"|ConvertFrom-Json
        Require ($record.phase -ceq 'startup-tail' -and $record.text -ceq $tail) 'Partial startup bytes lost/normalized'
        Require ($s.QuarantinedTailBytes -eq $tail.Length -and !$s.ChannelSynchronized -and $s.ValidLines -eq 0) 'Tail became accepted startup/protocol data'
        Write-AppSerialCommand -Serial $port -Command $challenge -Mode protected-reference
        $reply=Convert-AppSerialLine ($port.ReadLine()) -Mode protected-reference
        Require (Test-AppSerialReply $challenge $reply) 'Old partial tail contaminated the fresh reply'
        Require ($port.Drains -eq 1) 'Reply bytes entered startup drain'
        Reject {Start-AppSerialAdmission $s -Serial $port} 'Admission cannot be replayed'
        Require ($port.Drains -eq 1) 'Rejected admission consumed bytes'
    }
    Check 'startup-tail-boundary-rejects-corruption-arriving-after-admission' {
        $port=New-AdmissionPort
        $s=New-AppSerialStartup -Mode protected-reference
        $challenge=Start-AppSerialAdmission $s -Serial $port
        $port.Buffer="`0new damage"
        Write-AppSerialCommand -Serial $port -Command $challenge -Mode protected-reference
        Reject {Convert-AppSerialLine ($port.ReadLine()) -Mode protected-reference} 'APP_SERIAL_PROTOCOL'
        Require ($port.Drains -eq 1) 'Post-admission corruption was drained'
    }
    Check 'startup-tail-boundary-fails-closed-on-invalid-port-size-or-log' {
        foreach($case in @('closed','encoding','size','read-error','missing-log')) {
            $port=New-AdmissionPort 'partial'
            switch($case) {
                closed {$port.IsOpen=$false}
                encoding {$port.Encoding=[Text.Encoding]::UTF8}
                size {$port.BytesToRead=65537}
                read-error {$port | Add-Member -Force ScriptMethod ReadExisting {throw 'APP_SERIAL_STARTUP: fixture read error'}}
            }
            $s=New-AppSerialStartup -Mode protected-reference
            Reject {Start-AppSerialAdmission $s -Serial $port} 'APP_SERIAL_STARTUP'
            Require ($s.Closed -and $null -eq $s.Challenge -and $port.Writes.Count -eq 0) 'Failed tail boundary generated/sent a challenge'
            Reject {Start-AppSerialAdmission $s -Serial $port} 'Admission cannot be replayed'
        }
    }
    Check 'startup-quarantine-never-weakens-post-admission-lines' {
        foreach($mode in @('protected-app','protected-reference')) {
            $s=New-AppSerialStartup -Mode $mode;[void](Start-AppSerialAdmission $s)
            foreach($line in @("PONG`0","boot ok (F411)`0","OK$([char]128)")) {
                Reject {Convert-AppSerialLine $line -Mode $mode} 'APP_SERIAL_PROTOCOL'
                Reject {Receive-AppSerialStartupLine $s $line} 'APP_SERIAL_STARTUP'
            }
        }
    }
    Check 'formal-command-receivers-cannot-quarantine-damaged-replies' {
        foreach($entry in @(@{path='scripts/test/run_app_smoke.ps1';name='Send-ExpectLine'},@{path='scripts/test/soak_default_app.ps1';name='Invoke-CommandAndAwait'})) {
            $tokens=$null;$errors=$null
            $ast=[Management.Automation.Language.Parser]::ParseFile((Join-Path $root $entry.path),[ref]$tokens,[ref]$errors)
            Require ($errors.Count -eq 0) 'Formal command receiver syntax'
            $body=@($ast.FindAll({param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq $entry.name},$true))
            Require ($body.Count -eq 1) 'Missing formal command receiver'
            $quarantine=@($body[0].FindAll({param($n) $n -is [Management.Automation.Language.CommandAst] -and $n.GetCommandName() -eq 'Receive-AppSerialStartupLine'},$true))
            Require ($quarantine.Count -eq 0) 'Command replies entered startup quarantine'
            $admissions=@($ast.FindAll({param($n) $n -is [Management.Automation.Language.CommandAst] -and $n.GetCommandName() -eq 'Start-AppSerialAdmission'},$true))
            Require ($admissions.Count -eq 1) 'Formal admission is missing/repeated'
            foreach($parameter in @('Serial','Path')) {
                Require (@($admissions[0].CommandElements|Where-Object {$_ -is [Management.Automation.Language.CommandParameterAst] -and $_.ParameterName -eq $parameter}).Count -eq 1) 'Formal admission lacks port/raw-log binding'
            }
        }
    }
    $completed=$true
} finally {
    if(!$completed -and $Error.Count -gt 0){$Error[0]|Out-String|Set-Content -LiteralPath "$run/failure.log" -Encoding UTF8}
    $files=@('scripts/lib/app_serial.ps1','scripts/lib/bridge_protocol.ps1','scripts/lib/bridge_capacity.ps1','scripts/lib/bridge_control.ps1','scripts/lib/app_test_image.ps1',
        'scripts/lib/board_profiles.ps1','scripts/config/board_profiles.json','scripts/lib/firmware_identity.ps1',
        'scripts/build/flash_board.ps1','scripts/test/cnc_bridge.ps1','scripts/test/run_app_protocol_tests.ps1',
        'scripts/test/run_app_smoke.ps1','scripts/test/soak_default_app.ps1',
        'src/command_worker.rs','src/cnc_output.rs','src/cnc_state.rs','scripts/test/bridge_capacity_fixture.rs',
        'tests/qemu_mpu/src/capacity_program.rs','tests/qemu_mpu/src/bridge_program.rs','src/cnc_gcode.rs','src/cnc_engine.rs')
    $hashes=@(foreach($path in $files){
        $source=Join-Path $root $path;$dest=Join-Path $run ('source/'+$path)
        [void][IO.Directory]::CreateDirectory((Split-Path $dest));Copy-Item -LiteralPath $source -Destination $dest
        [ordered]@{path=$path;sha256=(Get-FileHash -LiteralPath $source).Hash}
    })
    $hashes | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath "$run/source_hashes.json" -Encoding UTF8
    [ordered]@{completed=$completed;passed=@($checks|Where-Object passed).Count;failed=@($checks|Where-Object {!$_.passed}).Count;
        checks=@($checks);hardware_access=$false;firmware_executed=$false;serial_port_opened=$false;
        scripted_tool_transcripts_only=$true;normal_APP_accepted=$false;full_goal_complete=$false} |
        ConvertTo-Json -Depth 7 | Set-Content -LiteralPath "$run/result.json" -Encoding UTF8
    Write-Host "Artifacts: $run"
}
