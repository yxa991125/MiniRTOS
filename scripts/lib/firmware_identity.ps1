function Read-FirmwareIdentity {
    param([Parameter(Mandatory=$true)][string]$Image)
    $b = [IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $Image).Path)
    function Span([long]$offset, [long]$length) {
        if ($offset -lt 0 -or $length -lt 0 -or $offset -gt $b.Length -or $length -gt $b.Length-$offset) {
            throw 'Invalid ELF identity range'
        }
    }
    function U16([long]$offset) { Span $offset 2; [BitConverter]::ToUInt16($b,[int]$offset) }
    function U32([long]$offset) { Span $offset 4; [BitConverter]::ToUInt32($b,[int]$offset) }
    Span 0 52
    if ($b[0] -ne 127 -or $b[1] -ne 69 -or $b[2] -ne 76 -or $b[3] -ne 70 -or
        $b[4] -ne 1 -or $b[5] -ne 1 -or $b[6] -ne 1 -or
        (U16 16) -ne 2 -or (U16 18) -ne 40 -or (U32 20) -ne 1 -or (U16 40) -ne 52) {
        throw 'Firmware identity requires a little-endian ARM ELF32 executable'
    }
    $sections = [long](U32 32); $count = U16 48; $names = U16 50
    if ((U16 46) -ne 40 -or $count -eq 0 -or $names -eq 0 -or $names -ge $count) {
        throw 'Invalid ELF identity section table'
    }
    Span $sections (40L*$count)
    $strings = $sections+40L*$names
    if ((U32 ($strings+4)) -ne 3) { throw 'Invalid ELF section-name table' }
    $nameStart = [long](U32 ($strings+16)); $nameBytes = [long](U32 ($strings+20))
    Span $nameStart $nameBytes
    $found = @()
    for ($i=0; $i -lt $count; $i++) {
        $s = $sections+40L*$i; $n = [long](U32 $s)
        if ($n -ge $nameBytes) { throw 'Invalid ELF section name' }
        $end=$n
        while ($end -lt $nameBytes -and $b[$nameStart+$end] -ne 0) { $end++ }
        if ($end -eq $nameBytes) { throw 'Unterminated ELF section name' }
        if ([Text.Encoding]::ASCII.GetString($b,[int]($nameStart+$n),[int]($end-$n)) -eq '.cortexos.identity') { $found += $s }
    }
    if ($found.Count -eq 0) { return $null }
    if ($found.Count -ne 1) { throw 'Duplicate firmware identity sections' }
    $s=$found[0]; $offset=[long](U32 ($s+16)); $address=[long](U32 ($s+12))
    # Modern Rust may add SHF_GNU_RETAIN; neither form permits WRITE/EXEC.
    if ((U32 ($s+4)) -ne 1 -or @(2,0x200002) -notcontains (U32 ($s+8)) -or (U32 ($s+20)) -ne 32 -or
        (U32 ($s+32)) -ne 4 -or $address % 4 -ne 0) { throw 'Invalid firmware identity section' }
    Span $offset 32
    $ph=[long](U32 28); $phCount=U16 44
    if ((U16 42) -ne 32 -or $phCount -eq 0) { throw 'Missing ELF load headers' }
    Span $ph (32L*$phCount)
    $loaded=0
    for ($i=0; $i -lt $phCount; $i++) {
        $p=$ph+32L*$i
        if ((U32 $p) -ne 1) { continue }
        $file=[long](U32 ($p+4)); $vma=[long](U32 ($p+8)); $lma=[long](U32 ($p+12))
        $size=[long](U32 ($p+16)); $memory=[long](U32 ($p+20)); $flags=U32 ($p+24)
        Span $file $size
        if ($offset -ge $file -and $offset+32 -le $file+$size -and $address -eq $vma+$offset-$file -and
            $address -eq $lma+$offset-$file -and $memory -ge $size -and ($flags -band 6) -eq 4) { $loaded++ }
    }
    if ($loaded -ne 1) { throw 'Firmware identity is not uniquely mapped in read-only Flash' }
    $word=@(for($i=0;$i -lt 8;$i++){U32 ($offset+4*$i)})
    if ($word[0] -ne 0x43584944 -or $word[1] -ne 1 -or $word[2] -ne 32 -or $word[7] -ne 0) {
        throw 'Unknown or malformed firmware identity schema'
    }
    $boards=@('','f411-nucleo','f407vet6-c63a','f303-discovery')
    $limits=@(0,512KB,512KB,256KB)
    $modes=@{1='app';2='bench';11='protected-reference';14='reference-fault-probe';
        15='context-probe';16='startup-probe';17='uart-deadline-probe';19='protected-bench'}
    $expectedFlags=@{1=1;2=1;11=3;14=7;15=7;16=7;17=7;19=7}
    $variants=@{14=69;15=10;16=10;17=12}
    $board=$word[3]; $role=[long]$word[4]; $variant=$word[5]
    if ($board -lt 1 -or $board -ge $boards.Count -or $role -gt 19 -or !$modes.ContainsKey([int]$role)) {
        throw 'Unknown firmware identity board or mode'
    }
    $role=[int]$role
    $badVariant = if ($variants.ContainsKey($role)) {
        $variant -lt 1 -or $variant -gt $variants[$role]
    } else { $variant -ne 0 }
    if ($word[6] -ne $expectedFlags[$role] -or ($board -eq 2 -and $role -notin @(1,2,11,19)) -or $badVariant -or
        ($board -eq 3 -and $role -notin @(1,11,19)) -or
        $address -lt 0x08000000 -or $address+32 -gt 0x08000000L+$limits[$board]) {
        throw 'Inconsistent firmware identity configuration'
    }
    $identity=[pscustomobject]@{schema=1;board=$boards[$board];mode=$modes[$role];
        mpu_case=$null;
        runnable=($word[6] -band 1) -ne 0;hardware_protection_requested=($word[6] -band 2) -ne 0;
        dedicated_fixture=($word[6] -band 4) -ne 0;link_only=($word[6] -band 8) -ne 0;
        address=$address;bytes=32;authenticated=$false}
    if($role -eq 15){
        Add-Member -InputObject $identity -MemberType NoteProperty -Name context_case -Value @('','fp-context','fp-denied','fp-revoked','irq-policy','irq-basic-aligned','irq-basic-padded','irq-fp-aligned','irq-fp-padded','pendsv-legal','pendsv-outside-stack')[$variant]
    }
    if($role -eq 16){
        Add-Member -InputObject $identity -MemberType NoteProperty -Name startup_case -Value @('','normal','late-primask','late-faultmask','late-basepri','late-svc','late-counter','late-interrupt','late-reload','late-source','late-irq')[$variant]
    }
    if($role -eq 17){
        Add-Member -InputObject $identity -MemberType NoteProperty -Name uart_deadline_case -Value @('','read-before','read-at','read-after','write-before','write-at','write-after','rx-ready-before','rx-ready-at','rx-ready-after','tx-ready-before','tx-ready-at','tx-ready-after')[$variant]
    }
    if($role -eq 14){
        $actors=@('command','rx','tx','health')
        $faults=@('peer-read','peer-write','kernel','peripheral','guard','execute','stale-addresses','guard-stack','table-held','logger-held','uart-disabled')
        $selection=($variant-1)%24
        $actor=[int][Math]::Floor($selection/6);$fault=($variant-1)%6
        if($variant -ge 49){$selection=($variant-49)%8;$actor=[int][Math]::Floor($selection/2);$fault=6+$selection%2}
        if($variant -ge 65){$actor=0;$fault=8+$(if($variant -ge 68){$variant-68}else{$variant-65})}
        Add-Member -InputObject $identity -MemberType NoteProperty -Name app_actor -Value $actors[$actor]
        Add-Member -InputObject $identity -MemberType NoteProperty -Name fault_case -Value $faults[$fault]
        Add-Member -InputObject $identity -MemberType NoteProperty -Name watchdog_policy -Value $(if(($variant -gt 24 -and $variant -le 48) -or ($variant -ge 57 -and $variant -le 64) -or $variant -ge 68){'enabled'}else{'disabled'})
    }
    return $identity
}

function Assert-FirmwareIdentity {
    param([Parameter(Mandatory=$true)]$Identity,[Parameter(Mandatory=$true)][string]$Board,
        [string]$Mode,[string]$AppActor,[string]$FaultCase,[string]$WatchdogPolicy,[string]$ContextCase,[string]$StartupCase,[string]$UartDeadlineCase,[switch]$ForFlash)
    if ($Identity.board -ne $Board) { throw 'Firmware identity board does not match selected board' }
    if ($Mode -and $Identity.mode -ne $Mode) { throw 'Firmware identity mode does not match build mode' }
    if ($AppActor -and ($Identity.PSObject.Properties.Name -notcontains 'app_actor' -or
        $Identity.app_actor -ne $AppActor)) { throw 'Firmware identity app actor does not match build actor' }
    if ($FaultCase -and ($Identity.PSObject.Properties.Name -notcontains 'fault_case' -or
        $Identity.fault_case -ne $FaultCase)) { throw 'Firmware identity fault case does not match build case' }
    if ($WatchdogPolicy -and ($Identity.PSObject.Properties.Name -notcontains 'watchdog_policy' -or
        $Identity.watchdog_policy -ne $WatchdogPolicy)) { throw 'Firmware identity watchdog policy does not match build policy' }
    if ($ContextCase -and ($Identity.PSObject.Properties.Name -notcontains 'context_case' -or
        $Identity.context_case -ne $ContextCase)) { throw 'Firmware identity context case does not match build case' }
    if ($StartupCase -and ($Identity.PSObject.Properties.Name -notcontains 'startup_case' -or
        $Identity.startup_case -ne $StartupCase)) { throw 'Firmware identity startup case does not match build case' }
    if ($UartDeadlineCase -and ($Identity.PSObject.Properties.Name -notcontains 'uart_deadline_case' -or
        $Identity.uart_deadline_case -ne $UartDeadlineCase)) { throw 'Firmware identity UART deadline case does not match build case' }
    if ($ForFlash -and (!$Identity.runnable -or $Identity.link_only)) { throw 'Link-only firmware identity is not flashable' }
}
