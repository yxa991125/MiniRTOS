param()
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$run = Join-Path $root ('runs/fault-matrix-output-tests/{0}-{1}' -f (Get-Date -Format 'yyyyMMdd-HHmmss'),([guid]::NewGuid().ToString('N').Substring(0,6)))
$null = New-Item -ItemType Directory -Path $run
$runner = Join-Path $root 'scripts/test/run_qemu_mpu.ps1'
$tokens = $null; $errors = $null
$ast = [System.Management.Automation.Language.Parser]::ParseFile($runner,[ref]$tokens,[ref]$errors)
if($errors.Count){throw 'QEMU runner parse failed'}
$functions = @($ast.FindAll({param($node) $node -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $node.Name -eq 'Test-FaultMatrixOutput'},$true))
if($functions.Count -ne 1){throw 'Exactly one receipt validator required'}
Invoke-Expression $functions[0].Extent.Text
$results = New-Object System.Collections.Generic.List[object]
function Check([string]$Name,[string]$Text,[int]$Index,[bool]$Expected){
    $actual = Test-FaultMatrixOutput $Text $Index
    $results.Add([ordered]@{name=$Name;index=$Index;expected=$Expected;actual=$actual;passed=($actual -eq $Expected)})
    if($actual -ne $Expected){throw "Receipt assertion failed: $Name"}
}
function Sample([int]$Index){
    $names=@('usage','guard-stack','table-held','logger-held','uart-disabled','uart-busy','thread-msp','handler-msp','bus-precise','stale-addresses',
        'sp-wrap','sp-unaligned','basic-tail','fp-tail','bad-return-basic','bad-return-fp')
    $trusted=if($Index -in @(2,3,6,7,8)){'true'}else{'false'}
    $exception=if($Index -eq 8){5}elseif($Index -in @(2,3,6,7)){3}elseif($Index -eq 1){4}else{6}
    $cfsr=if($Index -eq 8){'0x8200'}elseif($Index -eq 1){'0x10'}else{'0x10000'}
    $hfsr=if($Index -in @(2,3,6,7)){'0x40000000'}else{'0x0'}
    $flags=@(19,3,1,17,19,19,0,1,25,19,3,3,3,3,3,3)[$Index]
    $pc=if($Index -in @(1,2,6,7) -or $Index -ge 10){'false'}else{'true'}
    $counts=if($Index -eq 4){'calls=1 polls=0 writes=0'}elseif($Index -eq 5){'calls=1 polls=4194304 writes=0'}else{'calls=20 polls=220 writes=200'}
    $rows=@("FAULT_MATRIX_ARMED index=$Index name=$($names[$Index]) trusted=$trusted watchdog=false")
    if($Index -in @(6,7)){
        $exc=if($Index -eq 6){'0xfffffff9'}else{'0xfffffff1'}
        $active=if($Index -eq 6){0}else{32}
        $rows+="FAULT_MSP_REBASE_RESULT index=$Index original_frame=0x2001e0e0 exc_return=$exc sampled_msp=0x2001ff00 linked_top=0x20020000 active_irq=$active valid=true"
    }
    if($Index -eq 8){$rows+='FAULT_BUS_RESULT target=0x60000000 pc=0x8002000 exception=5 cfsr=0x8200 bfar_valid=true mmfar_valid=false real_load=true valid=true'}
    if($Index -eq 9){$rows+='FAULT_STALE_RESULT raw_mmfar=0xdeadbee0 raw_bfar=0xbaadf00c published_mmfar=0 published_bfar=0 address_flags=0 valid=true'}
    if($Index -ge 10){
        $sp=@('0xfffffffc','0x20017fe1','0x20017fe4','0x20017f9c','0x20017fe0','0x20017fe0')[$Index-10]
        $er=@('0xfffffffd','0xfffffffd','0xfffffffd','0xffffffed','0xfffffff5','0xffffffe5')[$Index-10]
        $rows+="FAULT_CONTEXT_RESULT index=$Index original_sp=0x20017fe0 supplied_sp=$sp original_return=0xfffffffd supplied_return=$er original_pc=0x8002000 trusted_injection=true pc_known=false valid=true"
    }
    $rows+="FAULT_MATRIX_RESULT index=$Index name=$($names[$Index]) exception=$exception cfsr=$cfsr hfsr=$hfsr valid_flags=$flags pc_known=$pc $counts record_bytes=76 tick=0 feeds=0 diagnostic_returned=true immutable=true valid=true"
    return ($rows -join "`r`n")+"`r`n"
}
$exitCode=2
try{
    foreach($i in 0..15){
        $text=Sample $i
        Check "canonical-$i" $text $i $true
        Check "foreign-selector-$i" $text (($i+1)%16) $false
        Check "duplicate-receipt-$i" ($text+$text) $i $false
        Check "missing-armed-$i" ($text -replace '(?m)^FAULT_MATRIX_ARMED[^\r\n]*\r?\n','') $i $false
        Check "tick-advanced-$i" ($text.Replace('tick=0','tick=1')) $i $false
        Check "feed-advanced-$i" ($text.Replace('feeds=0','feeds=1')) $i $false
        Check "record-overwritten-$i" ($text.Replace('immutable=true','immutable=false')) $i $false
        Check "diagnostic-not-returned-$i" ($text.Replace('diagnostic_returned=true','diagnostic_returned=false')) $i $false
        Check "unexpected-business-$i" ($text+"APP continued`r`n") $i $false
        Check "unvalidated-bus-marker-$i" ($text+"FAULT_BUS_RESULT invalid`r`n") $i $false
        Check "unvalidated-stale-marker-$i" ($text+"FAULT_STALE_RESULT invalid`r`n") $i $false
        Check "unvalidated-rebase-marker-$i" ($text+"FAULT_MSP_REBASE_RESULT invalid`r`n") $i $false
        Check "unvalidated-context-marker-$i" ($text+"FAULT_CONTEXT_RESULT invalid`r`n") $i $false
        Check "unvalidated-nmi-marker-$i" ($text+"FAULT_NMI_RESULT invalid`r`n") $i $false
    }
    $bus=Sample 8
    foreach($pair in @(
        @('target=0x60000000','target=0x60000004'),
        @('pc=0x8002000','pc=0x8002001'),
        @('pc=0x8002000','pc=0x20000000'),
        @('pc=0x8002000','pc=0x8080000'),
        @('exception=5','exception=3'),
        @('cfsr=0x8200','cfsr=0x200'),
        @('bfar_valid=true','bfar_valid=false'),
        @('mmfar_valid=false','mmfar_valid=true'),
        @('real_load=true','real_load=false'),
        @('valid_flags=25','valid_flags=17'),
        @('trusted=true','trusted=false')
    )){Check ('bus-reject-'+$pair[1]) ($bus.Replace($pair[0],$pair[1])) 8 $false}
    Check 'missing-bus-marker' ($bus -replace '(?m)^FAULT_BUS_RESULT[^\r\n]*\r?\n','') 8 $false
    $stale=Sample 9
    foreach($pair in @(
        @('raw_mmfar=0xdeadbee0','raw_mmfar=0x0'),
        @('raw_bfar=0xbaadf00c','raw_bfar=0x0'),
        @('published_mmfar=0','published_mmfar=3735928544'),
        @('published_bfar=0','published_bfar=3131961356'),
        @('address_flags=0','address_flags=12'),
        @('valid_flags=19','valid_flags=31'),
        @('trusted=false','trusted=true')
    )){Check ('stale-reject-'+$pair[1]) ($stale.Replace($pair[0],$pair[1])) 9 $false}
    Check 'missing-stale-marker' ($stale -replace '(?m)^FAULT_STALE_RESULT[^\r\n]*\r?\n','') 9 $false
    foreach($i in 10..15){
        $text=Sample $i
        $line=[regex]::Match($text,'(?m)^FAULT_CONTEXT_RESULT[^\r\n]*').Value
        Check "missing-context-$i" ($text.Replace($line+"`r`n",'')) $i $false
        Check "duplicate-context-$i" ($text+$line+"`r`n") $i $false
        foreach($pair in @(
            @('original_sp=0x20017fe0','original_sp=0x20016018'),
            @('original_sp=0x20017fe0','original_sp=0x20017fe8'),
            @('original_sp=0x20017fe0','original_sp=0x20017fdc'),
            @('original_return=0xfffffffd','original_return=0xffffffed'),
            @('original_pc=0x8002000','original_pc=0x8002001'),
            @('original_pc=0x8002000','original_pc=0x20000000'),
            @('original_pc=0x8002000','original_pc=0x8080000'),
            @('trusted_injection=true','trusted_injection=false'),
            @('pc_known=false','pc_known=true'),
            @('valid_flags=3','valid_flags=19')
        )){Check ("context-$i-reject-"+$pair[1]) ($text.Replace($pair[0],$pair[1])) $i $false}
        Check "wrong-supplied-sp-$i" ($text -replace 'supplied_sp=0x[0-9a-f]+','supplied_sp=0x0') $i $false
        Check "wrong-supplied-return-$i" ($text -replace 'supplied_return=0x[0-9a-f]+','supplied_return=0x0') $i $false
        Check "foreign-context-index-$i" ($text.Replace("FAULT_CONTEXT_RESULT index=$i ",'FAULT_CONTEXT_RESULT index=0 ')) $i $false
        Check "oversize-context-address-$i" ($text -replace 'supplied_sp=0x[0-9a-f]+','supplied_sp=0x100000000') $i $false
    }
    Check 'index-low' (Sample 0) -1 $false
    Check 'index-high' (Sample 15) 19 $false
    $nmiRows=@('FAULT_MATRIX_ARMED index=18 name=nmi-published trusted=false watchdog=false',
        'FAULT_NMI_ARMED index=18 parent_exception=6 record_ready=true words=18 primask=1 test_observer=true',
        'FAULT_NMI_RESULT index=18 exception=2 parent_exception=6 exc_return=0xfffffff1 frame=0x2001fe00 previous_msp=0x2001fe20 stacked_pc=0x8002002 request_low=0x8002000 request_high=0x800200a primask=1 faultmask=0 words=18 record_same=true claim_denied=true canary=true tick=0 feeds=0 test_observer=true valid=true',
        'FAULT_MATRIX_RESULT index=18 name=nmi-published exception=6 cfsr=0x10000 hfsr=0x0 valid_flags=19 pc_known=true calls=1 polls=0 writes=0 record_bytes=76 tick=0 feeds=0 diagnostic_returned=false immutable=true nmi_nested=true test_observer=true valid=true',
        'PASS MPU case=fault-matrix expected-fault=18')
    $nmi=($nmiRows -join "`r`n")+"`r`n"
    Check 'nmi-canonical' $nmi 18 $true
    foreach($line in $nmiRows) {
        $name=$line.Split(' ')[0]
        Check "nmi-missing-$name" ($nmi.Replace($line+"`r`n",'')) 18 $false
        Check "nmi-duplicate-$name" ($nmi+$line+"`r`n") 18 $false
    }
    Check 'nmi-reordered' (($nmiRows[1,0,2,3,4] -join "`r`n")+"`r`n") 18 $false
    foreach($pair in @(@('exception=2','exception=15'),@('parent_exception=6','parent_exception=0'),
        @('exc_return=0xfffffff1','exc_return=0xfffffffd'),@('primask=1','primask=0'),
        @('faultmask=0','faultmask=1'),@('words=18','words=17'),@('record_ready=true','record_ready=false'),
        @('record_same=true','record_same=false'),@('claim_denied=true','claim_denied=false'),
        @('canary=true','canary=false'),@('tick=0','tick=1'),@('feeds=0','feeds=1'),
        @('test_observer=true','test_observer=false'),@('diagnostic_returned=false','diagnostic_returned=true'),
        @('nmi_nested=true','nmi_nested=false'),@('calls=1','calls=2'),@('polls=0','polls=1'),
        @('frame=0x2001fe00','frame=0x2001e060'),@('frame=0x2001fe00','frame=0x2001fe04'),
        @('previous_msp=0x2001fe20','previous_msp=0x2001fe28'),
        @('frame=0x2001fe00','frame=0x100000000'),@('stacked_pc=0x8002002','stacked_pc=0x8002001'),
        @('stacked_pc=0x8002002','stacked_pc=0x800200c'),@('request_high=0x800200a','request_high=0x800200c'),
        @('request_low=0x8002000','request_low=0x20000000'))) {
        Check ('nmi-reject-'+$pair[1]) ($nmi.Replace($pair[0],$pair[1])) 18 $false
    }
    Check 'nmi-business-afterward' ($nmi+"APP continued`r`n") 18 $false
    Check 'nmi-foreign-context' ($nmi+"FAULT_CONTEXT_RESULT invalid`r`n") 18 $false
    Check 'nmi-not-an-old-case' $nmi 0 $false
    Check 'old-receipt-not-nmi' (Sample 0) 18 $false
    foreach($i in @(16,17)) {
        $name=if($i -eq 16){'pendsv-legal'}else{'pendsv-outside-stack'}
        $p=if($i -eq 16){'0x20017fe0'}else{'0x20012040'}
        $s=if($i -eq 16){'0x20017fb8'}else{'0x20012018'}
        $e=if($i -eq 16){'0x20018000'}else{'0x20012060'}
        $outcome=if($i -eq 16){'legal-save'}else{'prewrite-rejected'}
        $restored=if($i -eq 16){'true'}else{'false'}
        $switches=if($i -eq 16){2}else{0}
        $rows=@("PENDSV_BOUNDARY_ARMED index=$i name=$name watchdog=false trusted_injection=false",
            'PENDSV_BOUNDARY_MAP regions=8 enabled=5 arena=0x20010000 size=32768 guard=0x20016000 guard_size=32 actual=true',
            "PENDSV_BOUNDARY_CONTEXT index=$i pid=1 ipsr=14 psp=$p save=$s end=$e stack_start=0x20016020 stack_end=0x20018000 control=3 exc_return=0xfffffffd pc=0x8002000 reached=true",
            "PENDSV_BOUNDARY_RESULT index=$i outcome=$outcome changed=0 marker_hash=0xde637ab2 restored=$restored switches=$switches cfsr=0 trusted_injection=false valid=true")
        $text=($rows -join "`r`n")+"`r`n"
        Check "boundary-$i-canonical" $text $i $true
        foreach($row in $rows) {
            Check "boundary-$i-missing-$($row.Split(' ')[0])" ($text.Replace($row+"`r`n",'')) $i $false
            Check "boundary-$i-duplicate-$($row.Split(' ')[0])" ($text+$row+"`r`n") $i $false
        }
        foreach($pair in @(@('control=3','control=2'),@('ipsr=14','ipsr=15'),@('regions=8','regions=0'),
            @('enabled=5','enabled=0'),@('actual=true','actual=false'),@('reached=true','reached=false'),
            @('changed=0','changed=10'),@('marker_hash=0xde637ab2','marker_hash=0x0'),
            @('trusted_injection=false','trusted_injection=true'),@('cfsr=0','cfsr=16'),
            @('pc=0x8002000','pc=0x20012000'),@('exc_return=0xfffffffd','exc_return=0xffffffed'),
            @("psp=$p",'psp=0x100000000'),@("save=$s",'save=0x0'),@("end=$e",'end=0x20018004'),
            @("outcome=$outcome",'outcome=out-of-stack-write'),@("restored=$restored","restored=$(-not [bool]::Parse($restored))"))) {
            Check "boundary-$i-reject-$($pair[1])" ($text.Replace($pair[0],$pair[1])) $i $false
        }
        Check "boundary-$i-no-progress" ($text.Replace("switches=$switches",'switches=1')) $i $false
        Check "boundary-$i-foreign-result" ($text+"FAULT_MATRIX_RESULT invalid`r`n") $i $false
    }
    $exitCode=0
}finally{
    $receipt=[ordered]@{exit_code=$exitCode;passed=($exitCode -eq 0);hardware_access=$false;results=$results;sources=@(
        [ordered]@{path='scripts/test/run_qemu_mpu.ps1';sha256=(Get-FileHash $runner -Algorithm SHA256).Hash},
        [ordered]@{path='scripts/test/run_fault_matrix_output_tests.ps1';sha256=(Get-FileHash $PSCommandPath -Algorithm SHA256).Hash}
    )}
    [IO.File]::WriteAllText((Join-Path $run 'result.json'),($receipt|ConvertTo-Json -Depth 8))
    Write-Host "Receipt checks=$($results.Count) exit=$exitCode output=$run"
}
exit $exitCode
