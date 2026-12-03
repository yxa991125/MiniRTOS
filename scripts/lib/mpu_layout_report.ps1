function New-MpuLayoutReport {
    param([string]$Elf, [string]$Map, [string]$OutputDirectory, [string]$StackAuditPython,
        [ValidateSet('mpu-layout','mpu-entry-layout')][string]$Mode = 'mpu-layout')
    $ErrorActionPreference = 'Stop'
    $nm = (& arm-none-eabi-nm -S -C --size-sort $Elf) -join "`n"
    if ($LASTEXITCODE -ne 0) { throw 'Layout symbol extraction failed' }
    $sections = (& arm-none-eabi-objdump -h $Elf) -join "`n"
    if ($LASTEXITCODE -ne 0) { throw 'Layout section extraction failed' }
    $sizeText = (& arm-none-eabi-size $Elf) -join "`n"
    if ($LASTEXITCODE -ne 0) { throw 'Layout size extraction failed' }
    $nm | Set-Content (Join-Path $OutputDirectory 'layout.symbols.txt') -Encoding UTF8
    $sections | Set-Content (Join-Path $OutputDirectory 'layout.sections.txt') -Encoding UTF8
    $sizeText | Set-Content (Join-Path $OutputDirectory 'layout.size.txt') -Encoding UTF8
    $versions = [ordered]@{}
    foreach ($tool in @('rustc','cargo','arm-none-eabi-nm','arm-none-eabi-objdump','arm-none-eabi-objcopy','arm-none-eabi-size','arm-none-eabi-readelf')) {
        $version = (& $tool --version) -join "`n"
        if ($LASTEXITCODE -ne 0) { throw "Layout tool unavailable: $tool" }
        $versions[$tool] = [ordered]@{path=(Get-Command $tool -ErrorAction Stop).Source;version=$version}
    }
    $symbols = @([regex]::Matches($nm, '(?m)^([0-9a-fA-F]+)\s+([0-9a-fA-F]+)\s+([A-Za-z])\s+(.+?)\r?$') | ForEach-Object {
        [pscustomobject]@{address=[Convert]::ToUInt32($_.Groups[1].Value,16);bytes=[Convert]::ToUInt32($_.Groups[2].Value,16);kind=$_.Groups[3].Value;name=$_.Groups[4].Value}
    })
    $required = @('CortexOS::protected_app::command','CortexOS::protected_app::rx','CortexOS::protected_app::tx',
        'CortexOS::protected_app::health','CortexOS::protected_app::sender','CortexOS::protected_boot::register',
        'CortexOS::bsp::f411_nucleo::BoardContext::take','CortexOS::bsp::f411_nucleo::BoardContext::emit_boot_banner',
        'CortexOS::kernel::init','CortexOS::kernel::prepare_start_with_systick','CortexOS::kernel::prepare_start_with_interrupts','CortexOS::kernel::start_prepared',
        'CortexOS::protected_startup::initialize','CortexOS::protected_startup::run',
        'CortexOS::task::protection::COPIES',
        'CortexOS::task::protection::channels::STATE','CortexOS::task::protection::WAITS',
        'CortexOS::task::protection::SERVICES')
    foreach ($name in $required) {
        if (@($symbols | Where-Object { $_.name -eq $name -or $_.name.StartsWith("$name.") }).Count -eq 0) {
            throw "Layout call graph or storage was removed: $name"
        }
    }
    foreach ($name in @('USART1','USART2','__cortexos_memory_fault')) {
        if (@($symbols | Where-Object name -eq $name).Count -eq 0) { throw "Layout handler missing: $name" }
    }
    if (@($symbols | Where-Object { $_.name -match 'CortexOS::cnc_sender::(CORE|JOB)|CortexOS::app::CMD_POOL' }).Count) {
        throw 'Legacy writable business state retained in protected layout'
    }
    $allocated = @([regex]::Matches($sections, '(?m)^\s*\d+\s+(\S+)\s+([0-9a-fA-F]+)\s+([0-9a-fA-F]+)\s+([0-9a-fA-F]+)\s+[0-9a-fA-F]+\s+2\*\*\d+\r?\n\s+([^\r\n]+)') | ForEach-Object {
        if ($_.Groups[5].Value -match '\bALLOC\b' -and [Convert]::ToUInt32($_.Groups[2].Value,16) -gt 0) {
            [pscustomobject]@{name=$_.Groups[1].Value;bytes=[Convert]::ToUInt32($_.Groups[2].Value,16);vma=[Convert]::ToUInt32($_.Groups[3].Value,16);lma=[Convert]::ToUInt32($_.Groups[4].Value,16);flags=$_.Groups[5].Value}
        }
    })
    if ($allocated.Count -eq 0) { throw 'No allocated layout sections' }
    $flashEnd = [long]0x08000000
    $ramEnd = [long]0x20000000
    foreach ($section in $allocated) {
        $end = [long]$section.vma + $section.bytes
        if ($section.vma -ge 0x08000000 -and $end -le 0x08080000) {
            $flashEnd = [Math]::Max($flashEnd,$end)
        } elseif ($section.vma -ge 0x20000000 -and $end -le 0x20010000) {
            $ramEnd = [Math]::Max($ramEnd,$end)
        } else { throw "Allocated section outside frozen Flash/kernel RAM: $($section.name)" }
        if ($section.flags -match '\bLOAD\b') {
            $loadEnd = [long]$section.lma + $section.bytes
            if ($section.lma -lt 0x08000000 -or $loadEnd -gt 0x08080000) {
                throw "Load section outside frozen Flash: $($section.name)"
            }
            $flashEnd = [Math]::Max($flashEnd,$loadEnd)
        }
    }
    $record = @($symbols | Where-Object name -eq 'CORTEXOS_LAYOUT_RECORDS')
    if ($record.Count -ne 1 -or $record[0].bytes -ne 336) { throw 'Invalid layout descriptor symbol' }
    $ro = [regex]::Match($sections, '(?m)^\s*\d+\s+\.rodata\s+([0-9a-fA-F]+)\s+([0-9a-fA-F]+)\s+')
    if (-not $ro.Success) { throw 'Missing layout descriptor section' }
    $binary = Join-Path $OutputDirectory 'layout.rodata.bin'
    & arm-none-eabi-objcopy -O binary --only-section=.rodata $Elf $binary
    if ($LASTEXITCODE -ne 0) { throw 'Layout descriptor extraction failed' }
    $bytes = [IO.File]::ReadAllBytes($binary)
    $normalEntry = $null
    if ($Mode -eq 'mpu-entry-layout') {
        $quarantine = @($symbols | Where-Object name -eq '__wrap_Reset')
        $normalReset = @($symbols | Where-Object name -eq 'Reset')
        $resetRef = @($symbols | Where-Object name -eq 'CORTEXOS_ENTRY_AUDIT_RESET')
        if ($quarantine.Count -ne 1 -or $quarantine[0].bytes -ne 6 -or $normalReset.Count -ne 1 -or
            $resetRef.Count -ne 1 -or $quarantine[0].address -eq $normalReset[0].address) {
            throw 'Normal-entry audit requires distinct quarantine and retained Reset'
        }
        $vectorsPath = Join-Path $OutputDirectory 'entry.vector-table.bin'
        $textPath = Join-Path $OutputDirectory 'entry.text.bin'
        & arm-none-eabi-objcopy -O binary --only-section=.vector_table $Elf $vectorsPath
        if ($LASTEXITCODE -ne 0) { throw 'Entry vector extraction failed' }
        & arm-none-eabi-objcopy -O binary --only-section=.text $Elf $textPath
        if ($LASTEXITCODE -ne 0) { throw 'Entry code extraction failed' }
        $vectors = [IO.File]::ReadAllBytes($vectorsPath)
        $textSection = @($allocated | Where-Object name -eq '.text')
        if ($vectors.Length -lt 8 -or $textSection.Count -ne 1 -or
            [BitConverter]::ToUInt32($vectors,0) -ne 0x20020000 -or
            [BitConverter]::ToUInt32($vectors,4) -ne ($quarantine[0].address -bor 1)) {
            throw 'Normal-entry audit reset vector was not quarantined'
        }
        $code = [IO.File]::ReadAllBytes($textPath)
        $start = [long]$quarantine[0].address - $textSection[0].vma
        if ($start -lt 0 -or $start + 6 -gt $code.Length -or
            [BitConverter]::ToString($code,[int]$start,6) -ne '72-B6-30-BF-FD-E7') {
            throw 'Normal-entry quarantine must be exactly CPSID / WFI / self-loop'
        }
        $reference = [long]$resetRef[0].address - [Convert]::ToUInt32($ro.Groups[2].Value,16)
        if ($reference -lt 0 -or $reference + $resetRef[0].bytes -gt $bytes.Length -or
            [BitConverter]::ToUInt32($bytes,[int]$reference) -ne ($normalReset[0].address -bor 1)) {
            throw 'Normal-entry audit lost the original Reset reference'
        }
        $markers = [Text.Encoding]::ASCII.GetString($bytes,[int]$reference,[int]$resetRef[0].bytes)
        if (-not $markers.Contains('CORTEXOS_LINK_AUDIT_ONLY_V1') -or -not $markers.Contains('CORTEXOS_NORMAL_ENTRY_AUDIT_V1')) {
            throw 'Normal-entry audit markers missing from retained read-only object'
        }
        $header = (& arm-none-eabi-readelf -h $Elf) -join "`n"
        if ($LASTEXITCODE -ne 0) { throw 'Entry ELF header extraction failed' }
        $header | Set-Content (Join-Path $OutputDirectory 'entry.header.txt') -Encoding UTF8
        $entry = [regex]::Matches($header,'Entry point address:\s+0x([0-9a-fA-F]+)')
        if ($entry.Count -ne 1 -or [Convert]::ToUInt32($entry[0].Groups[1].Value,16) -ne ($quarantine[0].address -bor 1)) {
            throw 'Normal-entry audit ELF entry point was not quarantined'
        }
        $normalEntry = [ordered]@{quarantine_address=$quarantine[0].address;quarantine_bytes=6;quarantine_hex='72b630bffde7';
            reset_vector=[BitConverter]::ToUInt32($vectors,4);elf_entry=[Convert]::ToUInt32($entry[0].Groups[1].Value,16);
            retained_reset_address=$normalReset[0].address;reference_address=$resetRef[0].address;
            quarantine_verified=$true;normal_main_parent_verified=$false;normal_app_verified=$false}
    }
    $offset = [long]$record[0].address - [Convert]::ToUInt32($ro.Groups[2].Value,16)
    if (-not [BitConverter]::IsLittleEndian -or $offset -lt 0 -or $offset + 336 -gt $bytes.Length) {
        throw 'Layout descriptor outside extracted section'
    }
    $words = @(0..83 | ForEach-Object { [BitConverter]::ToUInt32($bytes, [int]($offset + 4 * $_)) })
    $contextSymbol = @($symbols | Where-Object name -eq 'CORTEXOS_CONTEXT_LAYOUT')
    if ($contextSymbol.Count -ne 1 -or $contextSymbol[0].bytes -ne 32) { throw 'Invalid context descriptor symbol' }
    $contextOffset = [long]$contextSymbol[0].address - [Convert]::ToUInt32($ro.Groups[2].Value,16)
    if ($contextOffset -lt 0 -or $contextOffset + 32 -gt $bytes.Length) { throw 'Context descriptor outside extracted section' }
    $contextWords = @(0..7 | ForEach-Object { [BitConverter]::ToUInt32($bytes, [int]($contextOffset + 4 * $_)) })
    $expectedContext = @(0x43584652,1,40,32,104,104,4,0)
    foreach ($i in 0..7) {
        if ($contextWords[$i] -ne $expectedContext[$i]) { throw "Unsupported context descriptor field: $i" }
    }
    $context = [ordered]@{address=$contextSymbol[0].address;version=1;basic_software_bytes=40;basic_hardware_bytes=32;extended_software_bytes=104;extended_hardware_bytes=104;max_alignment_bytes=4}
    if ($words[0] -ne 0x43584F53 -or $words[1] -ne 2 -or $words[2] -ne 5 -or $words[3] -ne 16) {
        throw 'Unsupported layout descriptor schema'
    }
    $names = @('sender','command','health','rx','tx')
    $starts = @(0x20010000,0x20018000,0x2001A000,0x2001C000,0x2001D000)
    $arenaBytes = @(32768,8192,8192,4096,4096)
    $stackBytes = @(8192,4096,4096,2048,2048)
    $domains = @(foreach ($i in 0..4) {
        $n = 4 + 16 * $i
        $dataBytes = [long]$words[$n+2] - $words[$n]
        if ($words[$n] -ne $starts[$i] -or $words[$n+1] -ne $arenaBytes[$i] -or $words[$n+3] -ne $stackBytes[$i] -or
            $words[$n+2] + $words[$n+3] -ne $words[$n] + $words[$n+1] -or $words[$n+6] -ne 32 -or $words[$n+7] -ne 0 -or
            $words[$n+4] -eq 0 -or $words[$n+4] -ge $dataBytes -or $words[$n+5] -eq 0 -or
            ($words[$n+5] -band ($words[$n+5]-1)) -ne 0 -or ($words[$n] % $words[$n+5]) -ne 0) {
            throw "Protected layout contract mismatch: $($names[$i])"
        }
        # Independently account for the ARM bootstrap and both alignment gaps;
        # values in the descriptor come from the production const image planner.
        $headerStart = [long]$words[$n+8]
        $headerBytes = [long]$words[$n+9]
        $stateStart = [long]$words[$n+10]
        $stateEnd = [long]$words[$n+11]
        $headerEnd = $headerStart + $headerBytes
        $expectedState = $headerEnd + (($words[$n+5] - ($headerEnd % $words[$n+5])) % $words[$n+5])
        if ($headerStart -ne $words[$n] -or $headerBytes -ne 8 -or $stateStart -ne $expectedState -or
            $stateEnd -ne $stateStart + $words[$n+4] -or $stateEnd -gt $words[$n+2] -or
            $words[$n+12] -ne $headerStart - $words[$n] -or $words[$n+13] -ne $stateStart - $headerEnd -or
            $words[$n+14] -ne $stateEnd - $words[$n] -or $words[$n+15] -ne $words[$n+2] - $stateEnd -or
            [long]$words[$n+14] + $words[$n+15] -ne $dataBytes) {
            throw "Initialized data layout mismatch: $($names[$i])"
        }
        [pscustomobject]@{role=$names[$i];arena_start=$words[$n];arena_bytes=$words[$n+1];stack_start=$words[$n+2];stack_reserved_bytes=$words[$n+3];stack_usable_bytes=$words[$n+3]-32;state_bytes=$words[$n+4];state_alignment=$words[$n+5];data_region_bytes=$dataBytes;guard_bytes=32;permissions=0;header_start=$headerStart;header_bytes=$headerBytes;state_start=$stateStart;state_end=$stateEnd;header_padding_bytes=$words[$n+12];state_padding_bytes=$words[$n+13];data_used_bytes=$words[$n+14];data_free_bytes=$words[$n+15]}
    })
    $size = [regex]::Match($sizeText, '(?m)^\s*(\d+)\s+(\d+)\s+(\d+)\s+\d+\s+[0-9a-fA-F]+\s+')
    if (-not $size.Success) { throw 'Invalid layout size output' }
    $text = [long]$size.Groups[1].Value
    $data = [long]$size.Groups[2].Value
    $bss = [long]$size.Groups[3].Value
    if ($text + $data -gt 512KB -or $data + $bss -gt 64KB) { throw 'Layout exceeds frozen Flash/kernel RAM budget' }
    $frames = (& arm-none-eabi-readelf --debug-dump=frames-interp $Elf) -join "`n"
    if ($LASTEXITCODE -ne 0) { throw 'Frame evidence extraction failed' }
    $frames | Set-Content -LiteralPath (Join-Path $OutputDirectory 'layout.frames.txt') -Encoding UTF8
    $disassembly = (& arm-none-eabi-objdump -d -C $Elf) -join "`n"
    if ($LASTEXITCODE -ne 0) { throw 'Disassembly extraction failed' }
    $disassembly | Set-Content -LiteralPath (Join-Path $OutputDirectory 'layout.disassembly.txt') -Encoding UTF8
    $stackEvidence = $null
    if ($StackAuditPython) {
        $rootNames = @('CortexOS::protected_app::command','CortexOS::protected_app::rx','CortexOS::protected_app::tx',
            'CortexOS::protected_app::health','CortexOS::protected_app::sender','CortexOS::protected_boot::register',
            'CortexOS::bsp::f411_nucleo::BoardContext::take','CortexOS::kernel::init',
            'CortexOS::kernel::prepare_start_with_systick','CortexOS::kernel::prepare_start_with_interrupts','CortexOS::kernel::start_prepared',
            'CortexOS::protected_startup::initialize','CortexOS::protected_startup::run',
            'Reset','SVCall','SysTick','USART1','USART2','__cortexos_memory_fault')
        $roots = @(foreach ($name in $rootNames) {
            $matches = @($symbols | Where-Object { $_.name -eq $name -or $_.name.StartsWith("$name.") })
            if ($matches.Count -ne 1) { throw "Ambiguous stack root: $name" }
            [ordered]@{name=$name;address=$matches[0].address}
        }) + @([ordered]@{name='PendSV';symbol='PendSV'})
        $rootsPath = Join-Path $OutputDirectory 'layout.stack-roots.json'
        $labelsPath = Join-Path $OutputDirectory 'layout.stack-labels.json'
        $stackPath = Join-Path $OutputDirectory 'layout.stack-audit.json'
        $roots | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $rootsPath -Encoding UTF8
        $symbols | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $labelsPath -Encoding UTF8
        $script = Join-Path $PSScriptRoot 'stack_audit.py'
        & $StackAuditPython $script --elf $Elf --roots $rootsPath --labels $labelsPath --output $stackPath 1> (Join-Path $OutputDirectory 'layout.stack-audit.stdout.log') 2> (Join-Path $OutputDirectory 'layout.stack-audit.stderr.log')
        if ($LASTEXITCODE -ne 0) { throw 'Stack evidence extraction failed' }
        $stackEvidence = Get-Content -LiteralPath $stackPath -Raw -Encoding UTF8 | ConvertFrom-Json
        if ($stackEvidence.status -ne 'evidence_extracted' -or $stackEvidence.elf_sha256 -ne (Get-FileHash $Elf -Algorithm SHA256).Hash.ToLowerInvariant() -or $stackEvidence.complete_budget_verified -or $stackEvidence.roots.Count -ne 20) { throw 'Invalid stack evidence identity' }
        foreach ($key in $context.Keys) {
            if ($null -eq $stackEvidence.context_layout -or $stackEvidence.context_layout.$key -ne $context[$key]) { throw "Stack context descriptor mismatch: $key" }
        }
        $legacyEntries = $stackEvidence.first_entry_prefixes.Count -eq 5 -and $stackEvidence.static_first_entries.Count -eq 0
        $staticEntries = $stackEvidence.static_first_entries.Count -eq 5 -and $stackEvidence.first_entry_prefixes.Count -eq 0
        if ((-not $legacyEntries -and -not $staticEntries) -or $stackEvidence.conditional_psp_candidates.Count -ne 5) { throw 'Missing or mixed entry candidate records' }
        $stackEvidence = [ordered]@{path=$stackPath;sha256=(Get-FileHash $stackPath -Algorithm SHA256).Hash;roots=$stackEvidence.roots;tools=$stackEvidence.tools;first_entry_prefixes=$stackEvidence.first_entry_prefixes;static_first_entries=$stackEvidence.static_first_entries;conditional_psp_candidates=$stackEvidence.conditional_psp_candidates;complete_budget_verified=$false}
    }
    $report = [ordered]@{
        schema=2;mode=$Mode;runnable=$false;flash_allowed=$false
        elf=$Elf;firmware_sha256=(Get-FileHash -LiteralPath $Elf -Algorithm SHA256).Hash
        map=$Map;map_sha256=(Get-FileHash -LiteralPath $Map -Algorithm SHA256).Hash
        text_bytes=$text;data_bytes=$data;bss_bytes=$bss;flash_load_bytes=$text+$data;flash_budget_bytes=512KB
        kernel_static_bytes=$data+$bss;kernel_ram_budget_bytes=64KB;task_arenas_bytes=56KB;exception_stack_bytes=8KB
        flash_address_span_bytes=$flashEnd-0x08000000;kernel_address_span_bytes=$ramEnd-0x20000000
        allocated_sections=$allocated;tools=$versions
        descriptor_bytes=336;descriptor_version=2;descriptor_symbol=$record[0];domains=$domains;required_retained_symbols=$required
        context_descriptor_bytes=32;context_layout=$context
        initialized_data_layout_verified=$true;full_call_chain_verified=$false
        frame_evidence=@('layout.frames.txt','layout.disassembly.txt')
        stack_evidence=$stackEvidence
        ram_symbols=@($symbols | Where-Object { $_.address -ge 0x20000000 -and $_.address -lt 0x20010000 -and $_.bytes -gt 0 } | Sort-Object bytes -Descending)
        static_link_verified=$true;complete_budget_verified=$false
        normal_entry=$normalEntry
        limitations=@($(if ($Mode -eq 'mpu-entry-layout') { 'Normal Reset/main retained as static roots; actual reset and ELF entry are quarantined, never runtime acceptance.' }
                       else { 'Link-only root set, not the normal protected APP entry or runtime acceptance.' }),
            'Initialized data includes the production bootstrap and alignment, not the runtime PSP/MSP peak.',
            'No PSP/MSP peak, IRQ nesting, latency, sustained progress or hardware evidence.')
    }
    $path = Join-Path $OutputDirectory 'layout_report.json'
    $report | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $path -Encoding UTF8
    return $path
}
