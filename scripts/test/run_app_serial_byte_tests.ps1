Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
$root=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
. (Join-Path $root 'scripts/lib/app_serial.ps1')
$run=Join-Path $root ('runs/app-serial-byte-tests/'+(Get-Date -Format 'yyyyMMdd-HHmmss')+'-'+[guid]::NewGuid().ToString('N').Substring(0,6))
$null=New-Item -ItemType Directory -Path $run
$inputs=@{}
foreach($name in @('scripts/lib/app_serial.ps1','scripts/lib/app_serial_bytes.cs','scripts/test/run_app_serial_byte_tests.ps1')){$inputs[$name]=(Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $root $name)).Hash}
Add-Type -Path (Join-Path $root 'scripts/lib/app_serial_bytes.cs')
$checks=[Collections.Generic.List[string]]::new()
function Require($value,[string]$message){if(!$value){throw $message}}
function Reject([scriptblock]$body){$caught=$false;try{& $body}catch{$caught=$true};Require $caught 'Invalid byte-reader operation accepted'}
class ByteSerial {
    [bool]$IsOpen=$true
    [int]$ReadTimeout=50
    [int]$BytesToRead=0
    [int]$Calls=0
    [Text.Encoding]$Encoding=[Text.Encoding]::GetEncoding(28591)
    [Collections.Generic.Queue[object]]$Chunks=[Collections.Generic.Queue[object]]::new()
    [byte[]]$Current
    [int]$At=0
    [int]Read([byte[]]$out,[int]$offset,[int]$length){
        $this.Calls++
        if($null -eq $this.Current){
            if($this.Chunks.Count -eq 0){throw [TimeoutException]::new()}
            $next=$this.Chunks.Dequeue()
            if($null -eq $next){throw [TimeoutException]::new()}
            $this.Current=[byte[]]$next;$this.At=0
        }
        $n=[Math]::Min($length,$this.Current.Length-$this.At)
        [Array]::Copy($this.Current,$this.At,$out,$offset,$n)
        $this.At+=$n
        $this.BytesToRead=[Math]::Max(0,$this.BytesToRead-$n)
        if($this.At -eq $this.Current.Length){$this.Current=$null}
        return $n
    }
    [string]ReadLine(){return 'legacy' + "`r"}
    [string]ReadExisting(){throw 'Byte reader must not mix ReadExisting'}
}
function Open-Case([string]$name){
    $folder=Join-Path $run $name
    $null=New-Item -ItemType Directory -Path $folder
    $path=Join-Path $folder 'serial.jsonl'
    $serial=[ByteSerial]::new()
    Open-AppSerialLog $path
    Open-AppSerialByteCapture $serial $path
    return [pscustomobject]@{Serial=$serial;Path=$path;Folder=$folder}
}
function Close-Case($case){Close-AppSerialByteCapture $case.Serial (Join-Path $case.Folder 'byte-capture.json');Close-AppSerialLog $case.Path}
function Read-TestLine($case){
    for($attempt=0;$attempt -lt 10;$attempt++) {
        try{return Read-AppSerialLine $case.Serial $case.Path}catch [TimeoutException] {}
    }
    throw 'Scripted test did not finish a line within ten reads'
}
try {
    $wire=[Text.Encoding]::GetEncoding(28591).GetBytes("STAT value=1`r`nTASK value=2`r`n")
    for($split=0;$split -le $wire.Length;$split++){
        $buffer=[CortexOSSerialByteBuffer]::new()
        $prefix=[byte[]]::new($split);[Array]::Copy($wire,0,$prefix,0,$split)
        $buffer.Append($prefix,$prefix.Length)
        $lines=[Collections.Generic.List[string]]::new()
        while($null -ne ($line=$buffer.NextLine())){$lines.Add($line)}
        $suffix=[byte[]]::new($wire.Length-$split);[Array]::Copy($wire,$split,$suffix,0,$suffix.Length)
        $buffer.Append($suffix,$suffix.Length)
        while($null -ne ($line=$buffer.NextLine())){$lines.Add($line)}
        Require ($lines.Count -eq 2 -and $lines[0] -ceq "STAT value=1`r" -and $lines[1] -ceq "TASK value=2`r" -and $buffer.Pending -eq 0) 'Split/CRLF changed bytes'
    }
    $checks.Add('every-fragment-and-CRLF-boundary')
    $buffer=[CortexOSSerialByteBuffer]::new();$all=[byte[]](0..255);$buffer.Append($all,256)
    $line=$buffer.NextLine();Require ([Text.Encoding]::GetEncoding(28591).GetByteCount($line) -eq 10) 'LF delimiter changed'
    $tail=$buffer.TakeTail();Require ($tail.Length -eq 245 -and [int][char]$tail[244] -eq 255) 'Latin1 byte preservation'
    $checks.Add('all-256-byte-values-preserved')
    $buffer=[CortexOSSerialByteBuffer]::new();$buffer.Append([byte[]]::new(65536),65536)
    Reject {$buffer.Append([byte[]]@(1),1)};Require ($buffer.Pending -eq 65536) 'Overflow changed pending prefix'
    Reject {$buffer.Append([byte[]]@(1),2)}
    $checks.Add('buffer-and-count-limits-refuse-without-discard')
    $case=Open-Case 'timeout'
    try {
        $case.Serial.Chunks.Enqueue([Text.Encoding]::ASCII.GetBytes('STAT par'))
        $case.Serial.Chunks.Enqueue($null)
        Reject {Read-AppSerialLine $case.Serial $case.Path}
        Require ($case.Serial.ReadTimeout -eq 50 -and $script:AppSerialByteReaders[$case.Serial].Buffer.Pending -eq 8) 'Timeout lost prefix or changed timeout'
        $case.Serial.Chunks.Enqueue([Text.Encoding]::ASCII.GetBytes("tial`r`n`n"))
        Require ((Read-TestLine $case) -ceq "STAT partial`r") 'Resumed line changed'
        Require ((Read-TestLine $case) -ceq '') 'Empty line lost'
        Require ($case.Serial.ReadTimeout -eq 50) 'Original timeout not restored'
    } finally {Close-Case $case}
    $checks.Add('timeout-prefix-resumes-without-renewing-caller-deadline')
    $case=Open-Case 'startup'
    try {
        $case.Serial.Chunks.Enqueue([Text.Encoding]::ASCII.GetBytes('old'))
        Reject {Read-AppSerialLine $case.Serial $case.Path}
        $case.Serial.Chunks.Enqueue([Text.Encoding]::ASCII.GetBytes('tail'));$case.Serial.BytesToRead=4
        $state=New-AppSerialStartup -Mode protected-reference
        $challenge=Start-AppSerialAdmission $state $case.Serial $case.Path
        Require ($state.Closed -and $state.QuarantinedTailBytes -eq 7 -and $challenge.StartsWith('ECHO admit-')) 'Startup prefix not isolated'
        Require ($script:AppSerialByteReaders[$case.Serial].Buffer.Pending -eq 0) 'Startup pending prefix remains'
    } finally {Close-Case $case}
    $checks.Add('startup-tail-is-captured-and-quarantined-once')
    $case=Open-Case 'control'
    try {
        $case.Serial.Chunks.Enqueue([byte[]]@(65,0,66,13,10))
        $line=Read-AppSerialLine $case.Serial $case.Path
        Reject {Convert-AppSerialLine $line -Mode protected-reference}
        $row=Get-Content -Encoding UTF8 -LiteralPath $case.Path -TotalCount 1 | ConvertFrom-Json
        Require ([Convert]::FromBase64String($row.text)[1] -eq 0) 'Rejected control byte not preserved'
    } finally {Close-Case $case}
    $checks.Add('invalid-control-logged-before-strict-refusal')
    $case=Open-Case 'ownership'
    try {
        Reject {Open-AppSerialByteCapture $case.Serial $case.Path}
        Reject {Read-AppSerialLine $case.Serial (Join-Path $run 'wrong.jsonl')}
        Require ($case.Serial.Calls -eq 0) 'Wrong owner consumed bytes'
        $script:AppSerialByteReaders[$case.Serial].Offset=[long]1048576
        Reject {Read-AppSerialLine $case.Serial $case.Path}
        Require ($case.Serial.Calls -eq 0) 'Byte limit read extra input'
    } finally {Close-Case $case}
    $checks.Add('exclusive-owner-path-and-capture-budget')
    $legacy=[ByteSerial]::new();$path=Join-Path $run 'legacy.jsonl';Open-AppSerialLog $path
    try{Require ((Read-AppSerialLine $legacy $path) -ceq "legacy`r" -and $legacy.Calls -eq 0) 'Legacy ReadLine changed'}finally{Close-AppSerialLog $path}
    $checks.Add('default-ReadLine-unchanged')
    foreach($name in $inputs.Keys){Require ((Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $root $name)).Hash -ceq $inputs[$name]) 'Consumed byte-reader source changed'}
    [ordered]@{status='passed';checks=@($checks.ToArray());fragment_cases=($wire.Length+1);hardware_access=$false;inputs=$inputs} |
        ConvertTo-Json -Depth 6 | Set-Content -Encoding UTF8 -LiteralPath (Join-Path $run 'result.json')
    Write-Output ('Passed '+$checks.Count+' checks; artifacts: '+$run)
} catch {
    [ordered]@{status='failed';error=$_.Exception.Message;checks=@($checks.ToArray());hardware_access=$false;inputs=$inputs} |
        ConvertTo-Json -Depth 6 | Set-Content -Encoding UTF8 -LiteralPath (Join-Path $run 'result.json')
    throw
}
