param(
    [string]$SpecPath,
    [string]$ProfilePath,
    [string]$MemoryDir,
    [string]$CargoToml,
    [string]$BspRouter,
    [string[]]$Board = @(),
    [switch]$EmitReport,
    [switch]$EmitManifest,
    [string]$ReportDir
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
if ([string]::IsNullOrWhiteSpace($MemoryDir)) {
    $MemoryDir = Join-Path $repoRoot 'memory'
}
if ([string]::IsNullOrWhiteSpace($CargoToml)) {
    $CargoToml = Join-Path $repoRoot 'Cargo.toml'
}
if ([string]::IsNullOrWhiteSpace($BspRouter)) {
    $BspRouter = Join-Path $repoRoot 'src/bsp/mod.rs'
}
if ([string]::IsNullOrWhiteSpace($ReportDir)) {
    $ReportDir = Join-Path $repoRoot 'runs/board_onboarding'
}

$script:issues = New-Object System.Collections.Generic.List[object]

function Add-Issue {
    param(
        [string]$Board,
        [ValidateSet('ERROR', 'WARN', 'INFO')]
        [string]$Severity,
        [string]$Message
    )

    $script:issues.Add([pscustomobject]@{
        board = $Board
        severity = $Severity
        message = $Message
    })
}

function Get-Prop {
    param(
        [Parameter(Mandatory = $true)]
        [object]$Object,
        [Parameter(Mandatory = $true)]
        [string]$Name
    )

    $prop = $Object.PSObject.Properties[$Name]
    if ($null -eq $prop) {
        return $null
    }
    return $prop.Value
}

function Require-String {
    param(
        [string]$Board,
        [object]$Object,
        [string]$Name,
        [string]$Path
    )

    $value = Get-Prop -Object $Object -Name $Name
    if ([string]::IsNullOrWhiteSpace([string]$value)) {
        Add-Issue -Board $Board -Severity ERROR -Message "missing required string: $Path.$Name"
        return $null
    }
    return [string]$value
}

function Normalize-Origin {
    param([string]$Value)
    if ([string]::IsNullOrWhiteSpace($Value)) {
        return ''
    }
    if ($Value -match '^0x[0-9a-fA-F]+$') {
        return ('0x{0:X8}' -f [Convert]::ToUInt32($Value, 16))
    }
    return $Value.Trim()
}

function Normalize-Length {
    param([string]$Value)
    if ([string]::IsNullOrWhiteSpace($Value)) {
        return ''
    }
    return $Value.Trim().ToUpperInvariant()
}

function Read-MemoryRegion {
    param(
        [string]$Path,
        [string]$Region
    )

    $text = Get-Content -LiteralPath $Path -Raw -Encoding UTF8
    $pattern = "(?im)^\s*$Region\s*:\s*ORIGIN\s*=\s*(0x[0-9A-Fa-f]+)\s*,\s*LENGTH\s*=\s*([0-9]+[KMG]?)\s*$"
    $match = [regex]::Match($text, $pattern)
    if (-not $match.Success) {
        return $null
    }
    return [pscustomobject]@{
        origin = Normalize-Origin $match.Groups[1].Value
        length = Normalize-Length $match.Groups[2].Value
    }
}

function Find-Profile {
    param(
        [object[]]$Profiles,
        [string]$Name
    )

    foreach ($profile in $Profiles) {
        if ([string]$profile.name -eq $Name) {
            return $profile
        }
    }
    return $null
}

function Get-RequestedBoardNames {
    param(
        [string[]]$Requested,
        [object[]]$Specs,
        [object[]]$Profiles
    )

    $selected = @{}
    foreach ($entry in @($Requested)) {
        foreach ($token in @($entry -split '[,;]')) {
            $normalized = $token.Trim().ToLowerInvariant()
            if ([string]::IsNullOrWhiteSpace($normalized)) {
                continue
            }

            $resolved = $null
            foreach ($specBoard in @($Specs)) {
                if ([string](Get-Prop -Object $specBoard -Name 'name') -eq $normalized) {
                    $resolved = [string](Get-Prop -Object $specBoard -Name 'name')
                    break
                }
            }

            if ([string]::IsNullOrWhiteSpace($resolved)) {
                foreach ($profile in @($Profiles)) {
                    if ([string]$profile.name -eq $normalized) {
                        $resolved = [string]$profile.name
                        break
                    }
                    foreach ($alias in @($profile.aliases)) {
                        if ([string]$alias -eq $normalized) {
                            $resolved = [string]$profile.name
                            break
                        }
                    }
                    if (-not [string]::IsNullOrWhiteSpace($resolved)) {
                        break
                    }
                }
            }

            if ([string]::IsNullOrWhiteSpace($resolved)) {
                throw "unknown board filter '$token'"
            }
            $selected[$resolved] = $true
        }
    }
    return $selected
}

function Test-CargoFeature {
    param(
        [string]$CargoText,
        [string]$Feature
    )

    $escaped = [regex]::Escape($Feature)
    return [regex]::IsMatch($CargoText, "(?m)^\s*$escaped\s*=")
}

function New-TestStep {
    param(
        [string]$Board,
        [string]$Category,
        [string]$Name,
        [string]$Command,
        [bool]$Required,
        [bool]$HardwareRequired,
        [string]$ManualGate,
        [string]$Note
    )

    return [pscustomobject]@{
        board = $Board
        category = $Category
        name = $Name
        command = $Command
        required = $Required
        hardware_required = $HardwareRequired
        manual_gate = $ManualGate
        note = $Note
    }
}

function New-BoardTestManifest {
    param(
        [object[]]$Boards
    )

    $steps = New-Object System.Collections.Generic.List[object]

    foreach ($board in @($Boards)) {
        $name = [string](Get-Prop -Object $board -Name 'name')
        if ([string]::IsNullOrWhiteSpace($name)) {
            continue
        }

        $capabilities = Get-Prop -Object $board -Name 'capabilities'
        if ($null -eq $capabilities) {
            continue
        }

        $steps.Add((New-TestStep `
            -Board $name `
            -Category 'build' `
            -Name 'release_app_build' `
            -Command "powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board $name -Profile release -Mode app" `
            -Required $true `
            -HardwareRequired $false `
            -ManualGate '' `
            -Note 'Compile-only board regression.'))

        if ([bool](Get-Prop -Object $capabilities -Name 'bench')) {
            $steps.Add((New-TestStep `
                -Board $name `
                -Category 'build' `
                -Name 'release_bench_build' `
                -Command "powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board $name -Profile release -Mode bench" `
                -Required $false `
                -HardwareRequired $false `
                -ManualGate '' `
                -Note 'Only boards that explicitly support bench expose this step.'))
        }

        if ([bool](Get-Prop -Object $capabilities -Name 'uart_probe')) {
            $steps.Add((New-TestStep `
                -Board $name `
                -Category 'build' `
                -Name 'uart_probe_build' `
                -Command "powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board $name -Profile release -Mode uart-probe" `
                -Required $false `
                -HardwareRequired $false `
                -ManualGate '' `
                -Note 'Compile-only UART probe regression.'))
        }

        if ([bool](Get-Prop -Object $capabilities -Name 'default_app')) {
            $steps.Add((New-TestStep `
                -Board $name `
                -Category 'hardware' `
                -Name 'default_app_smoke' `
                -Command "powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_app_smoke.ps1 -Board $name -Port <PORT> -Probe <PROBE>" `
                -Required $false `
                -HardwareRequired $true `
                -ManualGate 'requires correct board, probe, serial port, and operator confirmation' `
                -Note 'Does not run automatically from board onboarding validation.'))
        }

        if ([bool](Get-Prop -Object $capabilities -Name 'bridge_transport')) {
            $steps.Add((New-TestStep `
                -Board $name `
                -Category 'hardware' `
                -Name 'pc_bridge_fake_grbl' `
                -Command "powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/cnc_bridge.ps1 -Board $name -ControllerPort <PORT> -FakeGrbl" `
                -Required $false `
                -HardwareRequired $true `
                -ManualGate 'requires flashed controller and serial port; fake GRBL only' `
                -Note 'Bridge transport uses AppUart and does not imply direct external-link UART support.'))
        }

        if ([bool](Get-Prop -Object $capabilities -Name 'direct_external_link')) {
            $steps.Add((New-TestStep `
                -Board $name `
                -Category 'manual' `
                -Name 'direct_external_link_assignment' `
                -Command '' `
                -Required $false `
                -HardwareRequired $true `
                -ManualGate 'requires external device wiring and separate safety review' `
                -Note 'This is a capability declaration only; no real external device command is generated.'))
        }
    }

    return [pscustomobject]@{
        generated_at = (Get-Date).ToString('o')
        purpose = 'Suggested board validation steps derived from scripts/config/board_specs.json. Hardware-gated steps are not executed by this validator.'
        steps = @($steps.ToArray())
    }
}

function Test-RequiredBool {
    param(
        [string]$Board,
        [object]$Object,
        [string]$Name,
        [string]$Path
    )

    $value = Get-Prop -Object $Object -Name $Name
    if ($null -eq $value -or $value.GetType().Name -ne 'Boolean') {
        Add-Issue -Board $Board -Severity ERROR -Message "missing required boolean: $Path.$Name"
        return $false
    }
    return $true
}

function Validate-Uart {
    param(
        [string]$Board,
        [object]$Uart,
        [string]$Name,
        [bool]$Required
    )

    if ($null -eq $Uart) {
        if ($Required) {
            Add-Issue -Board $Board -Severity ERROR -Message "missing UART spec: uart.$Name"
        }
        return
    }

    $supported = Get-Prop -Object $Uart -Name 'supported'
    if ($null -eq $supported -or $supported.GetType().Name -ne 'Boolean') {
        Add-Issue -Board $Board -Severity ERROR -Message "uart.$Name.supported must be boolean"
        return
    }

    if (-not [bool]$supported) {
        if ($Required) {
            Add-Issue -Board $Board -Severity ERROR -Message "required UART is marked unsupported: uart.$Name"
        } else {
            $reason = Get-Prop -Object $Uart -Name 'reason'
            if ([string]::IsNullOrWhiteSpace([string]$reason)) {
                Add-Issue -Board $Board -Severity WARN -Message "optional unsupported UART should include a reason: uart.$Name.reason"
            }
        }
        return
    }

    foreach ($field in @('role', 'instance', 'tx', 'rx')) {
        [void](Require-String -Board $Board -Object $Uart -Name $field -Path "uart.$Name")
    }

    $baud = Get-Prop -Object $Uart -Name 'baud'
    if ($null -eq $baud -or [int]$baud -le 0) {
        Add-Issue -Board $Board -Severity ERROR -Message "uart.$Name.baud must be a positive integer"
    }
}

function Validate-Board {
    param(
        [object]$Board,
        [object[]]$Profiles,
        [string]$CargoText,
        [string]$BspRouterText
    )

    $name = Require-String -Board '<unknown>' -Object $Board -Name 'name' -Path 'board'
    if ([string]::IsNullOrWhiteSpace($name)) {
        return
    }

    $feature = Require-String -Board $name -Object $Board -Name 'feature' -Path 'board'
    $bspModule = Require-String -Board $name -Object $Board -Name 'bsp_module' -Path 'board'
    $chip = Get-Prop -Object $Board -Name 'chip'
    $memory = Get-Prop -Object $Board -Name 'memory'
    $runner = Get-Prop -Object $Board -Name 'runner'
    $uart = Get-Prop -Object $Board -Name 'uart'
    $controls = Get-Prop -Object $Board -Name 'controls'
    $capabilities = Get-Prop -Object $Board -Name 'capabilities'

    if ($null -eq $chip) {
        Add-Issue -Board $name -Severity ERROR -Message 'missing chip section'
    } else {
        $chipName = Require-String -Board $name -Object $chip -Name 'name' -Path 'chip'
        $target = Require-String -Board $name -Object $chip -Name 'target' -Path 'chip'
        [void](Require-String -Board $name -Object $chip -Name 'family' -Path 'chip')
    }

    if ($null -eq $runner) {
        Add-Issue -Board $name -Severity ERROR -Message 'missing runner section'
    } else {
        [void](Require-String -Board $name -Object $runner -Name 'probe_protocol' -Path 'runner')
    }

    if ($null -eq $uart) {
        Add-Issue -Board $name -Severity ERROR -Message 'missing uart section'
    } else {
        Validate-Uart -Board $name -Uart (Get-Prop -Object $uart -Name 'app') -Name 'app' -Required $true
        Validate-Uart -Board $name -Uart (Get-Prop -Object $uart -Name 'external_link') -Name 'external_link' -Required $false
    }

    if ($null -eq $controls) {
        Add-Issue -Board $name -Severity ERROR -Message 'missing controls section'
    } else {
        $leds = @(Get-Prop -Object $controls -Name 'leds')
        $pwms = @(Get-Prop -Object $controls -Name 'pwm')
        if ($leds.Count -eq 0 -or $null -eq $leds[0]) {
            Add-Issue -Board $name -Severity ERROR -Message 'controls.leds must contain at least one LED'
        }
        if ($pwms.Count -eq 0 -or $null -eq $pwms[0]) {
            Add-Issue -Board $name -Severity ERROR -Message 'controls.pwm must contain at least one PWM entry'
        }
    }

    if ($null -eq $capabilities) {
        Add-Issue -Board $name -Severity ERROR -Message 'missing capabilities section'
    } else {
        foreach ($field in @('default_app', 'bench', 'uart_probe', 'bridge_transport', 'direct_external_link')) {
            [void](Test-RequiredBool -Board $name -Object $capabilities -Name $field -Path 'capabilities')
        }

        $cncRuntime = Get-Prop -Object $capabilities -Name 'cnc_sender_runtime'
        if ([string]::IsNullOrWhiteSpace([string]$cncRuntime)) {
            Add-Issue -Board $name -Severity ERROR -Message 'missing capabilities.cnc_sender_runtime'
        }

        $bridgeTransport = [bool](Get-Prop -Object $capabilities -Name 'bridge_transport')
        if ($bridgeTransport) {
            $appUart = if ($null -ne $uart) { Get-Prop -Object $uart -Name 'app' } else { $null }
            if ($null -eq $appUart -or -not [bool](Get-Prop -Object $appUart -Name 'supported')) {
                Add-Issue -Board $name -Severity ERROR -Message 'bridge_transport requires supported uart.app'
            }
        }
    }

    $profile = Find-Profile -Profiles $Profiles -Name $name
    if ($null -eq $profile) {
        Add-Issue -Board $name -Severity ERROR -Message 'board is missing from scripts/config/board_profiles.json'
    } else {
        if ($feature -ne [string]$profile.feature) {
            Add-Issue -Board $name -Severity ERROR -Message "feature mismatch: spec=$feature profile=$($profile.feature)"
        }
        if ($null -ne $chip -and $chipName -ne [string]$profile.chip) {
            Add-Issue -Board $name -Severity ERROR -Message "chip mismatch: spec=$chipName profile=$($profile.chip)"
        }
        if ($null -ne $chip -and $target -ne [string]$profile.target) {
            Add-Issue -Board $name -Severity ERROR -Message "target mismatch: spec=$target profile=$($profile.target)"
        }
        if ($null -ne $runner -and [string](Get-Prop -Object $runner -Name 'probe_protocol') -ne [string]$profile.probe_protocol) {
            Add-Issue -Board $name -Severity ERROR -Message "probe_protocol mismatch: spec=$((Get-Prop -Object $runner -Name 'probe_protocol')) profile=$($profile.probe_protocol)"
        }
        if ($null -ne $uart) {
            $app = Get-Prop -Object $uart -Name 'app'
            if ($null -ne $app -and [bool](Get-Prop -Object $app -Name 'supported') -and [int](Get-Prop -Object $app -Name 'baud') -ne [int]$profile.baud) {
                Add-Issue -Board $name -Severity ERROR -Message "app UART baud mismatch: spec=$((Get-Prop -Object $app -Name 'baud')) profile=$($profile.baud)"
            }
        }
        if ($null -ne $capabilities -and $null -ne $profile.supports) {
            if ([bool](Get-Prop -Object $capabilities -Name 'bench') -ne [bool]$profile.supports.bench) {
                Add-Issue -Board $name -Severity ERROR -Message "bench capability mismatch: spec=$((Get-Prop -Object $capabilities -Name 'bench')) profile=$($profile.supports.bench)"
            }
            if ([bool](Get-Prop -Object $capabilities -Name 'uart_probe') -ne [bool]$profile.supports.uart_probe) {
                Add-Issue -Board $name -Severity ERROR -Message "uart_probe capability mismatch: spec=$((Get-Prop -Object $capabilities -Name 'uart_probe')) profile=$($profile.supports.uart_probe)"
            }
        }
    }

    if (-not (Test-CargoFeature -CargoText $CargoText -Feature $feature)) {
        Add-Issue -Board $name -Severity ERROR -Message "Cargo.toml is missing feature '$feature'"
    }

    if ($BspRouterText -notmatch [regex]::Escape($feature)) {
        Add-Issue -Board $name -Severity ERROR -Message "src/bsp/mod.rs does not mention feature '$feature'"
    }

    $bspPath = Join-Path (Join-Path $repoRoot 'src/bsp') ($bspModule + '.rs')
    if (-not (Test-Path -LiteralPath $bspPath)) {
        Add-Issue -Board $name -Severity ERROR -Message "BSP module file is missing: src/bsp/$bspModule.rs"
    }

    $memoryPath = Join-Path $MemoryDir ($name + '.x')
    if (-not (Test-Path -LiteralPath $memoryPath)) {
        Add-Issue -Board $name -Severity ERROR -Message "memory script is missing: memory/$name.x"
    } elseif ($null -ne $memory) {
        $flash = Get-Prop -Object $memory -Name 'flash'
        $ram = Get-Prop -Object $memory -Name 'ram'
        $actualFlash = Read-MemoryRegion -Path $memoryPath -Region 'FLASH'
        $actualRam = Read-MemoryRegion -Path $memoryPath -Region 'RAM'

        if ($null -eq $actualFlash) {
            Add-Issue -Board $name -Severity ERROR -Message "memory/$name.x does not contain a parseable FLASH region"
        } elseif ($null -ne $flash) {
            $expectedOrigin = Normalize-Origin (Get-Prop -Object $flash -Name 'origin')
            $expectedLength = Normalize-Length (Get-Prop -Object $flash -Name 'length')
            if ($actualFlash.origin -ne $expectedOrigin -or $actualFlash.length -ne $expectedLength) {
                Add-Issue -Board $name -Severity ERROR -Message "FLASH mismatch: spec=$expectedOrigin/$expectedLength memory.x=$($actualFlash.origin)/$($actualFlash.length)"
            }
        }

        if ($null -eq $actualRam) {
            Add-Issue -Board $name -Severity ERROR -Message "memory/$name.x does not contain a parseable RAM region"
        } elseif ($null -ne $ram) {
            $expectedOrigin = Normalize-Origin (Get-Prop -Object $ram -Name 'origin')
            $expectedLength = Normalize-Length (Get-Prop -Object $ram -Name 'length')
            if ($actualRam.origin -ne $expectedOrigin -or $actualRam.length -ne $expectedLength) {
                Add-Issue -Board $name -Severity ERROR -Message "RAM mismatch: spec=$expectedOrigin/$expectedLength memory.x=$($actualRam.origin)/$($actualRam.length)"
            }
        }
    }
}

foreach ($path in @($SpecPath, $ProfilePath, $CargoToml, $BspRouter)) {
    if (-not (Test-Path -LiteralPath $path)) {
        throw "required file not found: $path"
    }
}
if (-not (Test-Path -LiteralPath $MemoryDir)) {
    throw "memory directory not found: $MemoryDir"
}

$spec = Get-Content -LiteralPath $SpecPath -Raw -Encoding UTF8 | ConvertFrom-Json
$profilesRoot = Get-Content -LiteralPath $ProfilePath -Raw -Encoding UTF8 | ConvertFrom-Json
$cargoText = Get-Content -LiteralPath $CargoToml -Raw -Encoding UTF8
$bspRouterText = Get-Content -LiteralPath $BspRouter -Raw -Encoding UTF8

if ($null -eq $spec.boards -or @($spec.boards).Count -eq 0) {
    throw "board spec file has no boards: $SpecPath"
}
if ($null -eq $profilesRoot.boards -or @($profilesRoot.boards).Count -eq 0) {
    throw "board profile file has no boards: $ProfilePath"
}

$selectedBoards = Get-RequestedBoardNames -Requested $Board -Specs @($spec.boards) -Profiles @($profilesRoot.boards)
$filterEnabled = $selectedBoards.Count -gt 0
$validatedBoards = New-Object System.Collections.Generic.List[object]
$seen = @{}
foreach ($candidate in @($spec.boards)) {
    $name = [string](Get-Prop -Object $candidate -Name 'name')
    if ($filterEnabled -and -not $selectedBoards.ContainsKey($name)) {
        continue
    }

    if (-not [string]::IsNullOrWhiteSpace($name)) {
        if ($seen.ContainsKey($name)) {
            Add-Issue -Board $name -Severity ERROR -Message "duplicate board spec entry: $name"
        }
        $seen[$name] = $true
    }
    $validatedBoards.Add($candidate)
    Validate-Board -Board $candidate -Profiles @($profilesRoot.boards) -CargoText $cargoText -BspRouterText $bspRouterText
}
if ($validatedBoards.Count -eq 0) {
    throw "board filter selected no board specs"
}

foreach ($profile in @($profilesRoot.boards)) {
    if ($filterEnabled -and -not $selectedBoards.ContainsKey([string]$profile.name)) {
        continue
    }
    if (-not $seen.ContainsKey([string]$profile.name)) {
        Add-Issue -Board ([string]$profile.name) -Severity ERROR -Message 'board profile has no matching board spec entry'
    }
}

$allIssues = @($script:issues.ToArray())
$errors = @($allIssues | Where-Object { $_.severity -eq 'ERROR' })
$warnings = @($allIssues | Where-Object { $_.severity -eq 'WARN' })

foreach ($issue in $allIssues) {
    Write-Host ("{0} board={1} {2}" -f $issue.severity, $issue.board, $issue.message)
}

if ($EmitReport -or $EmitManifest) {
    $timestamp = Get-Date -Format 'yyyyMMdd_HHmmss'
    $outDir = Join-Path $ReportDir $timestamp
    New-Item -ItemType Directory -Force -Path $outDir | Out-Null

    if ($EmitReport) {
        $reportPath = Join-Path $outDir 'board_spec_validation.json'
        [pscustomobject]@{
            generated_at = (Get-Date).ToString('o')
            spec = $SpecPath
            profiles = $ProfilePath
            board_filter = @($Board)
            boards = $validatedBoards.Count
            errors = $errors.Count
            warnings = $warnings.Count
            issues = $allIssues
        } | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $reportPath -Encoding UTF8
        Write-Host "report: $reportPath"
    }

    $manifestPath = Join-Path $outDir 'board_test_manifest.json'
    New-BoardTestManifest -Boards @(foreach ($item in $validatedBoards) { $item }) |
        ConvertTo-Json -Depth 8 |
        Set-Content -LiteralPath $manifestPath -Encoding UTF8
    Write-Host "test manifest: $manifestPath"
}

if ($errors.Count -gt 0) {
    Write-Error ("board spec validation failed: {0} error(s), {1} warning(s)" -f $errors.Count, $warnings.Count)
    exit 1
}

Write-Host ("board spec validation passed: {0} board(s), {1} warning(s)" -f $validatedBoards.Count, $warnings.Count)
