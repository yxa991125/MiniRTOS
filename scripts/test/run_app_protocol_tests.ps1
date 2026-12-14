Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
$root=(Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
. "$root/scripts/lib/app_serial.ps1"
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
try {
    Check 'protected-banner-requires-exact-complete-line-not-a-substring' {
        foreach($mode in @('protected-reference')) {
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
        Require ((Convert-AppSerialLine " PONG `r" -Mode protected-reference) -ceq ' PONG ') 'Meaningful spaces were removed'
        Require ((Convert-AppSerialLine "PONG`r" -Mode protected-reference) -ceq 'PONG') 'CRLF line failed'
    }
    foreach($case in @(@{name='nul';text="PO`0NG"},@{name='escape';text="PONG$([char]27)"},@{name='tab';text="PO`tNG"},
        @{name='embedded-CR';text="PO`rNG"},@{name='double-CR';text="PONG`r`r"},@{name='LF';text="PONG`n"},
        @{name='DEL';text="PONG$([char]127)"},@{name='high-byte';text="PONG$([char]128)"})){
        Check "strict-reject-$($case.name)" {Reject {Convert-AppSerialLine $case.text -Mode protected-reference} 'APP_SERIAL_PROTOCOL'}
    }
    Check 'trusted-line-normalization-retained' {
        Require ((Convert-AppSerialLine " PO`0NG `r" -Style soak) -ceq 'PONG') 'Trusted soak normalization changed'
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
        Reject {Convert-AppSerialLine $raw -Mode protected-reference} 'APP_SERIAL_PROTOCOL'
        $record=Get-Content -LiteralPath "$run/raw.jsonl" -Raw -Encoding UTF8|ConvertFrom-Json
        Require ($record.text -ceq "PO`0NG`r" -and $record.phase -eq 'rx-line') 'Raw decoded value was cleaned'
    }
    Check 'writes-attempt-versus-local-completion' {
        $writer=[pscustomobject]@{Encoding=[Text.Encoding]::ASCII;Writes=[Collections.Generic.List[string]]::new()}
        $writer | Add-Member ScriptMethod Write {param($text) $this.Writes.Add($text)}
        Write-AppSerialCommand $writer "$run/tx.jsonl" app PING protected-reference
        Require ($writer.Writes.Count -eq 1 -and $writer.Writes[0] -ceq "PING`r`n") 'Wrong frame'
        $records=@(Get-Content -LiteralPath "$run/tx.jsonl" -Encoding UTF8|ForEach-Object {$_|ConvertFrom-Json})
        Require ($records.Count -eq 2 -and $records[0].phase -eq 'tx-attempt' -and $records[1].phase -eq 'tx-written') 'Write evidence conflated'
        Reject {Write-AppSerialCommand $writer "$run/invalid-tx.jsonl" app "PING`nCNC ABORT" protected-reference} 'Invalid or oversized'
        Require ($writer.Writes.Count -eq 1 -and !(Test-Path "$run/invalid-tx.jsonl")) 'Invalid command was written'
    }
    Check 'failed-write-is-not-local-completion' {
        $writer=[pscustomobject]@{Encoding=[Text.Encoding]::ASCII}
        $writer | Add-Member ScriptMethod Write {param($text) throw 'WRITE_FAILED'}
        Reject {Write-AppSerialCommand $writer "$run/failed-tx.jsonl" app PING protected-reference} 'WRITE_FAILED'
        $record=Get-Content -LiteralPath "$run/failed-tx.jsonl" -Raw -Encoding UTF8|ConvertFrom-Json
        Require ($record.phase -eq 'tx-attempt') 'Failed write became a completed write'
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
        foreach($mode in @('protected-reference')) {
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
    $files=@('scripts/lib/app_serial.ps1','scripts/lib/app_test_image.ps1',
        'scripts/lib/board_profiles.ps1','scripts/config/board_profiles.json','scripts/lib/firmware_identity.ps1',
        'scripts/build/flash_board.ps1','scripts/test/run_app_protocol_tests.ps1',
        'scripts/test/run_app_smoke.ps1','scripts/test/soak_default_app.ps1',
        'apps/app-protected-ref/src/command_worker.rs')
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
