param(
    [Parameter(Mandatory = $true)]
    [string]$Name,
    [string]$FromExistingBoard = '',
    [string]$SpecPath = '',
    [string]$ProfilePath = '',
    [string]$Chip = '',
    [string]$Family = '',
    [string]$Target = '',
    [string]$Feature = '',
    [string]$BspModule = '',
    [string]$FlashOrigin = '0x08000000',
    [string]$FlashLength = '<FLASH_LENGTH>',
    [string]$RamOrigin = '0x20000000',
    [string]$RamLength = '<RAM_LENGTH>',
    [string]$ProbeProtocol = 'swd',
    [string]$AppUartInstance = '<USARTx>',
    [string]$AppUartTx = '<TX_PIN>',
    [string]$AppUartRx = '<RX_PIN>',
    [int]$AppUartBaud = 115200,
    [string]$LedPin = '<LED_PIN>',
    [ValidateSet('high', 'low')]
    [string]$LedActive = 'high',
    [string]$PwmTimer = '<TIMx>',
    [int]$PwmChannel = 1,
    [string]$PwmPin = '<PWM_PIN>',
    [switch]$ExternalLinkSupported,
    [string]$ExternalLinkInstance = '<USARTx>',
    [string]$ExternalLinkTx = '<TX_PIN>',
    [string]$ExternalLinkRx = '<RX_PIN>',
    [int]$ExternalLinkBaud = 115200,
    [switch]$SupportsBench,
    [switch]$DisableBench,
    [switch]$SupportsUartProbe,
    [switch]$DisableUartProbe,
    [switch]$DisableExternalLink,
    [string]$OutPath = '',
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

function Normalize-BoardName {
    param([string]$Value)
    $normalized = $Value.Trim().ToLowerInvariant()
    $normalized = $normalized -replace '[^a-z0-9]+', '-'
    $normalized = $normalized.Trim('-')
    if ([string]::IsNullOrWhiteSpace($normalized)) {
        throw "board name '$Value' cannot be normalized"
    }
    return $normalized
}

function Infer-Family {
    param([string]$ChipName)
    $lower = $ChipName.Trim().ToLowerInvariant()
    if ($lower -match '^stm32f1') {
        return 'stm32f1'
    }
    if ($lower -match '^stm32f3') {
        return 'stm32f3'
    }
    if ($lower -match '^stm32f4') {
        return 'stm32f4'
    }
    return '<FAMILY>'
}

function Infer-Target {
    param([string]$FamilyName)
    switch ($FamilyName) {
        'stm32f1' { return 'thumbv7m-none-eabi' }
        'stm32f3' { return 'thumbv7em-none-eabihf' }
        'stm32f4' { return 'thumbv7em-none-eabihf' }
        default { return '<TARGET>' }
    }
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

function Set-JsonProp {
    param(
        [object]$Object,
        [Parameter(Mandatory = $true)]
        [string]$Name,
        [Parameter(Mandatory = $true)]
        [AllowNull()]
        [object]$Value
    )

    if ($null -eq $Object) {
        throw "cannot set property '$Name' on null object"
    }
    if ($Object -is [System.Collections.IDictionary]) {
        $Object[$Name] = $Value
        return
    }

    $prop = $Object.PSObject.Properties[$Name]
    if ($null -eq $prop) {
        $Object | Add-Member -NotePropertyName $Name -NotePropertyValue $Value
    } else {
        $prop.Value = $Value
    }
}

function Find-BoardSpec {
    param(
        [object[]]$Boards,
        [string]$BoardName
    )

    $normalized = $BoardName.Trim().ToLowerInvariant()
    foreach ($board in @($Boards)) {
        if ([string](Get-JsonProp -Object $board -Name 'name') -eq $normalized) {
            return $board
        }
    }
    return $null
}

function Resolve-BoardAlias {
    param(
        [string]$BoardName,
        [string]$ProfilesPath
    )

    $normalized = $BoardName.Trim().ToLowerInvariant()
    if (-not (Test-Path -LiteralPath $ProfilesPath)) {
        return $normalized
    }

    $profiles = Get-Content -LiteralPath $ProfilesPath -Raw -Encoding UTF8 | ConvertFrom-Json
    foreach ($profile in @($profiles.boards)) {
        if ([string]$profile.name -eq $normalized) {
            return [string]$profile.name
        }
        foreach ($alias in @($profile.aliases)) {
            if ([string]$alias -eq $normalized) {
                return [string]$profile.name
            }
        }
    }

    return $normalized
}

function New-ExternalLinkSpec {
    param(
        [bool]$Supported
    )

    if ($Supported) {
        return [ordered]@{
            supported = $true
            role = 'CncUart'
            instance = $ExternalLinkInstance
            tx = $ExternalLinkTx
            rx = $ExternalLinkRx
            baud = $ExternalLinkBaud
            usage = 'optional_direct_external_link'
        }
    }

    return [ordered]@{
        supported = $false
        role = 'CncUart'
        reason = 'No direct external-device UART assigned in this draft.'
    }
}

$boardName = Normalize-BoardName -Value $Name
if ([string]::IsNullOrWhiteSpace($Feature)) {
    $Feature = "board-$boardName"
}
if ([string]::IsNullOrWhiteSpace($BspModule)) {
    $BspModule = ($boardName -replace '-', '_')
}
if ([string]::IsNullOrWhiteSpace($OutPath)) {
    $templateDir = Join-Path $repoRoot 'runs/board_onboarding/templates'
    $OutPath = Join-Path $templateDir ("$boardName.board_spec.template.json")
}

$template = $null
if (-not [string]::IsNullOrWhiteSpace($FromExistingBoard)) {
    if (-not (Test-Path -LiteralPath $SpecPath)) {
        throw "board spec file not found: $SpecPath"
    }
    $spec = Get-Content -LiteralPath $SpecPath -Raw -Encoding UTF8 | ConvertFrom-Json
    $source = Find-BoardSpec -Boards @($spec.boards) -BoardName $FromExistingBoard
    if ($null -eq $source) {
        $resolvedSourceName = Resolve-BoardAlias -BoardName $FromExistingBoard -ProfilesPath $ProfilePath
        if ($resolvedSourceName -ne $FromExistingBoard.Trim().ToLowerInvariant()) {
            $source = Find-BoardSpec -Boards @($spec.boards) -BoardName $resolvedSourceName
        }
    }
    if ($null -eq $source) {
        throw "source board '$FromExistingBoard' not found in $SpecPath or aliases from $ProfilePath"
    }
    $template = ($source | ConvertTo-Json -Depth 8) | ConvertFrom-Json
} else {
    if ([string]::IsNullOrWhiteSpace($Chip)) {
        throw "-Chip is required unless -FromExistingBoard is used"
    }
    if ([string]::IsNullOrWhiteSpace($Family)) {
        $Family = Infer-Family -ChipName $Chip
    }
    if ([string]::IsNullOrWhiteSpace($Target)) {
        $Target = Infer-Target -FamilyName $Family
    }

    $externalLink = New-ExternalLinkSpec -Supported ([bool]$ExternalLinkSupported)
    $template = [ordered]@{
        name = $boardName
        status = 'draft'
        feature = $Feature
        bsp_module = $BspModule
        chip = [ordered]@{
            name = $Chip
            family = $Family
            target = $Target
        }
        memory = [ordered]@{
            flash = [ordered]@{
                origin = $FlashOrigin
                length = $FlashLength
            }
            ram = [ordered]@{
                origin = $RamOrigin
                length = $RamLength
            }
            bootloader_offset = '0K'
        }
        runner = [ordered]@{
            probe_protocol = $ProbeProtocol
        }
        uart = [ordered]@{
            app = [ordered]@{
                supported = $true
                role = 'AppUart'
                instance = $AppUartInstance
                tx = $AppUartTx
                rx = $AppUartRx
                baud = $AppUartBaud
            }
            external_link = $externalLink
        }
        controls = [ordered]@{
            leds = @(
                [ordered]@{
                    name = 'led0'
                    pin = $LedPin
                    active = $LedActive
                }
            )
            pwm = @(
                [ordered]@{
                    name = 'pwm0'
                    timer = $PwmTimer
                    channel = $PwmChannel
                    pin = $PwmPin
                }
            )
        }
        capabilities = [ordered]@{
            default_app = $true
            bench = [bool]$SupportsBench
            uart_probe = [bool]$SupportsUartProbe
            bridge_transport = $true
            direct_external_link = [bool]$ExternalLinkSupported
            cnc_sender_runtime = if ($ExternalLinkSupported) { 'optional' } else { 'bridge_only_or_none' }
        }
    }
}

Set-JsonProp -Object $template -Name 'name' -Value $boardName
Set-JsonProp -Object $template -Name 'status' -Value 'draft'
Set-JsonProp -Object $template -Name 'feature' -Value $Feature
Set-JsonProp -Object $template -Name 'bsp_module' -Value $BspModule

$chipSpec = Get-JsonProp -Object $template -Name 'chip'
if ($PSBoundParameters.ContainsKey('Chip')) {
    Set-JsonProp -Object $chipSpec -Name 'name' -Value $Chip
}
if ($PSBoundParameters.ContainsKey('Family')) {
    Set-JsonProp -Object $chipSpec -Name 'family' -Value $Family
}
if ($PSBoundParameters.ContainsKey('Target')) {
    Set-JsonProp -Object $chipSpec -Name 'target' -Value $Target
}

$memorySpec = Get-JsonProp -Object $template -Name 'memory'
$flashSpec = Get-JsonProp -Object $memorySpec -Name 'flash'
$ramSpec = Get-JsonProp -Object $memorySpec -Name 'ram'
if ($PSBoundParameters.ContainsKey('FlashOrigin')) {
    Set-JsonProp -Object $flashSpec -Name 'origin' -Value $FlashOrigin
}
if ($PSBoundParameters.ContainsKey('FlashLength')) {
    Set-JsonProp -Object $flashSpec -Name 'length' -Value $FlashLength
}
if ($PSBoundParameters.ContainsKey('RamOrigin')) {
    Set-JsonProp -Object $ramSpec -Name 'origin' -Value $RamOrigin
}
if ($PSBoundParameters.ContainsKey('RamLength')) {
    Set-JsonProp -Object $ramSpec -Name 'length' -Value $RamLength
}

$runnerSpec = Get-JsonProp -Object $template -Name 'runner'
if ($PSBoundParameters.ContainsKey('ProbeProtocol')) {
    Set-JsonProp -Object $runnerSpec -Name 'probe_protocol' -Value $ProbeProtocol
}

$uartSpec = Get-JsonProp -Object $template -Name 'uart'
$appUartSpec = Get-JsonProp -Object $uartSpec -Name 'app'
if ($PSBoundParameters.ContainsKey('AppUartInstance')) {
    Set-JsonProp -Object $appUartSpec -Name 'instance' -Value $AppUartInstance
}
if ($PSBoundParameters.ContainsKey('AppUartTx')) {
    Set-JsonProp -Object $appUartSpec -Name 'tx' -Value $AppUartTx
}
if ($PSBoundParameters.ContainsKey('AppUartRx')) {
    Set-JsonProp -Object $appUartSpec -Name 'rx' -Value $AppUartRx
}
if ($PSBoundParameters.ContainsKey('AppUartBaud')) {
    Set-JsonProp -Object $appUartSpec -Name 'baud' -Value $AppUartBaud
}

if ($ExternalLinkSupported -or $DisableExternalLink) {
    $externalLinkSpec = New-ExternalLinkSpec -Supported ([bool]$ExternalLinkSupported -and -not [bool]$DisableExternalLink)
    Set-JsonProp -Object $uartSpec -Name 'external_link' -Value $externalLinkSpec
}

$controlsSpec = Get-JsonProp -Object $template -Name 'controls'
$ledSpecs = @(Get-JsonProp -Object $controlsSpec -Name 'leds')
$pwmSpecs = @(Get-JsonProp -Object $controlsSpec -Name 'pwm')
if ($ledSpecs.Count -gt 0) {
    if ($PSBoundParameters.ContainsKey('LedPin')) {
        Set-JsonProp -Object $ledSpecs[0] -Name 'pin' -Value $LedPin
    }
    if ($PSBoundParameters.ContainsKey('LedActive')) {
        Set-JsonProp -Object $ledSpecs[0] -Name 'active' -Value $LedActive
    }
}
if ($pwmSpecs.Count -gt 0) {
    if ($PSBoundParameters.ContainsKey('PwmTimer')) {
        Set-JsonProp -Object $pwmSpecs[0] -Name 'timer' -Value $PwmTimer
    }
    if ($PSBoundParameters.ContainsKey('PwmChannel')) {
        Set-JsonProp -Object $pwmSpecs[0] -Name 'channel' -Value $PwmChannel
    }
    if ($PSBoundParameters.ContainsKey('PwmPin')) {
        Set-JsonProp -Object $pwmSpecs[0] -Name 'pin' -Value $PwmPin
    }
}

$capabilitySpec = Get-JsonProp -Object $template -Name 'capabilities'
if ($SupportsBench -or $DisableBench) {
    Set-JsonProp -Object $capabilitySpec -Name 'bench' -Value ([bool]$SupportsBench -and -not [bool]$DisableBench)
}
if ($SupportsUartProbe -or $DisableUartProbe) {
    Set-JsonProp -Object $capabilitySpec -Name 'uart_probe' -Value ([bool]$SupportsUartProbe -and -not [bool]$DisableUartProbe)
}
if ($ExternalLinkSupported -or $DisableExternalLink) {
    $directExternalLink = [bool]$ExternalLinkSupported -and -not [bool]$DisableExternalLink
    Set-JsonProp -Object $capabilitySpec -Name 'direct_external_link' -Value $directExternalLink
    Set-JsonProp -Object $capabilitySpec -Name 'cnc_sender_runtime' -Value $(if ($directExternalLink) { 'optional' } else { 'bridge_only_or_none' })
}

Set-JsonProp -Object $template -Name 'notes' -Value @(
    'Draft generated by scripts/board/new_board_spec_template.ps1.',
    'Copy into scripts/config/board_specs.json only after replacing placeholders and checking against board documentation.',
    'This template does not generate memory.x, Cargo features, BSP router code, or BSP implementation.'
)

$resolvedOutPath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutPath)
$outDir = Split-Path -Parent $resolvedOutPath
if (-not (Test-Path -LiteralPath $outDir)) {
    New-Item -ItemType Directory -Force -Path $outDir | Out-Null
}
if ((Test-Path -LiteralPath $resolvedOutPath) -and -not $Force) {
    throw "output file already exists: $resolvedOutPath (use -Force to overwrite)"
}

$template | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $resolvedOutPath -Encoding UTF8
Write-Host "board spec template: $resolvedOutPath"
