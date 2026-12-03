param([Parameter(Mandatory=$true)][string]$BuildMeta,[string]$ReferenceBuildMeta)
Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
$root=(Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
. "$root/scripts/lib/app_framing.ps1"
$run=Join-Path $root ('runs/app-framing-tests/'+(Get-Date -Format 'yyyyMMdd-HHmmss')+'-'+[guid]::NewGuid().ToString('N').Substring(0,6))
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
    try{& $Body}catch{
        $nonceValidation=$Expected -ceq 'pattern' -and $_.FullyQualifiedErrorId -ceq 'ParameterArgumentValidationError,Get-AppFramingPlan'
        Require ($_.Exception.Message.Contains($Expected) -or $nonceValidation) "Wrong rejection: $_"
        $rejected=$true
    }
    Require $rejected 'Invalid transcript accepted'
}
function Plan {Get-AppFramingPlan -Nonce 001122}
function State([int]$Index){New-AppFramingState (Plan).cases[$Index]}
function Invoke-FramingCliControl([string]$Name,[string]$Arguments,[string]$Expected,[bool]$Constructor=$false){
    Check $Name {
        $script=(Join-Path $root 'scripts/test/run_app_smoke.ps1').Replace("'","''")
        $attempt="$run/$Name.device-attempt.txt"
        $code="`$ErrorActionPreference='Stop'; function global:probe-rs { throw 'OFFLINE_DEVICE_FORBIDDEN' }; "
        $code+="function global:Start-Process { throw 'OFFLINE_DEVICE_FORBIDDEN' }; "
        $code+="function global:New-Object { if (`$args -contains 'System.IO.Ports.SerialPort') { 'constructor-blocked' | Set-Content -LiteralPath '$attempt'; throw 'OFFLINE_DEVICE_FORBIDDEN' }; Microsoft.PowerShell.Utility\New-Object @args }; "
        $code+="& '$script' -Port OFFLINE_FORBIDDEN $Arguments"
        $info=[Diagnostics.ProcessStartInfo]::new()
        $info.FileName=Join-Path $PSHOME 'powershell.exe'
        $info.Arguments='-NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand '+[Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($code))
        $info.WorkingDirectory=$root;$info.UseShellExecute=$false;$info.CreateNoWindow=$true
        $info.RedirectStandardOutput=$true;$info.RedirectStandardError=$true
        $p=[Diagnostics.Process]::new();$p.StartInfo=$info
        try{
            [void]$p.Start();$stdout=$p.StandardOutput.ReadToEndAsync();$stderr=$p.StandardError.ReadToEndAsync()
            if(!$p.WaitForExit(20000)){$p.Kill();$p.WaitForExit();throw 'Offline smoke CLI timed out'}
            $out=$stdout.GetAwaiter().GetResult();$err=$stderr.GetAwaiter().GetResult()
            [IO.File]::WriteAllText("$run/$Name.stdout.log",$out)
            [IO.File]::WriteAllText("$run/$Name.stderr.log",$err)
            [IO.File]::WriteAllText("$run/$Name.command.txt",$code)
            Require ($p.ExitCode -ne 0 -and ($out+$err).Contains($Expected)) "CLI differs: $out $err"
            Require ((Test-Path -LiteralPath $attempt) -eq $Constructor) 'Unexpected device boundary'
        }finally{$p.Dispose()}
    }
}
try {
    Check 'plan-eight-unique-cases-and-fixed-contract' {
        $p=Plan
        Require ($p.cases.Count -eq 8 -and @($p.cases.id|Select-Object -Unique).Count -eq 8) 'Wrong cases'
        Require ($p.protocol -ceq 'app-framing-v1' -and $p.nonce -ceq '001122') 'Wrong identity'
        Require ($p.case_timeout_ms -eq 3000 -and $p.fragment_quiet_ms -eq 40 -and $p.final_quiet_ms -eq 80) 'Contract changed'
        foreach($case in $p.cases){foreach($f in $case.fragments){
            Require ($f.bytes -is [byte[]] -and $f.bytes.Length -gt 0 -and $f.bytes.Length -le 512) 'Bad byte fragment'
            Require ([Convert]::ToBase64String($f.bytes) -ceq $f.base64) 'Byte log differs'
        }}
    }
    Check 'max-192-is-187-byte-exact-echo-not-191' {
        $c=(Plan).cases[0]
        Require ($c.fragments[0].bytes.Length -eq 194 -and $c.expected[0].Length -eq 187) 'Boundary differs'
        Require ([Text.Encoding]::ASCII.GetString($c.fragments[0].bytes) -ceq "ECHO $($c.expected[0])`r`n") 'Payload differs'
    }
    Check 'overflows-have-exact-193-printable-prefix-and-discarded-tail' {
        $p=Plan
        Require ($p.cases[6].fragments[0].bytes[193] -eq 13) 'Not exactly 193 printable bytes'
        Require ($p.cases[7].fragments[0].bytes.Length -eq 193 -and $p.cases[7].fragments[1].bytes[0] -eq 80) 'Missing partial overflow or PING tail'
    }
    Check 'noise-is-original-00-7f-80-not-ascii-replacement' {
        $b=(Plan).cases[4].fragments[0].bytes
        Require ($b[1] -eq 0 -and $b[3] -eq 127 -and $b[5] -eq 128) 'Noise bytes replaced'
    }
    foreach($nonce in @('ABCDEF','00112','0011223',"00`n122")){
        Check ('reject-nonce-'+$checks.Count) {Reject {Get-AppFramingPlan -Nonce $nonce} 'pattern'}
    }
    foreach($i in 0..7){
        Check "case-$i-exact-business-replies" {
            $s=State $i
            if($s.Case.line_drops){$null=Receive-AppFramingLine $s 'ERR line_drop' $false}
            foreach($line in $s.Case.expected){$null=Receive-AppFramingLine $s ($line+"`r")}
            Require (Test-AppFramingComplete $s) 'Exact transcript incomplete'
        }
    }
    foreach($order in @('before','after')){
        Check "diagnostic-$order-reliable-no-global-order-assumption" {
            $s=State 6
            if($order -eq 'before'){$null=Receive-AppFramingLine $s 'ERR line_drop'}
            $null=Receive-AppFramingLine $s $s.Case.expected[0]
            if($order -eq 'after'){
                Require (!(Test-AppFramingComplete $s)) 'Missing drop accepted'
                $null=Receive-AppFramingLine $s 'ERR line_drop'
            }
            Require (Test-AppFramingComplete $s) 'Independent channel ordering failed'
        }
    }
    Check 'duplicates-poison-and-remain-poisoned' {
        $s=State 0;$null=Receive-AppFramingLine $s $s.Case.expected[0]
        Reject {Receive-AppFramingLine $s $s.Case.expected[0]} 'duplicate'
        Reject {Receive-AppFramingLine $s 'health: uptime=1ms'} 'poisoned'
        Require (!(Test-AppFramingComplete $s)) 'Poisoned state complete'
    }
    Check 'coalesced-out-of-order-is-not-skipped' {$s=State 2;Reject {Receive-AppFramingLine $s $s.Case.expected[1]} 'out-of-order'}
    Check 'reply-before-LF-is-refused' {$s=State 1;Reject {Receive-AppFramingLine $s $s.Case.expected[0] $false} 'before terminating LF'}
    Check 'discarded-tail-cannot-produce-PONG' {$s=State 7;Reject {Receive-AppFramingLine $s PONG} 'Unexpected'}
    Check 'unexpected-and-duplicate-drop-are-refused' {
        $s=State 0;Reject {Receive-AppFramingLine $s 'ERR line_drop'} 'line_drop'
        $s=State 6;$null=Receive-AppFramingLine $s 'ERR line_drop';Reject {Receive-AppFramingLine $s 'ERR line_drop'} 'line_drop'
    }
    foreach($bad in @("bad`0line",'boot ok','MPU_FAULT pid=1','fault: crash','health_fault: bad','ERR outcome_unknown','')){
        Check ('unrelated-or-corrupt-reply-'+$checks.Count) {$s=State 0;Reject {Receive-AppFramingLine $s $bad} 'APP_FRAMING:'}
    }
    Check 'health-background-does-not-complete-or-attest-health' {
        $s=State 0
        foreach($line in @('health: unavailable uptime=1ms','diag: task pid=1 unavailable','health_task pid=1')){
            Require ((Receive-AppFramingLine $s $line) -ceq 'background-unaccepted') 'Wrong classification'
        }
        Require ($s.Background -eq 3 -and !(Test-AppFramingComplete $s)) 'Background consumed reply'
    }
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Text;
public sealed class FramingSerialDouble {
    public int ReadTimeout = 777;
    public Encoding Encoding = System.Text.Encoding.GetEncoding(28591);
    public string[][] Fragments, Replies;
    public bool[] Drops;
    public int Writes, FailAt, DuplicateCase=-1, MissingCase=-1, TimeoutDelayMs=2;
    private int current, part;
    private Queue<string> lines = new Queue<string>();
    public void Write(byte[] bytes, int offset, int count) {
        Writes++;
        if (Writes == FailAt) throw new System.IO.IOException("WRITE_FAILED");
        if (Convert.ToBase64String(bytes,offset,count) != Fragments[current][part]) throw new Exception("WRONG_BYTES");
        if (part == 0 && Drops[current]) lines.Enqueue("ERR line_drop\r");
        part++;
        if (part == Fragments[current].Length) {
            if (current != MissingCase) foreach(var reply in Replies[current]) lines.Enqueue(reply+"\r");
            if (current == DuplicateCase) lines.Enqueue(Replies[current][0]+"\r");
            current++; part=0;
        }
    }
    public string ReadLine() {
        if(lines.Count > 0) return lines.Dequeue();
        System.Threading.Thread.Sleep(TimeoutDelayMs);
        throw new TimeoutException();
    }
}
'@
    $originalPlan=(Get-Command Get-AppFramingPlan).ScriptBlock
    function FakeSerial($Plan){
        $fake=[FramingSerialDouble]::new()
        $fake.Fragments=[string[][]]@($Plan.cases|ForEach-Object {,@($_.fragments.base64)})
        $fake.Replies=[string[][]]@($Plan.cases|ForEach-Object {,@($_.expected)})
        $fake.Drops=[bool[]]@($Plan.cases|ForEach-Object {$_.line_drops -gt 0})
        return $fake
    }
    foreach($mode in @('success','write-failure','duplicate','missing','quiet-timeout')){
        Check "orchestration-$mode-restores-timeout-and-stops-without-replay" {
            $script:TestPlan=& $originalPlan -Nonce 001122
            $fake=FakeSerial $script:TestPlan
            switch($mode){
                'write-failure' {$fake.FailAt=2}
                'duplicate' {$fake.DuplicateCase=0}
                'missing' {$fake.MissingCase=0;$script:TestPlan.case_timeout_ms=30}
                'quiet-timeout' {$fake.TimeoutDelayMs=100;$script:TestPlan.case_timeout_ms=90}
            }
            $folder=Join-Path $run $mode;[void][IO.Directory]::CreateDirectory($folder)
            try {
                Set-Item Function:Get-AppFramingPlan {return $script:TestPlan}
                if($mode -eq 'success'){
                    $r=Invoke-AppFramingValidation $fake $folder "$folder/serial.jsonl"
                    Require ($r.passed -and $r.cases -eq 8 -and $fake.Writes -eq 12) 'Full orchestration differs'
                }else{
                    $expected=if($mode -eq 'write-failure'){'WRITE_FAILED'}elseif($mode -in @('missing','quiet-timeout')){'deadline'}else{'duplicate'}
                    Reject {Invoke-AppFramingValidation $fake $folder "$folder/serial.jsonl"} $expected
                    Require ($fake.Writes -eq $(if($mode -eq 'write-failure'){2}else{1})) 'Continued or replayed after failure'
                }
                $r=Get-Content "$folder/framing-result.json" -Raw -Encoding UTF8|ConvertFrom-Json
                Require ($r.passed -eq ($mode -eq 'success') -and !$r.isolation_verified -and !$r.timing_verified -and !$r.complete_goal) 'Overstated result'
                Require ($fake.ReadTimeout -eq 777) 'Serial timeout not restored'
                $wire=@(Get-Content "$folder/serial.jsonl" -Encoding UTF8|ForEach-Object {$_|ConvertFrom-Json})
                Require (@($wire|Where-Object {$_.phase -ceq 'framing-tx-attempt'}).Count -eq $fake.Writes) 'Attempts lost'
                Require (@($wire|Where-Object {$_.phase -ceq 'framing-tx-written'}).Count -eq ($fake.Writes-$(if($mode -eq 'write-failure'){1}else{0}))) 'Failed write marked completed'
            }finally{Set-Item Function:Get-AppFramingPlan $originalPlan}
        }
    }
    $normal=(Resolve-Path -LiteralPath $BuildMeta).Path.Replace("'","''")
    Invoke-FramingCliControl 'framing-trusted-rejected-before-device' '-Board f411-nucleo -FramingValidation' 'requires protected-app'
    Invoke-FramingCliControl 'framing-missing-receipt-before-device' '-Board f411-nucleo -Mode protected-app -FramingValidation' 'requires -BuildMeta'
    Invoke-FramingCliControl 'framing-wrong-board-before-device' '-Board f103c8-bluepill -Mode protected-app -FramingValidation' 'requires f411'
    Invoke-FramingCliControl 'framing-normal-constructor-boundary' "-Board f411-nucleo -Mode protected-app -BuildMeta '$normal' -FramingValidation" 'OFFLINE_DEVICE_FORBIDDEN' $true
    Invoke-FramingCliControl 'trusted-default-constructor-boundary' '-Board f411-nucleo' 'OFFLINE_DEVICE_FORBIDDEN' $true
    Check 'reference-plan-keeps-eight-cases-and-exact-unsupported-reply' {
        $p=Get-AppFramingPlan -Nonce 001122 -Mode protected-reference
        Require ($p.mode -ceq 'protected-reference' -and $p.cases.Count -eq 8) 'Reference framing identity'
        Require ($p.cases[5].expected[3] -ceq 'ERR unsupported' -and (Plan).cases[5].expected[3] -ceq 'ERR cnc') 'CNC scope leaked between modes'
        foreach($case in $p.cases){$s=New-AppFramingState $case;foreach($line in $case.expected){[void](Receive-AppFramingLine $s $line)}
            if($case.line_drops){[void](Receive-AppFramingLine $s 'ERR line_drop')}
            Require (Test-AppFramingComplete $s) 'Reference framing incomplete'
        }
        $s=New-AppFramingState $p.cases[5]
        foreach($line in @('ERR unknown','ERR led','ERR pwm')){[void](Receive-AppFramingLine $s $line)}
        Reject {Receive-AppFramingLine $s 'ERR cnc'} 'Unexpected'
    }
    Check 'reference-orchestration-preserves-mode-and-writes' {
        $script:TestPlan=& $originalPlan -Nonce 001122 -Mode protected-reference
        $fake=FakeSerial $script:TestPlan
        $folder=Join-Path $run 'reference-success';[void][IO.Directory]::CreateDirectory($folder)
        try {
            Set-Item Function:Get-AppFramingPlan {return $script:TestPlan}
            $r=Invoke-AppFramingValidation $fake $folder "$folder/serial.jsonl" -Mode protected-reference
            Require ($r.passed -and $r.mode -ceq 'protected-reference' -and $fake.Writes -eq 12) 'Reference orchestration differs'
            $result=Get-Content -Raw -Encoding UTF8 -LiteralPath "$folder/framing-result.json"|ConvertFrom-Json
            Require ($result.mode -ceq 'protected-reference' -and !$result.complete_goal) 'Reference result identity/claim differs'
        } finally {Set-Item Function:Get-AppFramingPlan $originalPlan}
    }
    Invoke-FramingCliControl 'framing-reference-no-receipt' '-Board f411-nucleo -Mode protected-reference -FramingValidation' 'requires -BuildMeta'
    if($ReferenceBuildMeta) {
        $reference=(Resolve-Path -LiteralPath $ReferenceBuildMeta).Path.Replace("'","''")
        Invoke-FramingCliControl 'framing-reference-constructor-boundary' "-Board f411-nucleo -Mode protected-reference -BuildMeta '$reference' -FramingValidation" 'OFFLINE_DEVICE_FORBIDDEN' $true
        Invoke-FramingCliControl 'framing-reference-cannot-use-role7' "-Board f411-nucleo -Mode protected-reference -BuildMeta '$normal' -FramingValidation" 'does not match selection'
    }
    foreach($mode in @('protected-app','protected-reference')) {
        Check "maxline-$mode-is-distinct-clean-192-contract" {
            $p=Get-AppFramingPlan -Nonce 001122 -Mode $mode -MaxLegalOnly
            Require ($p.protocol -ceq 'app-maxline-v1' -and $p.mode -ceq $mode -and $p.cases.Count -eq 1) 'Maxline identity/count'
            $c=$p.cases[0]
            Require ($c.id -ceq 'max-192' -and $c.fragments.Count -eq 1 -and $c.fragments[0].bytes.Length -eq 194 -and
                $c.expected.Count -eq 1 -and $c.expected[0].Length -eq 187 -and $c.line_drops -eq 0) 'Maxline bytes/drops'
            Require ($p.case_timeout_ms -eq 3000 -and $p.fragment_quiet_ms -eq 40 -and $p.final_quiet_ms -eq 80) 'Maxline changed deadlines'
            $s=New-AppFramingState $c
            Reject {Receive-AppFramingLine $s 'ERR line_drop'} 'Unexpected'
            Require (!(Test-AppFramingComplete $s)) 'Unexpected drop accepted'
        }
    }
    foreach($scenario in @('success','write-failure','duplicate','missing','quiet-timeout')) {
        Check "maxline-$scenario-stops-and-does-not-claim-full-framing" {
            $script:TestPlan=& $originalPlan -Nonce 001122 -Mode protected-reference -MaxLegalOnly
            $fake=FakeSerial $script:TestPlan
            switch($scenario) {
                'write-failure' {$fake.FailAt=1}
                'duplicate' {$fake.DuplicateCase=0}
                'missing' {$fake.MissingCase=0;$script:TestPlan.case_timeout_ms=30}
                'quiet-timeout' {$fake.TimeoutDelayMs=100;$script:TestPlan.case_timeout_ms=90}
            }
            $folder=Join-Path $run ('maxline-'+$scenario);[void][IO.Directory]::CreateDirectory($folder)
            try {
                Set-Item Function:Get-AppFramingPlan {return $script:TestPlan}
                if($scenario -eq 'success') {
                    $answer=Invoke-AppFramingValidation $fake $folder "$folder/serial.jsonl" -Mode protected-reference -MaxLegalOnly
                    Require ($answer.passed -and $answer.cases -eq 1 -and $answer.protocol -ceq 'app-maxline-v1') 'Maxline result scope'
                    Reject {Invoke-AppFramingValidation $fake $folder "$folder/serial.jsonl" -Mode protected-reference -MaxLegalOnly} 'overwrite'
                } else {
                    $expected=if($scenario -eq 'write-failure'){'WRITE_FAILED'}elseif($scenario -in @('missing','quiet-timeout')){'deadline'}else{'duplicate'}
                    Reject {Invoke-AppFramingValidation $fake $folder "$folder/serial.jsonl" -Mode protected-reference -MaxLegalOnly} $expected
                }
                Require ($fake.Writes -eq 1 -and $fake.ReadTimeout -eq 777) 'Maxline replay/timeout restore'
                Require (!(Test-Path "$folder/framing-result.json") -and !(Test-Path "$folder/framing-plan.json")) 'Partial case mislabeled as framing'
                $result=Get-Content "$folder/maxline-result.json" -Raw -Encoding UTF8|ConvertFrom-Json
                Require ($result.protocol -ceq 'app-maxline-v1' -and $result.passed -eq ($scenario -eq 'success') -and
                    !$result.isolation_verified -and !$result.timing_verified -and !$result.complete_goal) 'Overstated maxline result'
            } finally {Set-Item Function:Get-AppFramingPlan $originalPlan}
        }
    }
    Invoke-FramingCliControl 'maxline-trusted-rejected-before-device' '-Board f411-nucleo -MaxLineValidation' 'requires ordinary'
    Invoke-FramingCliControl 'maxline-framing-conflict-before-device' '-Board f411-nucleo -Mode protected-reference -MaxLineValidation -FramingValidation' 'cannot be combined'
    Invoke-FramingCliControl 'maxline-timing-rejected-before-device' '-Board f411-nucleo -Mode protected-reference-timing -MaxLineValidation' 'requires ordinary'
    Invoke-FramingCliControl 'maxline-receipt-required-before-device' '-Board f411-nucleo -Mode protected-reference -MaxLineValidation' 'requires -BuildMeta'
    if($ReferenceBuildMeta) {
        Invoke-FramingCliControl 'maxline-reference-constructor-boundary' "-Board f411-nucleo -Mode protected-reference -BuildMeta '$reference' -MaxLineValidation" 'OFFLINE_DEVICE_FORBIDDEN' $true
    }
    $completed=$true
} finally {
    if(!$completed -and $Error.Count -gt 0){$Error[0]|Out-String|Set-Content -LiteralPath "$run/failure.log" -Encoding UTF8}
    $files=@('scripts/lib/app_framing.ps1','scripts/lib/app_serial.ps1','scripts/lib/app_test_image.ps1',
        'scripts/lib/board_profiles.ps1','scripts/lib/firmware_identity.ps1','scripts/config/board_profiles.json',
        'scripts/build/flash_board.ps1','scripts/test/run_app_smoke.ps1','scripts/test/run_app_framing_tests.ps1',
        'src/app_protocol.rs','src/rx_worker.rs','src/command_worker.rs')
    $hashes=@(foreach($path in $files){
        $source=Join-Path $root $path;$dest=Join-Path $run ('source/'+$path)
        [void][IO.Directory]::CreateDirectory((Split-Path $dest));Copy-Item -LiteralPath $source -Destination $dest
        [ordered]@{path=$path;sha256=(Get-FileHash -LiteralPath $source).Hash}
    })
    $hashes | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath "$run/source_hashes.json" -Encoding UTF8
    [ordered]@{completed=$completed;passed=@($checks|Where-Object passed).Count;failed=@($checks|Where-Object {!$_.passed}).Count;
        checks=@($checks);hardware_access=$false;firmware_executed=$false;serial_port_opened=$false;
        scripted_tool_transcripts_only=$true;normal_app_accepted=$false;full_goal_complete=$false} |
        ConvertTo-Json -Depth 7 | Set-Content -LiteralPath "$run/result.json" -Encoding UTF8
    Write-Host "Artifacts: $run"
}
