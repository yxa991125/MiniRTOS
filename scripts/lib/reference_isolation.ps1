function Get-ReferenceIsolationVariants {
    $index=0
    foreach($source in 0..3){foreach($target in 0..3){
        if($source -eq $target){continue}
        foreach($access in @('read','write')){
            [pscustomobject]@{index=$index;source=$source;target=$target;access=$access}
            $index++
        }
    }}
}

function Test-ReferenceIsolationOutput([string]$Output,[int]$Index){
    if($Index -lt 0 -or $Index -ge 24 -or $Output -match '(?m)^FAIL\b|^MPU_FAULT\b|^REFERENCE_PRESSURE_'){return $false}
    $case=@(Get-ReferenceIsolationVariants)[$Index];$source=$case.source;$target=$case.target;$access=$case.access;$taskId=$source+1
    foreach($marker in @('ARMED','INJECT','RECORD','RESULT')){
        if([regex]::Matches($Output,"(?m)^REFERENCE_ISOLATION_$marker\b").Count -ne 1){return $false}
    }
    $armed=[regex]::Matches($Output,"(?m)^REFERENCE_ISOLATION_ARMED index=$Index source=$source target=$target access=$access tasks=4 priorities=1,2,3,4 baseline=true test_injection=svc-return prototype=false\r?$")
    $inject=[regex]::Matches($Output,"(?m)^REFERENCE_ISOLATION_INJECT index=$Index source=$source pid=$taskId operation=23 status=0 original_pc=(\d+) frame=(\d+) valid=true\r?$")
    $result=[regex]::Matches($Output,"(?m)^REFERENCE_ISOLATION_RESULT index=$Index source=$source target=$target access=$access pid=$taskId own_ok=true memory_ok=true control=3 psp=(\d+) pc=(\d+) expected_pc=(\d+) address=(\d+) expected_address=(\d+) exception=4 cfsr=130 hfsr=0 valid_flags=23 published=true valid=true\r?$")
    $baseline=[regex]::Matches($Output,'(?m)^REFERENCE_RESULT selector=0\b')
    $pass=[regex]::Matches($Output,'(?m)^PASS MPU case=reference-app result=0\r?$')
    if($armed.Count -ne 1 -or $inject.Count -ne 1 -or $result.Count -ne 1 -or $baseline.Count -ne 1 -or $pass.Count -ne 1 -or
        $baseline[0].Index -ge $armed[0].Index -or $armed[0].Index -ge $inject[0].Index -or $inject[0].Index -ge $result[0].Index -or $result[0].Index -ge $pass[0].Index){return $false}
    $g=$inject[0].Groups;$r=$result[0].Groups
    $stacks=@(@(0x20019020L,0x2001A000L),@(0x2001C820L,0x2001D000L),@(0x2001D820L,0x2001E000L),@(0x2001B020L,0x2001C000L))
    # Derive from the immutable F411 layout, not a diagnostic's expected address.
    $arenas=@(0x20018000L,0x2001C000L,0x2001D000L,0x2001A000L)
    $sizes=@(8192,4096,4096,8192)
    $record=[regex]::Matches($Output,"(?m)^REFERENCE_ISOLATION_RECORD control=1 exc_return=4294967293 frame=(\d+) psp=(\d+) msp=(\d+) pid=$taskId arena_start=$($arenas[$source]) arena_size=$($sizes[$source]) permissions=0 bfar=0 valid=true\r?$")
    if($record.Count -ne 1 -or $record[0].Index -le $inject[0].Index -or $record[0].Index -ge $result[0].Index){return $false}
    $recordFields=$record[0].Groups
    $pc=[long]$g[1].Value;$frame=[long]$g[2].Value;$psp=[long]$r[1].Value;$faultPc=[long]$r[2].Value;$address=[long]$r[4].Value
    return $pc -ge 0x08000000 -and $pc -lt 0x08080000 -and $faultPc -ge 0x08000000 -and $faultPc -lt 0x08080000 -and
        [long]$recordFields[1].Value -eq $frame -and [long]$recordFields[2].Value -eq $frame -and $psp -eq $frame+32 -and
        [long]$recordFields[3].Value -gt 0x2001E000 -and [long]$recordFields[3].Value -lt 0x20020000 -and
        ($faultPc -band 1) -eq 0 -and $r[2].Value -eq $r[3].Value -and $r[4].Value -eq $r[5].Value -and
        $frame%8 -eq 0 -and $psp%8 -eq 0 -and $frame -ge $stacks[$source][0] -and $frame+32 -le $stacks[$source][1] -and
        $psp -ge $stacks[$source][0] -and $psp -le $stacks[$source][1] -and
        $address%4 -eq 0 -and $address -ge $arenas[$target] -and $address+4 -le $stacks[$target][0]-32
}
