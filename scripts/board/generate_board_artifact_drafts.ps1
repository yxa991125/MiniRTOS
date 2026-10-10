param(
    [string]$SpecPath,
    [string]$ProfilePath,
    [string[]]$Board = @(),
    [string]$OutDir = '',
    [switch]$Force
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = Split-Path -Parent (Split-Path -Parent $scriptDir)

if ([string]::IsNullOrWhiteSpace($SpecPath)) {
    $SpecPath = Join-Path $repoRoot 'scripts/config/board_specs.json'
}
if ([string]::IsNullOrWhiteSpace($ProfilePath)) {
    $ProfilePath = Join-Path $repoRoot 'scripts/config/board_profiles.json'
}
if ([string]::IsNullOrWhiteSpace($OutDir)) {
    $timestamp = Get-Date -Format 'yyyyMMdd_HHmmss'
    $OutDir = Join-Path (Join-Path $repoRoot 'runs/board_onboarding/artifact_drafts') $timestamp
}

function Get-JsonProp {
    param(
        [object]$Object,
        [Parameter(Mandatory = $true)]
        [string]$Name
    )

    if ($null -eq $Object) {
        return $null
    }
    if ($Object -is [System.Collections.IDictionary]) {
        if ($Object.Contains($Name)) {
            return $Object[$Name]
        }
        return $null
    }

    $prop = $Object.PSObject.Properties[$Name]
    if ($null -eq $prop) {
        return $null
    }
    return $prop.Value
}

function Normalize-BoardToken {
    param([string]$Value)

    if ([string]::IsNullOrWhiteSpace($Value)) {
        return ''
    }
    return $Value.Trim().ToLowerInvariant()
}

function Get-BoardAliasMap {
    param([string]$ProfilesPath)

    $map = @{}
    if (-not (Test-Path -LiteralPath $ProfilesPath)) {
        return $map
    }

    $profiles = Get-Content -LiteralPath $ProfilesPath -Raw -Encoding UTF8 | ConvertFrom-Json
    foreach ($profile in @((Get-JsonProp -Object $profiles -Name 'boards'))) {
        $name = Normalize-BoardToken ([string](Get-JsonProp -Object $profile -Name 'name'))
        if ([string]::IsNullOrWhiteSpace($name)) {
            continue
        }

        $map[$name] = $name
        foreach ($alias in @((Get-JsonProp -Object $profile -Name 'aliases'))) {
            $normalizedAlias = Normalize-BoardToken ([string]$alias)
            if ([string]::IsNullOrWhiteSpace($normalizedAlias)) {
                continue
            }
            $map[$normalizedAlias] = $name
        }
    }

    return $map
}

function Get-BoardProfileMap {
    param([string]$ProfilesPath)

    $map = @{}
    if (-not (Test-Path -LiteralPath $ProfilesPath)) {
        return $map
    }

    $profiles = Get-Content -LiteralPath $ProfilesPath -Raw -Encoding UTF8 | ConvertFrom-Json
    foreach ($profile in @((Get-JsonProp -Object $profiles -Name 'boards'))) {
        $name = Normalize-BoardToken ([string](Get-JsonProp -Object $profile -Name 'name'))
        if ([string]::IsNullOrWhiteSpace($name)) {
            continue
        }
        $map[$name] = $profile
    }

    return $map
}

function Get-RequestedBoardSet {
    param(
        [string[]]$Requested,
        [hashtable]$AliasMap
    )

    $set = @{}
    foreach ($entry in @($Requested)) {
        foreach ($token in @($entry -split '[,;]')) {
            $normalized = Normalize-BoardToken $token
            if ([string]::IsNullOrWhiteSpace($normalized)) {
                continue
            }
            if ($null -ne $AliasMap -and $AliasMap.ContainsKey($normalized)) {
                $normalized = $AliasMap[$normalized]
            }
            $set[$normalized] = $true
        }
    }
    return $set
}

function Get-BoardsFromSpec {
    param([object]$Root)

    $boards = Get-JsonProp -Object $Root -Name 'boards'
    if ($null -ne $boards) {
        return @($boards)
    }
    if ($null -ne (Get-JsonProp -Object $Root -Name 'name')) {
        return @($Root)
    }
    throw "spec file must contain either a board object or a root object with a boards array"
}

function Get-RequiredString {
    param(
        [object]$Object,
        [string]$Name,
        [string]$Path
    )

    $value = [string](Get-JsonProp -Object $Object -Name $Name)
    if ([string]::IsNullOrWhiteSpace($value)) {
        throw "missing required field: $Path.$Name"
    }
    return $value
}

function Test-BoardSelected {
    param(
        [object]$BoardSpec,
        [hashtable]$Filter
    )

    if ($Filter.Count -eq 0) {
        return $true
    }

    $name = Normalize-BoardToken (Get-RequiredString -Object $BoardSpec -Name 'name' -Path 'board')
    if ($Filter.ContainsKey($name)) {
        return $true
    }

    foreach ($alias in @((Get-JsonProp -Object $BoardSpec -Name 'aliases'))) {
        $normalizedAlias = Normalize-BoardToken ([string]$alias)
        if (-not [string]::IsNullOrWhiteSpace($normalizedAlias) -and $Filter.ContainsKey($normalizedAlias)) {
            return $true
        }
    }

    return $false
}

function Get-HalFeature {
    param(
        [string]$Family,
        [string]$Chip
    )

    $chipLower = $Chip.ToLowerInvariant()
    if ($Family -eq 'stm32f4') {
        if ($chipLower -match 'stm32f(\d{3})') {
            return "stm32f4xx-hal/stm32f$($Matches[1])"
        }
        return 'stm32f4xx-hal/<stm32f4xx-device-feature>'
    }
    if ($Family -eq 'stm32f3') {
        if ($chipLower -match 'stm32f303') {
            return 'stm32f3xx-hal/stm32f303xc'
        }
        return 'stm32f3xx-hal/<stm32f3xx-device-feature>'
    }
    if ($Family -eq 'stm32f1') {
        return 'dep:stm32f1'
    }
    return '<hal-feature>'
}

function New-MemoryScript {
    param([object]$BoardSpec)

    $name = Get-RequiredString -Object $BoardSpec -Name 'name' -Path 'board'
    $chip = Get-JsonProp -Object $BoardSpec -Name 'chip'
    $memory = Get-JsonProp -Object $BoardSpec -Name 'memory'
    $flash = Get-JsonProp -Object $memory -Name 'flash'
    $ram = Get-JsonProp -Object $memory -Name 'ram'
    $chipName = Get-RequiredString -Object $chip -Name 'name' -Path 'chip'
    $flashOrigin = Get-RequiredString -Object $flash -Name 'origin' -Path 'memory.flash'
    $flashLength = Get-RequiredString -Object $flash -Name 'length' -Path 'memory.flash'
    $ramOrigin = Get-RequiredString -Object $ram -Name 'origin' -Path 'memory.ram'
    $ramLength = Get-RequiredString -Object $ram -Name 'length' -Path 'memory.ram'

    return @(
        "/* $chipName $name draft generated from board spec. Review before use. */"
        'MEMORY'
        '{'
        "  FLASH : ORIGIN = $flashOrigin, LENGTH = $flashLength"
        "  RAM   : ORIGIN = $ramOrigin, LENGTH = $ramLength"
        '}'
        ''
        '_stack_start = ORIGIN(RAM) + LENGTH(RAM);'
        '__STACK_START = _stack_start;'
    ) -join "`r`n"
}

function New-BoardProfileEntry {
    param(
        [object]$BoardSpec,
        [object]$ExistingProfile
    )

    $name = Get-RequiredString -Object $BoardSpec -Name 'name' -Path 'board'
    $feature = Get-RequiredString -Object $BoardSpec -Name 'feature' -Path 'board'
    $chip = Get-JsonProp -Object $BoardSpec -Name 'chip'
    $runner = Get-JsonProp -Object $BoardSpec -Name 'runner'
    $uart = Get-JsonProp -Object $BoardSpec -Name 'uart'
    $appUart = Get-JsonProp -Object $uart -Name 'app'
    $capabilities = Get-JsonProp -Object $BoardSpec -Name 'capabilities'
    $existingSupports = Get-JsonProp -Object $ExistingProfile -Name 'supports'

    $aliases = @("board-$name")
    if ($null -ne $ExistingProfile) {
        $existingAliases = @((Get-JsonProp -Object $ExistingProfile -Name 'aliases'))
        if ($existingAliases.Count -gt 0) {
            $aliases = $existingAliases
        }
    }

    $smokeReadTimeoutMs = 5000
    $smokeStartupWindowMs = 3000
    $soakReadSliceMs = 2000
    $soakPauseMs = 100
    $soakStatEvery = 0
    if ($null -ne $ExistingProfile) {
        $existingSmokeReadTimeoutMs = Get-JsonProp -Object $ExistingProfile -Name 'smoke_read_timeout_ms'
        $existingSmokeStartupWindowMs = Get-JsonProp -Object $ExistingProfile -Name 'smoke_startup_window_ms'
        $existingSoakReadSliceMs = Get-JsonProp -Object $ExistingProfile -Name 'soak_read_slice_ms'
        $existingSoakPauseMs = Get-JsonProp -Object $ExistingProfile -Name 'soak_pause_ms'
        $existingSoakStatEvery = Get-JsonProp -Object $ExistingProfile -Name 'soak_stat_every'

        if ($null -ne $existingSmokeReadTimeoutMs) { $smokeReadTimeoutMs = [int]$existingSmokeReadTimeoutMs }
        if ($null -ne $existingSmokeStartupWindowMs) { $smokeStartupWindowMs = [int]$existingSmokeStartupWindowMs }
        if ($null -ne $existingSoakReadSliceMs) { $soakReadSliceMs = [int]$existingSoakReadSliceMs }
        if ($null -ne $existingSoakPauseMs) { $soakPauseMs = [int]$existingSoakPauseMs }
        if ($null -ne $existingSoakStatEvery) { $soakStatEvery = [int]$existingSoakStatEvery }
    }

    $benchSupport = [bool](Get-JsonProp -Object $capabilities -Name 'bench')
    $uartProbeSupport = [bool](Get-JsonProp -Object $capabilities -Name 'uart_probe')
    if ($null -ne $existingSupports) {
        $existingBenchSupport = Get-JsonProp -Object $existingSupports -Name 'bench'
        $existingUartProbeSupport = Get-JsonProp -Object $existingSupports -Name 'uart_probe'
        if ($null -ne $existingBenchSupport) { $benchSupport = [bool]$existingBenchSupport }
        if ($null -ne $existingUartProbeSupport) { $uartProbeSupport = [bool]$existingUartProbeSupport }
    }

    return [ordered]@{
        name = $name
        aliases = @($aliases)
        feature = $feature
        target = (Get-RequiredString -Object $chip -Name 'target' -Path 'chip')
        chip = (Get-RequiredString -Object $chip -Name 'name' -Path 'chip')
        baud = [int](Get-RequiredString -Object $appUart -Name 'baud' -Path 'uart.app')
        probe_protocol = (Get-RequiredString -Object $runner -Name 'probe_protocol' -Path 'runner')
        smoke_read_timeout_ms = $smokeReadTimeoutMs
        smoke_startup_window_ms = $smokeStartupWindowMs
        soak_read_slice_ms = $soakReadSliceMs
        soak_pause_ms = $soakPauseMs
        soak_stat_every = $soakStatEvery
        supports = [ordered]@{
            bench = $benchSupport
            uart_probe = $uartProbeSupport
        }
        draft_notes = @(
            'Review aliases and smoke/soak timing before merging into scripts/config/board_profiles.json.',
            'This draft is not written to the official profile file.'
        )
    }
}

function New-CargoFeatureSuggestion {
    param([object]$BoardSpec)

    $feature = Get-RequiredString -Object $BoardSpec -Name 'feature' -Path 'board'
    $chip = Get-JsonProp -Object $BoardSpec -Name 'chip'
    $family = Get-RequiredString -Object $chip -Name 'family' -Path 'chip'
    $chipName = Get-RequiredString -Object $chip -Name 'name' -Path 'chip'
    $halFeature = Get-HalFeature -Family $family -Chip $chipName

    if ($family -eq 'stm32f4') {
        return ('{0} = ["dep:stm32f4xx-hal", "{1}"]' -f $feature, $halFeature)
    }
    if ($family -eq 'stm32f3') {
        return ('{0} = ["dep:stm32f3xx-hal", "{1}", "stm32f3xx-hal/rt"]' -f $feature, $halFeature)
    }
    if ($family -eq 'stm32f1') {
        return ('{0} = ["dep:stm32f1"]' -f $feature)
    }
    return ('{0} = ["{1}"]' -f $feature, $halFeature)
}

function New-RouterSuggestion {
    param([object]$BoardSpec)

    $feature = Get-RequiredString -Object $BoardSpec -Name 'feature' -Path 'board'
    $module = Get-RequiredString -Object $BoardSpec -Name 'bsp_module' -Path 'board'

    return @(
        ('#[cfg(feature = "{0}")]' -f $feature)
        ("pub mod $module;")
        ''
        ('#[cfg(feature = "{0}")]' -f $feature)
        ("pub use $module as current;")
        ''
        ('// Also add "{0}" to the no-board and multi-board compile_error! guards.' -f $feature)
    ) -join "`r`n"
}

function New-BspScaffoldNote {
    param([object]$BoardSpec)

    $name = Get-RequiredString -Object $BoardSpec -Name 'name' -Path 'board'
    $module = Get-RequiredString -Object $BoardSpec -Name 'bsp_module' -Path 'board'
    $chip = Get-JsonProp -Object $BoardSpec -Name 'chip'
    $family = Get-RequiredString -Object $chip -Name 'family' -Path 'chip'

    return @(
        '# BSP scaffold note'
        ''
        ("- Board: ``{0}``" -f $name)
        ("- BSP module: ``src/bsp/{0}.rs``" -f $module)
        ("- Family: ``{0}``" -f $family)
        ''
        'This tool does not generate a complete BSP implementation. Suggested manual steps:'
        ''
        ("1. Pick an existing ``{0}`` BSP as the manual starting point." -f $family)
        '2. Review AppUart, optional external link, LED, PWM, watchdog, and capability facts against the board documentation.'
        ("3. Add or adjust ``Cargo.toml`` features, ``src/bsp/mod.rs`` routing, and ``memory/{0}.x``." -f $name)
        ("4. Run ``scripts/board/check_board_onboarding.ps1 -Board {0}``." -f $name)
        ''
        'This file is only an onboarding checklist. It does not mean the BSP was generated or validated.'
    ) -join "`r`n"
}

if (-not (Test-Path -LiteralPath $SpecPath)) {
    throw "spec file not found: $SpecPath"
}

$specRoot = Get-Content -LiteralPath $SpecPath -Raw -Encoding UTF8 | ConvertFrom-Json
$boards = Get-BoardsFromSpec -Root $specRoot
$aliasMap = Get-BoardAliasMap -ProfilesPath $ProfilePath
$profileMap = Get-BoardProfileMap -ProfilesPath $ProfilePath
$filter = Get-RequestedBoardSet -Requested $Board -AliasMap $aliasMap

$resolvedOutDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutDir)
if ((Test-Path -LiteralPath $resolvedOutDir) -and -not $Force) {
    throw "output directory already exists: $resolvedOutDir (use -Force to overwrite)"
}
New-Item -ItemType Directory -Force -Path $resolvedOutDir | Out-Null

$generated = New-Object System.Collections.Generic.List[object]
foreach ($boardSpec in @($boards)) {
    $name = Get-RequiredString -Object $boardSpec -Name 'name' -Path 'board'
    if (-not (Test-BoardSelected -BoardSpec $boardSpec -Filter $filter)) {
        continue
    }

    $boardOutDir = Join-Path $resolvedOutDir $name
    New-Item -ItemType Directory -Force -Path $boardOutDir | Out-Null

    $memoryPath = Join-Path $boardOutDir "memory.$name.x"
    $profileEntryPath = Join-Path $boardOutDir 'board_profile_entry.json'
    $cargoPath = Join-Path $boardOutDir 'cargo_feature_suggestion.txt'
    $routerPath = Join-Path $boardOutDir 'bsp_router_suggestion.rs'
    $bspNotePath = Join-Path $boardOutDir 'bsp_scaffold_note.md'

    New-MemoryScript -BoardSpec $boardSpec | Set-Content -LiteralPath $memoryPath -Encoding UTF8
    $existingProfile = $null
    $normalizedName = Normalize-BoardToken $name
    if ($profileMap.ContainsKey($normalizedName)) {
        $existingProfile = $profileMap[$normalizedName]
    }

    New-BoardProfileEntry -BoardSpec $boardSpec -ExistingProfile $existingProfile | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $profileEntryPath -Encoding UTF8
    New-CargoFeatureSuggestion -BoardSpec $boardSpec | Set-Content -LiteralPath $cargoPath -Encoding UTF8
    New-RouterSuggestion -BoardSpec $boardSpec | Set-Content -LiteralPath $routerPath -Encoding UTF8
    New-BspScaffoldNote -BoardSpec $boardSpec | Set-Content -LiteralPath $bspNotePath -Encoding UTF8

    $generated.Add([pscustomobject]@{
        board = $name
        directory = $boardOutDir
        files = @($memoryPath, $profileEntryPath, $cargoPath, $routerPath, $bspNotePath)
    })
}

if ($generated.Count -eq 0) {
    throw "no boards selected from $SpecPath"
}

$manifestPath = Join-Path $resolvedOutDir 'artifact_drafts_manifest.json'
[pscustomobject]@{
    generated_at = (Get-Date).ToString('o')
    spec = $SpecPath
    profile = $ProfilePath
    board_filter = @($Board)
    output_dir = $resolvedOutDir
    note = 'Draft artifacts only. Nothing was written to official project configuration files.'
    generated = @($generated.ToArray())
} | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $manifestPath -Encoding UTF8

Write-Host "artifact drafts: $resolvedOutDir"
Write-Host "manifest:        $manifestPath"
