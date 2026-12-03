param([string[]]$Images=@(),[string]$BuildMatrix)
Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
$root=(Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
Set-Location -LiteralPath $root
. "$root/scripts/lib/firmware_identity.ps1"
$expected=@{}
if($BuildMatrix){
    if($Images.Count -ne 0){throw 'BuildMatrix and Images are mutually exclusive'}
    $items=Get-Content -LiteralPath $BuildMatrix -Raw -Encoding UTF8 | ConvertFrom-Json
    if(!$items -or $items.Count -eq 0){throw 'Empty build matrix'}
    $Images=@(foreach($item in $items){
        if($item.status -ne 'passed' -or $item.directory -notmatch '^[0-9]{8}_[0-9]{6}_[0-9a-f]{6}_[a-z0-9-]+_(debug|release)_[a-z0-9-]+$'){
            throw 'BuildMatrix must contain successful formal build directories'
        }
        $path=Join-Path $root ('runs/build/'+$item.directory+'/CortexOS.elf')
        if((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $item.elf){throw 'BuildMatrix ELF hash differs'}
        if($expected.ContainsKey($path)){throw 'Duplicate matrix image'}
        $expected[$path]=$item
        $path
    })
}
$run=Join-Path $root ('runs/firmware-identity/'+(Get-Date -Format yyyyMMdd-HHmmss)+'-'+[guid]::NewGuid().ToString('N').Substring(0,6))
[void][IO.Directory]::CreateDirectory($run)
$checks=[Collections.Generic.List[object]]::new()
function Put16($bytes,$offset,[uint16]$value){[BitConverter]::GetBytes($value).CopyTo($bytes,$offset)}
function Put32($bytes,$offset,[uint32]$value){[BitConverter]::GetBytes($value).CopyTo($bytes,$offset)}
function Template {
    $b=[byte[]]::new(512)
    ([byte[]]@(127,69,76,70,1,1,1)).CopyTo($b,0)
    Put16 $b 16 2; Put16 $b 18 40; Put32 $b 20 1; Put32 $b 24 0x08000181
    Put32 $b 28 52; Put32 $b 32 128; Put16 $b 40 52; Put16 $b 42 32
    Put16 $b 44 1; Put16 $b 46 40; Put16 $b 48 3; Put16 $b 50 1
    Put32 $b 52 1; Put32 $b 56 384; Put32 $b 60 0x08000180; Put32 $b 64 0x08000180
    Put32 $b 68 32; Put32 $b 72 32; Put32 $b 76 4; Put32 $b 80 4
    $names=[Text.Encoding]::ASCII.GetBytes("`0.shstrtab`0.cortexos.identity`0")
    Put32 $b 168 1; Put32 $b 172 3; Put32 $b 184 320; Put32 $b 188 $names.Length
    $names.CopyTo($b,320)
    Put32 $b 208 11; Put32 $b 212 1; Put32 $b 216 2; Put32 $b 220 0x08000180
    Put32 $b 224 384; Put32 $b 228 32; Put32 $b 240 4
    $words=@(0x43584944,1,32,1,1,0,1,0)
    for($i=0;$i -lt 8;$i++){Put32 $b (384+4*$i) $words[$i]}
    return ,$b
}
function Check($name,[scriptblock]$body){
    try {& $body; $checks.Add([ordered]@{name=$name;passed=$true}); Write-Host "PASS $name"}
    catch {$checks.Add([ordered]@{name=$name;passed=$false;error=$_.Exception.Message}); throw}
}
function Require($value,$message){if(!$value){throw $message}}
function Reject($name,[scriptblock]$mutate){
    Check $name {
        $b=Template; & $mutate $b
        $path=Join-Path $run "$name.elf"; [IO.File]::WriteAllBytes($path,$b)
        $caught=$false
        try {$null=Read-FirmwareIdentity -Image $path}catch{$caught=$true}
        Require $caught 'Malformed identity was accepted'
    }
}
function Flash-Reject($name,$image,$board,$expected,[bool]$legacy=$false){
    Check $name {
        # A fresh child has neither a probe executable on PATH nor an upload
        # process launcher. Unexpected acceptance must fail without hardware I/O.
        $info=[Diagnostics.ProcessStartInfo]::new()
        $info.FileName=Join-Path $PSHOME 'powershell.exe'
        $flash=($root+'/scripts/build/flash_board.ps1').Replace("'","''")
        $literal=$image.Replace("'","''")
        $code="function global:Start-Process { throw 'OFFLINE_UPLOAD_FORBIDDEN' }; & '$flash' -Board '$board' -Image '$literal'"
        if($legacy){$code+=' -AllowLegacyImage'}
        $info.Arguments='-NoProfile -NonInteractive -EncodedCommand '+[Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($code))
        $info.UseShellExecute=$false; $info.CreateNoWindow=$true
        $info.RedirectStandardOutput=$true; $info.RedirectStandardError=$true
        $info.EnvironmentVariables['PATH']="$env:SystemRoot/System32;$PSHOME"
        $p=[Diagnostics.Process]::new(); $p.StartInfo=$info
        try {
            $null=$p.Start(); $stdout=$p.StandardOutput.ReadToEndAsync(); $stderr=$p.StandardError.ReadToEndAsync()
            if(!$p.WaitForExit(15000)){$p.Kill();$p.WaitForExit();throw 'Offline flash rejection timed out'}
            $out=$stdout.GetAwaiter().GetResult(); $err=$stderr.GetAwaiter().GetResult()
            $out | Set-Content -LiteralPath "$run/$name.stdout.log" -Encoding UTF8
            $err | Set-Content -LiteralPath "$run/$name.stderr.log" -Encoding UTF8
            Require ($p.ExitCode -ne 0 -and ($out+$err).Contains($expected)) 'Wrong CLI rejection'
            Require (!(($out+$err).Contains('OFFLINE_UPLOAD_FORBIDDEN'))) 'Flash tried to launch a process'
        } finally {$p.Dispose()}
        $lease=[IO.File]::Open($image,[IO.FileMode]::Open,[IO.FileAccess]::Write,[IO.FileShare]::None)
        $lease.Dispose()
    }
}
try {
    $completed=$false
    Check 'all-supported-board-mode-variants' {
        $modes=@('','app','bench','uart-probe','mpu-probe','mpu-layout','mpu-entry-layout','protected-app','protected-app-timing','timing-probe','app-isolation-probe','protected-reference','protected-reference-rx-latency','protected-reference-timing','reference-fault-probe','context-probe','startup-probe','uart-deadline-probe')
        $flags=@(0,1,1,1,7,14,14,3,7,5,7,3,7,7,7,7,7,7)
        $validCount=0
        foreach($board in 1..5){foreach($role in 1..17){
            if((($role -eq 2 -or $role -ge 4) -and $board -ne 1) -or ($role -eq 3 -and $board -eq 1)){continue}
            foreach($variant in $(if($role -eq 4){1..9}elseif($role -eq 9){1..6}elseif($role -eq 10){1..30}elseif($role -eq 14){1..69}elseif($role -eq 15){1..10}elseif($role -eq 16){1..10}elseif($role -eq 17){1..12}else{@(0)})){
                $b=Template; Put32 $b 396 $board; Put32 $b 400 $role; Put32 $b 404 $variant; Put32 $b 408 $flags[$role]
                Put32 $b 216 0x200002
                $path=Join-Path $run "valid-$board-$role-$variant.elf"; [IO.File]::WriteAllBytes($path,$b)
                $id=Read-FirmwareIdentity -Image $path
                Require ($id.mode -eq $modes[$role] -and !$id.authenticated) 'Incorrect decoded mode'
                Assert-FirmwareIdentity $id -Board $id.board -Mode $modes[$role]
                if($id.runnable){Assert-FirmwareIdentity $id -Board $id.board -ForFlash}
                $validCount++
            }
        }}
        Require ($validCount -eq 163) 'Supported combination count changed'
    }
    Check 'legacy-is-missing-not-an-authenticated-identity' {
        $b=Template; Put32 $b 208 0
        $path=Join-Path $run 'legacy.elf'; [IO.File]::WriteAllBytes($path,$b)
        Require ($null -eq (Read-FirmwareIdentity $path)) 'Magic bytes outside the named section were trusted'
    }
    Reject 'class64' {param($b) $b[4]=2}
    Reject 'big-endian' {param($b) $b[5]=2}
    Reject 'wrong-machine' {param($b) Put16 $b 18 62}
    Reject 'bad-section-range' {param($b) Put32 $b 32 ([uint32]::MaxValue)}
    Reject 'bad-name-range' {param($b) Put32 $b 208 ([uint32]::MaxValue)}
    Reject 'unterminated-name' {param($b) Put32 $b 188 28}
    Reject 'duplicate-section' {param($b) Put16 $b 48 4; [Array]::Copy($b,208,$b,248,40)}
    Reject 'writable-section' {param($b) Put32 $b 216 3}
    Reject 'executable-section' {param($b) Put32 $b 216 6}
    Reject 'unallocated-section' {param($b) Put32 $b 216 0}
    Reject 'short-descriptor' {param($b) Put32 $b 228 31}
    Reject 'bad-alignment' {param($b) Put32 $b 240 1}
    Reject 'bad-data-range' {param($b) Put32 $b 224 ([uint32]::MaxValue)}
    Reject 'bad-program-range' {param($b) Put32 $b 28 ([uint32]::MaxValue)}
    Reject 'writable-load' {param($b) Put32 $b 76 6}
    Reject 'short-load' {param($b) Put32 $b 68 31}
    Reject 'not-loaded-at-flash-address' {param($b) Put32 $b 64 0x20000000}
    Reject 'unknown-schema' {param($b) Put32 $b 388 2}
    Reject 'bad-magic' {param($b) Put32 $b 384 0}
    Reject 'schema-length' {param($b) Put32 $b 392 36}
    Reject 'reserved-nonzero' {param($b) Put32 $b 412 1}
    Reject 'unknown-board' {param($b) Put32 $b 396 6}
    Reject 'unknown-role' {param($b) Put32 $b 400 18; Put32 $b 408 7}
    Reject 'uart-deadline-zero-variant' {param($b) Put32 $b 400 17; Put32 $b 408 7}
    Reject 'uart-deadline-overflow-variant' {param($b) Put32 $b 400 17; Put32 $b 404 13; Put32 $b 408 7}
    Check 'uart-deadline-explicit-identity-not-normal-or-old-probe' {
        $names=@('read-before','read-at','read-after','write-before','write-at','write-after','rx-ready-before','rx-ready-at','rx-ready-after','tx-ready-before','tx-ready-at','tx-ready-after')
        foreach($variant in 1..12){
            $id=Read-FirmwareIdentity "$run/valid-1-17-$variant.elf"
            Assert-FirmwareIdentity $id -Board f411-nucleo -Mode uart-deadline-probe -UartDeadlineCase $names[$variant-1]
            Require ($id.dedicated_fixture -and $id.hardware_protection_requested) 'UART deadline fixture flags'
            foreach($mode in @('protected-reference','mpu-probe','context-probe','startup-probe')){
                $caught=$false;try{Assert-FirmwareIdentity $id -Board f411-nucleo -Mode $mode}catch{$caught=$true}
                Require $caught 'UART deadline fixture accepted as another mode'
            }
            $caught=$false;try{Assert-FirmwareIdentity $id -Board f411-nucleo -UartDeadlineCase 'not-a-case'}catch{$caught=$true}
            Require $caught 'UART deadline selection mismatch accepted'
        }
    }
    Reject 'startup-zero-variant' {param($b) Put32 $b 400 16; Put32 $b 408 7}
    Reject 'startup-variant-overflow' {param($b) Put32 $b 400 16; Put32 $b 404 11; Put32 $b 408 7}
    Check 'startup-explicit-case-and-mode-boundaries' {
        $names=@('normal','late-primask','late-faultmask','late-basepri','late-svc','late-counter','late-interrupt','late-reload','late-source','late-irq')
        foreach($variant in 1..10){
            $id=Read-FirmwareIdentity "$run/valid-1-16-$variant.elf"
            Assert-FirmwareIdentity $id -Board f411-nucleo -Mode startup-probe -StartupCase $names[$variant-1]
            Require ($id.dedicated_fixture -and $id.hardware_protection_requested) 'Startup fixture flags'
            $refused=$false;try {Assert-FirmwareIdentity $id -Board f411-nucleo -Mode protected-reference}catch{$refused=$true}
            Require $refused 'Startup fixture confused with normal reference'
            $refused=$false;try {Assert-FirmwareIdentity $id -Board f411-nucleo -StartupCase 'not-a-case'}catch{$refused=$true}
            Require $refused 'Startup case mismatch accepted'
        }
    }
    Reject 'context-zero-variant' {param($b) Put32 $b 400 15; Put32 $b 408 7}
    Reject 'context-variant-overflow' {param($b) Put32 $b 400 15; Put32 $b 404 11; Put32 $b 408 7}
    Reject 'context-wrong-board' {param($b) Put32 $b 396 2; Put32 $b 400 15; Put32 $b 404 1; Put32 $b 408 7}
    Reject 'context-wrong-flags' {param($b) Put32 $b 400 15; Put32 $b 404 1; Put32 $b 408 3}
    Check 'context-explicit-case-and-mode-boundaries' {
        $names=@('','fp-context','fp-denied','fp-revoked','irq-policy','irq-basic-aligned','irq-basic-padded','irq-fp-aligned','irq-fp-padded','pendsv-legal','pendsv-outside-stack')
        foreach($variant in 1..10){
            $id=Read-FirmwareIdentity "$run/valid-1-15-$variant.elf"
            Assert-FirmwareIdentity $id -Board f411-nucleo -Mode context-probe -ContextCase $names[$variant]
            foreach($mode in @('protected-reference','reference-fault-probe','mpu-probe','app-isolation-probe')){
                $caught=$false;try{Assert-FirmwareIdentity $id -Board f411-nucleo -Mode $mode}catch{$caught=$true}
                Require $caught 'Context fixture accepted as a different mode'
            }
            $caught=$false;try{Assert-FirmwareIdentity $id -Board f411-nucleo -ContextCase core}catch{$caught=$true}
            Require $caught 'Context case mismatch accepted'
        }
    }
    Reject 'reference-fault-zero-variant' {param($b) Put32 $b 400 14; Put32 $b 408 7}
    Reject 'reference-fault-variant-overflow' {param($b) Put32 $b 400 14; Put32 $b 404 70; Put32 $b 408 7}
    Reject 'reference-fault-wrong-board' {param($b) Put32 $b 396 2; Put32 $b 400 14; Put32 $b 404 1; Put32 $b 408 7}
    Reject 'reference-fault-wrong-flags' {param($b) Put32 $b 400 14; Put32 $b 404 1; Put32 $b 408 3}
    Check 'reference-fault-four-roles-and-explicit-watchdog-policies' {
        $actors=@('command','rx','tx','health');$faults=@('peer-read','peer-write','kernel','peripheral','guard','execute')
        foreach($variant in 1..48){
            $id=Read-FirmwareIdentity "$run/valid-1-14-$variant.elf"
            $selection=($variant-1)%24
            $actor=$actors[[int][Math]::Floor($selection/6)];$fault=$faults[$selection%6]
            $policy=if($variant -gt 24){'enabled'}else{'disabled'}
            Assert-FirmwareIdentity $id -Board f411-nucleo -Mode reference-fault-probe -AppActor $actor -FaultCase $fault -WatchdogPolicy $policy
            foreach($mode in @('protected-reference','protected-reference-timing','protected-app','app-isolation-probe','mpu-probe')){
                $caught=$false;try{Assert-FirmwareIdentity $id -Board f411-nucleo -Mode $mode}catch{$caught=$true}
                Require $caught 'Reference fault image accepted as a different mode'
            }
            $other=if($policy -eq 'enabled'){'disabled'}else{'enabled'}
            $caught=$false;try{Assert-FirmwareIdentity $id -Board f411-nucleo -WatchdogPolicy $other}catch{$caught=$true}
            Require $caught 'Wrong watchdog policy accepted'
        }
    }
    Check 'reference-diagnostic-variants-append-without-aliasing' {
        $actors=@('command','rx','tx','health');$faults=@('stale-addresses','guard-stack')
        foreach($variant in 49..64){
            $id=Read-FirmwareIdentity "$run/valid-1-14-$variant.elf"
            $selection=($variant-49)%8
            $actor=$actors[[int][Math]::Floor($selection/2)];$fault=$faults[$selection%2]
            $policy=if($variant -ge 57){'enabled'}else{'disabled'}
            Assert-FirmwareIdentity $id -Board f411-nucleo -Mode reference-fault-probe -AppActor $actor -FaultCase $fault -WatchdogPolicy $policy
            $caught=$false
            try{Assert-FirmwareIdentity $id -Board f411-nucleo -Mode app-isolation-probe}catch{$caught=$true}
            Require $caught 'Diagnostic variant accepted as legacy role10'
        }
    }
    Check 'trusted-boundaries-have-explicit-mode-role-and-policy' {
        foreach($variant in 65..69){
            $id=Read-FirmwareIdentity "$run/valid-1-14-$variant.elf"
            $fault=@('table-held','logger-held','uart-disabled')[ $(if($variant -ge 68){$variant-68}else{$variant-65}) ]
            $policy=if($variant -ge 68){'enabled'}else{'disabled'}
            Assert-FirmwareIdentity $id -Board f411-nucleo -Mode reference-fault-probe -AppActor command -FaultCase $fault -WatchdogPolicy $policy
        }
    }
    Check 'reference-timing-is-not-an-ordinary-reference-image' {
        $id=Read-FirmwareIdentity "$run/valid-1-13-0.elf"
        Assert-FirmwareIdentity $id -Board f411-nucleo -Mode protected-reference-timing -ForFlash
        Require ($id.dedicated_fixture -and $id.hardware_protection_requested) 'Reference timing flags'
        $caught=$false;try{Assert-FirmwareIdentity $id -Board f411-nucleo -Mode protected-reference}catch{$caught=$true}
        Require $caught 'Measurement firmware accepted as normal reference'
    }
    Reject 'reference-wrong-board' {param($b) Put32 $b 396 2; Put32 $b 400 11; Put32 $b 408 3}
    Reject 'reference-wrong-flags' {param($b) Put32 $b 400 11; Put32 $b 408 7}
    Reject 'reference-nonzero-variant' {param($b) Put32 $b 400 11; Put32 $b 404 1; Put32 $b 408 3}
    Check 'reference-is-distinct-from-cnc-and-dedicated-fixtures' {
        $id=Read-FirmwareIdentity "$run/valid-1-11-0.elf"
        Require ($id.runnable -and $id.hardware_protection_requested -and !$id.dedicated_fixture -and !$id.link_only) 'Reference mode flags'
        Assert-FirmwareIdentity $id -Board f411-nucleo -Mode protected-reference -ForFlash
        foreach($mode in @('app','protected-app','protected-app-timing','mpu-probe','timing-probe','app-isolation-probe')) {
            $caught=$false; try {Assert-FirmwareIdentity $id -Board f411-nucleo -Mode $mode}catch{$caught=$true}
            Require $caught 'Reference accepted as another firmware mode'
        }
    }
    Reject 'app-probe-zero-variant' {param($b) Put32 $b 400 10; Put32 $b 408 7}
    Reject 'app-probe-variant-overflow' {param($b) Put32 $b 400 10; Put32 $b 404 31; Put32 $b 408 7}
    Reject 'app-probe-wrong-flags' {param($b) Put32 $b 400 10; Put32 $b 404 1; Put32 $b 408 3}
    Reject 'app-probe-wrong-board' {param($b) Put32 $b 396 2; Put32 $b 400 10; Put32 $b 404 1; Put32 $b 408 7}
    Check 'app-probe-all-role-case-decoding-and-mode-boundary' {
        $actors=@('command','rx','tx','health','sender');$faults=@('peer-read','peer-write','kernel','peripheral','guard','execute')
        foreach($variant in 1..30){
            $id=Read-FirmwareIdentity "$run/valid-1-10-$variant.elf"
            $actor=$actors[[int][Math]::Floor(($variant-1)/6)];$fault=$faults[($variant-1)%6]
            Assert-FirmwareIdentity $id -Board f411-nucleo -Mode app-isolation-probe -AppActor $actor -FaultCase $fault
            Require ($id.dedicated_fixture -and $id.hardware_protection_requested -and $id.runnable) 'App probe flags lost'
            foreach($mode in @('protected-app','protected-app-timing','mpu-probe','timing-probe')){
                $caught=$false;try{Assert-FirmwareIdentity $id -Board f411-nucleo -Mode $mode}catch{$caught=$true}
                Require $caught 'App probe accepted as another mode'
            }
            $caught=$false;try{Assert-FirmwareIdentity $id -Board f411-nucleo -AppActor idle}catch{$caught=$true}
            Require $caught 'Wrong app actor accepted'
            $caught=$false;try{Assert-FirmwareIdentity $id -Board f411-nucleo -FaultCase bad}catch{$caught=$true}
            Require $caught 'Wrong fault case accepted'
        }
    }
    Reject 'clock-probe-wrong-protection-claim' {param($b) Put32 $b 400 9; Put32 $b 404 1; Put32 $b 408 7}
    Reject 'clock-probe-bad-case' {param($b) Put32 $b 400 9; Put32 $b 404 7; Put32 $b 408 5}
    Check 'clock-reference-captures-have-distinct-explicit-cases' {
        foreach($variant in 5..6){
            $id=Read-FirmwareIdentity "$run/valid-1-9-$variant.elf"
            $case=if($variant -eq 5){'reference-capture'}else{'lse-capture'}
            Assert-FirmwareIdentity $id -Board f411-nucleo -Mode timing-probe -TimingCase $case
            $caught=$false;try{Assert-FirmwareIdentity $id -Board f411-nucleo -TimingCase wfi}catch{$caught=$true}
            Require $caught 'Reference capture accepted as WFI'
        }
    }
    Check 'clock-probe-is-not-protected-app-or-timing' {
        $id=Read-FirmwareIdentity "$run/valid-1-9-1.elf"
        Require ($id.dedicated_fixture -and !$id.hardware_protection_requested -and $id.runnable) 'Clock probe isolation boundary'
        Assert-FirmwareIdentity $id -Board f411-nucleo -Mode timing-probe -TimingCase wfi
        foreach($mode in @('protected-app','protected-app-timing','mpu-probe')){
            $caught=$false; try {Assert-FirmwareIdentity $id -Board f411-nucleo -Mode $mode}catch{$caught=$true}
            Require $caught 'Clock probe accepted as another firmware mode'
        }
        $caught=$false; try {Assert-FirmwareIdentity $id -Board f411-nucleo -TimingCase stopped}catch{$caught=$true}
        Require $caught 'Wrong clock probe case accepted'
    }
    Check 'legacy-identity-object-shape-does-not-grow-new-case-property' {
        foreach($path in @("$run/valid-1-1-0.elf","$run/valid-1-7-0.elf","$run/valid-1-8-0.elf")){
            $id=Read-FirmwareIdentity $path
            Require ($id.PSObject.Properties.Name -notcontains 'timing_case') 'Legacy receipt comparison would gain a field'
            Require ($id.PSObject.Properties.Name -notcontains 'app_actor' -and $id.PSObject.Properties.Name -notcontains 'fault_case') 'Legacy app-probe shape changed'
            Require ($id.PSObject.Properties.Name -notcontains 'watchdog_policy') 'Legacy identity gained a watchdog policy'
            $caught=$false; try {Assert-FirmwareIdentity $id -Board f411-nucleo -TimingCase wfi}catch{$caught=$true}
            Require $caught 'Legacy identity accepted a timing probe case'
        }
    }
    Reject 'timing-wrong-flags' {param($b) Put32 $b 400 8; Put32 $b 408 3}
    Reject 'timing-wrong-board' {param($b) Put32 $b 396 2; Put32 $b 400 8; Put32 $b 408 7}
    Reject 'timing-probe-variant' {param($b) Put32 $b 400 8; Put32 $b 404 1; Put32 $b 408 7}
    Check 'timing-is-not-normal-protected-app' {
        $id=Read-FirmwareIdentity "$run/valid-1-8-0.elf"
        Require ($id.dedicated_fixture -and $id.hardware_protection_requested -and $id.runnable -and !$id.link_only) 'Timing identity lost its boundary'
        $caught=$false
        try { Assert-FirmwareIdentity $id -Board f411-nucleo -Mode protected-app } catch { $caught=$true }
        Require $caught 'Timing firmware was accepted as a normal protected APP'
    }
    Reject 'forged-flags' {param($b) Put32 $b 408 3}
    Reject 'bad-probe-variant' {param($b) Put32 $b 400 4; Put32 $b 408 7}
    Reject 'unsupported-protected-board' {param($b) Put32 $b 396 2; Put32 $b 400 7; Put32 $b 408 3}
    Reject 'outside-board-flash' {param($b) Put32 $b 60 0x08080000; Put32 $b 64 0x08080000; Put32 $b 220 0x08080000}
    Check 'read-lease-refuses-writer-and-releases' {
        $path="$run/valid-1-1-0.elf"
        $lease=[IO.File]::Open($path,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
        try {
            $caught=$false
            try {$writer=[IO.File]::Open($path,[IO.FileMode]::Open,[IO.FileAccess]::Write,[IO.FileShare]::Read);$writer.Dispose()}
            catch [IO.IOException] {$caught=$true}
            Require $caught 'Writer was allowed during the read lease'
            Require ($null -ne (Read-FirmwareIdentity $path)) 'Another reader was denied'
            Require ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.Length -eq 64) 'Hash reader was denied'
        } finally {$lease.Dispose()}
    }
    foreach($kind in @('board','mode','case','audit')){
        Check "mismatch-$kind" {
            $b=Template
            if($kind -eq 'case'){Put32 $b 400 4; Put32 $b 404 1; Put32 $b 408 7}
            if($kind -eq 'audit'){Put32 $b 400 6; Put32 $b 408 14}
            $path=Join-Path $run "mismatch-$kind.elf"; [IO.File]::WriteAllBytes($path,$b)
            $id=Read-FirmwareIdentity $path; $caught=$false
            try {
                switch($kind){
                    board {Assert-FirmwareIdentity $id -Board f407vet6-c63a}
                    mode {Assert-FirmwareIdentity $id -Board f411-nucleo -Mode bench}
                    case {Assert-FirmwareIdentity $id -Board f411-nucleo -MpuCase sender}
                    audit {Assert-FirmwareIdentity $id -Board f411-nucleo -ForFlash}
                }
            } catch {$caught=$true}
            Require $caught 'Expected configuration rejection'
        }
    }
    Flash-Reject 'cli-wrong-board' "$run/valid-1-1-0.elf" 'f407vet6-c63a' 'identity board does not match'
    Flash-Reject 'cli-link-audit' "$run/valid-1-6-0.elf" 'f411-nucleo' 'identity is not flashable'
    Copy-Item -LiteralPath "$run/valid-1-6-0.elf" -Destination "$run/renamed-app.elf"
    Flash-Reject 'cli-renamed-audit' "$run/renamed-app.elf" 'f411-nucleo' 'identity is not flashable'
    Flash-Reject 'cli-legacy-explicit' "$run/legacy.elf" 'f411-nucleo' 'AllowLegacyImage is required'
    Flash-Reject 'cli-malformed-no-legacy-bypass' "$run/forged-flags.elf" 'f411-nucleo' 'Inconsistent firmware identity' $true
    $b=[IO.File]::ReadAllBytes("$run/legacy.elf")
    [Text.Encoding]::ASCII.GetBytes('CORTEXOS_LINK_AUDIT_ONLY_V1').CopyTo($b,480)
    [IO.File]::WriteAllBytes("$run/old-audit.elf",$b)
    Flash-Reject 'cli-old-audit-no-legacy-bypass' "$run/old-audit.elf" 'f411-nucleo' 'layout artifact is not flashable' $true
    foreach($image in $Images){
        Check "real-elf:$image" {
            $id=Read-FirmwareIdentity $image
            Require ($null -ne $id) 'No real ELF identity'
            if($expected.ContainsKey($image)){
                $item=$expected[$image]
                Assert-FirmwareIdentity $id -Board $item.board -Mode $item.mode -MpuCase $item.case
                if($item.mode -eq 'uart-deadline-probe'){
                    Assert-FirmwareIdentity $id -Board $item.board -Mode $item.mode -UartDeadlineCase $item.uart_deadline_case
                }
            }
            if($id.mode -eq 'uart-probe'){
                $symbols=(& arm-none-eabi-nm --defined-only $image) -join "`n"
                Require ($LASTEXITCODE -eq 0) 'Symbol inspection failed'
                Require ($symbols -notmatch '\b(__start_first_task|__cortexos_validate_bootstrap|__cortexos_syscall)\b') 'Standalone UART retained RTOS bootstrap/service handlers'
            }
            if($id.mode -eq 'protected-reference'){
                Assert-FirmwareIdentity $id -Board f411-nucleo -Mode protected-reference
                Require ($id.hardware_protection_requested -and !$id.dedicated_fixture) 'Reference protection identity'
                $symbols=(& arm-none-eabi-nm -C -S --defined-only $image) -join "`n"
                Require ($LASTEXITCODE -eq 0) 'Reference symbol inspection failed'
                $label=(Get-FileHash -LiteralPath $image -Algorithm SHA256).Hash.Substring(0,12)
                [IO.File]::WriteAllText("$run/reference-$label.symbols.log",$symbols)
                foreach($name in @('CortexOS::reference_app::command','CortexOS::reference_app::rx',
                    'CortexOS::reference_app::tx','CortexOS::reference_app::health',
                    'CortexOS::reference_boot::register','__start_first_task','__cortexos_syscall')) {
                    Require ($symbols -match [regex]::Escape($name)) 'Missing real reference entry or kernel service'
                }
                Require ($symbols -notmatch 'CortexOS::(protected_app|protected_boot|cnc_sender|sender_worker)::') 'Reference retained a legacy task or Sender entry'
                Require ($symbols -notmatch 'CortexOS::task::probe::|__cortexos_timing_fixture') 'Reference retained test entry points'
            }
            if($id.mode -eq 'timing-probe'){
                Assert-FirmwareIdentity $id -Board f411-nucleo -Mode timing-probe -TimingCase $id.timing_case
                Require (!$id.hardware_protection_requested -and $id.dedicated_fixture) 'Trusted timing probe flags'
                $symbols=(& arm-none-eabi-nm -S --defined-only $image) -join "`n"
                Require ($LASTEXITCODE -eq 0) 'Timing symbol inspection failed'
                foreach($name in @('CORTEXOS_TIMING_CLOCK','CORTEXOS_TIMING_EPOCH','CORTEXOS_TIMING_SOURCE','CORTEXOS_TIMING_PROBE_RESULT','SysTick')){
                    Require ($symbols -match ('\b'+$name+'\b')) 'Missing shared hardware timing/result symbol'
                }
                Require ($symbols -match '(?im)^200[0-9a-f]{5}\s+00000240\s+\S\s+CORTEXOS_TIMING_PROBE_RESULT$') 'Wrong result size or RAM location'
                Require ($symbols -notmatch '__cortexos_timing_fixture_sequence|__start_first_task|__cortexos_syscall') 'Fake clock or RTOS service owner in standalone timing probe'
                if($id.timing_case -in @('wfi','sleep-gate')){
                    $code=(& arm-none-eabi-objdump -d $image) -join "`n"
                    Require ($LASTEXITCODE -eq 0 -and $code -match '\bwfi\b') 'Missing actual hardware WFI instruction'
                }
            }
        }
    }
    $completed=$true
} finally {
    $paths=@('src/firmware_identity.rs','src/main.rs','build.rs','memory/firmware_identity.x',
        'scripts/lib/firmware_identity.ps1','scripts/build/build_board.ps1','scripts/build/flash_board.ps1',
        'scripts/test/run_firmware_identity_tests.ps1','host_tests/tests/firmware_identity.rs',
        'scripts/config/board_profiles.json','scripts/lib/board_profiles.ps1')
    $result=[ordered]@{created=(Get-Date -Format o);checks=$checks.ToArray();images=$Images;build_matrix=$BuildMatrix;
        build_matrix_sha256=$(if($BuildMatrix){(Get-FileHash -LiteralPath $BuildMatrix -Algorithm SHA256).Hash}else{$null});
        completed=$completed;passed=($completed -and $checks.Count -gt 0 -and @($checks | Where-Object {!$_.passed}).Count -eq 0);
        hardware_access=$false;powershell=$PSVersionTable.PSVersion.ToString();
        sources=@($paths | ForEach-Object {[ordered]@{path=$_;sha256=(Get-FileHash -LiteralPath $_ -Algorithm SHA256).Hash}})}
    $result | ConvertTo-Json -Depth 7 | Set-Content -LiteralPath "$run/result.json" -Encoding UTF8
    Write-Host "Artifacts: $run"
}
