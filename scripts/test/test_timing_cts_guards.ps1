param([Parameter(Mandatory=$true)][string]$ResultPath)
$ErrorActionPreference='Stop'
$root=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../..')).Path
function Read-Ast([string]$Relative) {
    $tokens=$null;$errors=$null
    $ast=[Management.Automation.Language.Parser]::ParseFile((Join-Path $root $Relative),[ref]$tokens,[ref]$errors)
    if($errors.Count){throw 'Invalid full script AST'}
    return $ast
}
function Guard($Ast,[string]$Message) {
    $found=@($Ast.FindAll({param($n)
        $n -is [Management.Automation.Language.IfStatementAst] -and $n.Extent.Text.Contains($Message)
    },$true))
    $selected=@($found | Sort-Object {$_.Extent.Text.Length})
    if(!$selected.Count){throw 'Missing actual guard'}
    return [ScriptBlock]::Create($selected[0].Extent.Text)
}
$soak=Read-Ast 'scripts/test/soak_default_app.ps1'
$image=Guard $soak 'TimingCtsLogSaturation requires exact measurement Release 39FBFD'
$configuration=Guard $soak 'TimingCtsLogSaturation requires its exclusive timing-pressure gate and token'
$cases=[Collections.Generic.List[object]]::new()
foreach($profile in @('release','debug')) {
    foreach($digest in @('39FBFD003461936A15B123B401E0A8C7E120E5277E44C8B766A34A05D664491E',
        '11B8353D999BCD42BB4F80B31868F55D39057121F92D400607C8D31A026F61C5',
        'FE45FE19E23F9EF962E53F6028B0DB9C295AC624974F7D342CE0043847094C3E',
        'A71087A368F8D4726F67D80E36ECBBB24A35D1ED2AB6C26CA47392D31386796F',
        '0F14A29F947A98B928C88DA33AE3BF1A8631C541F5BB6CFB204F6ECCB9354FD0',
        'F20F66ED177E066EBC03543A5D55B282C6461D7E7E862E3A3E57D7CE6DD165C5',
        '0D0FE4E3E29BD412FE2922C3960365B1E6AB90F6004BEFBA976C7E4C48815886',
        '6AAA45F0DB7A32132D54EBEA360B7A794FF34062A606758CCE473E548E2ACF77',
        '0C9676ED89EA711CAE8AA4E02193A870E055A152D5BD894CEFB4235BAD4ABFCD',
        '43BA35DEE6C6FFFE0B84FE9F4CD1FB884373D89A6B37A2835BA0F80D0758B2E6',
        '886BE69858186D6D15AA348EF1134C1007B808591D04A7585B0FC200364A1906',
        '2796880D359FBF35601260E33272EBD6C660E73AD471087B695E47A6F65EBC0A',
        'AD415AA4B3CF05E751C37AD35B8FD83BE98C918B8810BD9B1DE009E2E4356612',
        '9F488E17A04E5B4B085E354CDAEFDEABF91C6AD5A7E8705B1292B076DB56AA68',
        '4925AFF66A2303252CE0B8DBD73A9245AAC8C9092DA1A5332B9FB22A1FAF5DD7',
        'D45996856220F592C9F8D5F23347A55F25679712F56C5CBB3EED9F4256621303',('0'*64))) {
        foreach($enabled in @($false,$true)) {
            $TimingCtsLogSaturation=$enabled
            $imageSelection=[pscustomobject]@{Provenance=[pscustomobject]@{profile=$profile;firmware_sha256=$digest}}
            $accepted=$true
            try {& $image} catch {$accepted=$false}
            $expected=(!$enabled)-or($profile -ceq 'release'-and
                ($digest -cin @('39FBFD003461936A15B123B401E0A8C7E120E5277E44C8B766A34A05D664491E',
                '11B8353D999BCD42BB4F80B31868F55D39057121F92D400607C8D31A026F61C5',
                'FE45FE19E23F9EF962E53F6028B0DB9C295AC624974F7D342CE0043847094C3E',
                'A71087A368F8D4726F67D80E36ECBBB24A35D1ED2AB6C26CA47392D31386796F',
                '0F14A29F947A98B928C88DA33AE3BF1A8631C541F5BB6CFB204F6ECCB9354FD0',
                'F20F66ED177E066EBC03543A5D55B282C6461D7E7E862E3A3E57D7CE6DD165C5',
                '0D0FE4E3E29BD412FE2922C3960365B1E6AB90F6004BEFBA976C7E4C48815886',
                '6AAA45F0DB7A32132D54EBEA360B7A794FF34062A606758CCE473E548E2ACF77')))
            if($accepted -ne $expected){throw 'Timing CTS candidate guard differs'}
            $cases.Add([ordered]@{guard='image';profile=$profile;image=$digest;enabled=$enabled;accepted=$accepted})
        }
    }
}
foreach($kind in @('valid','ordinary','wrong-mode','missing-gate','missing-token','wrong-token','mixed-cts','no-pressure','debug-pause','bytes','long')) {
    $TimingCtsLogSaturation=$true;$TimingCtsGate='owned';$TimingCtsToken='1'*32
    $TimingPressure=$true;$Mode='protected-reference-timing';$ReferencePressure=$false
    $CtsLogSaturation=$false;$DebugTxPause=$false;$DebugBackpressureStimulus=$false;$CaptureSerialBytes=$false;$DurationSec=60
    switch($kind) {
        'ordinary' {$ReferencePressure=$true}
        'wrong-mode' {$Mode='protected-reference'}
        'missing-gate' {$TimingCtsGate=''}
        'missing-token' {$TimingCtsToken=''}
        'wrong-token' {$TimingCtsToken='A'*32}
        'mixed-cts' {$CtsLogSaturation=$true}
        'no-pressure' {$TimingPressure=$false}
        'debug-pause' {$DebugTxPause=$true}
        'bytes' {$CaptureSerialBytes=$true}
        'long' {$DurationSec=61}
    }
    $accepted=$true
    try {& $configuration} catch {$accepted=$false}
    if($accepted -ne ($kind -ceq 'valid')){throw ('Timing CTS configuration guard differs: '+$kind)}
    $cases.Add([ordered]@{guard='configuration';case=$kind;accepted=$accepted})
}
$formal=Read-Ast 'scripts/test/run_mpu_hil.ps1'
$entry=Guard $formal 'TimingCtsLogSaturation requires its exclusive pressure metrics, budget, ordinary restore and explicit tools'
$assignment=@($formal.FindAll({param($n)
    $n -is [Management.Automation.Language.AssignmentStatementAst] -and $n.Left.Extent.Text -ceq '$allowed' -and
    $n.Right.Extent.Text.Contains('TimingCtsRestoreBuildMeta')
},$true))
if($assignment.Count -ne 1){throw 'Unique actual CTS allowed-parameter set required'}
$runner=[ScriptBlock]::Create($formal.ParamBlock.Extent.Text+"`n"+$assignment[0].Extent.Text+"`n"+$entry.ToString())
foreach($kind in @('valid','missing-confirm','missing-restore','missing-budget','wrong-load','missing-tool','foreign-parameter')) {
    $call=@{BuildMeta='build';Port='COM6';Probe='probe';ConfirmF411=$true;MotionDisconnected=$true;
        TimingMetrics=$true;TimingMetricsLoad='pressure';TimingBudgetEvidence='budget';TimingCtsLogSaturation=$true;
        TimingCtsRestoreBuildMeta='normal';OpenOcd='tool';OpenOcdScripts='config';Python='python'}
    switch($kind) {
        'missing-confirm' {$call.Remove('ConfirmF411')}
        'missing-restore' {$call.Remove('TimingCtsRestoreBuildMeta')}
        'missing-budget' {$call.Remove('TimingBudgetEvidence')}
        'wrong-load' {$call.TimingMetricsLoad='normal'}
        'missing-tool' {$call.Remove('OpenOcd')}
        'foreign-parameter' {$call['TimingReadDiagnostic']=$true}
    }
    $accepted=$true
    try {& $runner @call} catch {$accepted=$false}
    if($accepted -ne ($kind -ceq 'valid')){throw ('Formal timing CTS guard differs: '+$kind)}
    $cases.Add([ordered]@{guard='formal-entry';case=$kind;accepted=$accepted})
}
$native=Guard $formal 'TimingLseLoad requires exclusive declared metrics, budget, ordinary restore and explicit tools'
$nativeAssignment=@($formal.FindAll({param($n)
    $n -is [Management.Automation.Language.AssignmentStatementAst] -and $n.Left.Extent.Text -ceq '$allowed' -and
    $n.Right.Extent.Text.Contains("'TimingLseIrqLoad'")
},$true))
if($nativeAssignment.Count -ne 1){throw 'Unique native IRQ allowed-parameter set required'}
$nativeRunner=[ScriptBlock]::Create($formal.ParamBlock.Extent.Text+"`n"+$nativeAssignment[0].Extent.Text+"`n"+$native.ToString())
foreach($kind in @('valid','missing-confirm','missing-restore','missing-budget','wrong-load','missing-tool','mixed-capture','foreign-parameter')) {
    $call=@{BuildMeta='build';Port='COM6';Probe='probe';ConfirmF411=$true;MotionDisconnected=$true;
        TimingMetrics=$true;TimingMetricsLoad='pressure';TimingBudgetEvidence='budget';TimingCtsLogSaturation=$true;
        TimingLseIrqLoad=$true;TimingRestoreBuildMeta='normal';OpenOcd='tool';OpenOcdScripts='config';Python='python'}
    switch($kind) {
        'missing-confirm' {$call.Remove('ConfirmF411')}
        'missing-restore' {$call.Remove('TimingRestoreBuildMeta')}
        'missing-budget' {$call.Remove('TimingBudgetEvidence')}
        'wrong-load' {$call.TimingMetricsLoad='normal'}
        'missing-tool' {$call.Remove('OpenOcd')}
        'mixed-capture' {$call.TimingLseLoad=$true}
        'foreign-parameter' {$call['TimingReadDiagnostic']=$true}
    }
    $accepted=$true
    try {& $nativeRunner @call} catch {$accepted=$false}
    if($accepted -ne ($kind -ceq 'valid')){throw ('Native IRQ timing CTS guard differs: '+$kind)}
    $cases.Add([ordered]@{guard='native-irq-entry';case=$kind;accepted=$accepted})
}
$path=[IO.Path]::GetFullPath($ResultPath)
if(!$path.StartsWith((Join-Path $root 'runs/'),[StringComparison]::OrdinalIgnoreCase) -or (Test-Path -LiteralPath $path)){throw 'Exclusive run result required'}
$result=[ordered]@{passed=$true;combinations=$cases.Count;cases=@($cases.ToArray());hardware_access=$false;only_guards_executed=$true}
[IO.File]::WriteAllText($path,($result|ConvertTo-Json -Depth 6),(New-Object Text.UTF8Encoding($false)))
Write-Output ('TIMING_CTS_GUARDS_PASS='+$cases.Count)
