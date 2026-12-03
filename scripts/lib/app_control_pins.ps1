function Invoke-AppControlPinValidation {
    param($Serial,[string]$OutputDir,[string]$WireLog,[string]$BuildMeta,[string]$OpenOcd,
        [string]$OpenOcdScripts,[string]$Python,[string]$Probe,[string]$Port,[switch]$PausedFlash,[switch]$EndpointsOnly,
        [string]$ExpectedFirmwareSha256)
    if($EndpointsOnly -and !$PausedFlash){throw 'CONTROL_PINS: Remaining endpoints require explicit paused Flash attestation'}
    $root=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
    $reader=Join-Path $PSScriptRoot 'control_pin_observation.py'
    $cases=@(
        @{id='baseline';commands=@(@('LED OFF','OK'),@('PWM 0','OK'))},
        @{id='led-on';commands=@(,@('LED ON','OK'))},
        @{id='led-toggle';commands=@(,@('LED TOGGLE','OK'))},
        @{id='pwm-half';commands=@(,@('PWM 50','OK'))},
        @{id='pwm-full';commands=@(,@('PWM 100','OK'))},
        @{id='pwm-invalid';commands=@(,@('PWM 101','ERR pwm'))},
        @{id='led-invalid';commands=@(,@('LED BLINK','ERR led'))},
        @{id='safe';commands=@(,@('PWM 0','OK'))}
    )
    if($EndpointsOnly) {
        $cases=@($cases | Where-Object {$_.id -in @('pwm-full','pwm-invalid','led-invalid','safe')})
        $cases[0].commands=@(@('LED OFF','OK'),@('PWM 100','OK'))
    }
    $coverage=if($EndpointsOnly){'remaining-endpoints-v1'}else{'full-eight-states-v1'}
    $planPath=Join-Path $OutputDir 'control-pins-plan.json'
    $resultPath=Join-Path $OutputDir 'control-pins-result.json'
    if((Test-Path -LiteralPath $planPath) -or (Test-Path -LiteralPath $resultPath)){throw 'CONTROL_PINS: Existing evidence retained'}
    $cases | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $planPath -Encoding UTF8
    $commands=0; $observed=@(); $failed=$null; $oldTimeout=$Serial.ReadTimeout
    $probeTool=(Get-Command probe-rs -ErrorAction Stop).Source
    $psTool=(Get-Command powershell -ErrorAction Stop).Source
    $flashState=@{BeforeSha=$null}
    function Snapshot([string]$Stage) {
        $target=Join-Path (Join-Path $OutputDir 'control-pins') $Stage
        $extra=@()
        if($PausedFlash){$extra=@('--paused-flash')}
        $text=& $Python -X utf8 -B $reader --build-meta $BuildMeta --output $target --stage $Stage `
            --openocd $OpenOcd --openocd-scripts $OpenOcdScripts --probe-rs $probeTool --powershell $psTool --probe $Probe --port $Port @extra
        $code=$LASTEXITCODE
        foreach($line in $text){Write-Host $line}
        if($code -ne 0){throw "CONTROL_PINS: Read failed at $Stage; no replay"}
        $receipt=Get-Content -LiteralPath (Join-Path $target 'result.json') -Raw -Encoding UTF8 | ConvertFrom-Json
        $expectedHalt=[bool]($PausedFlash -and $Stage.StartsWith('flash-'))
        if($receipt.status -cne 'observed' -or $receipt.stage -cne $Stage -or !$receipt.hardware_access -or
           $receipt.process_tree_unknown -or $receipt.halt_requested -ne $expectedHalt -or $receipt.reset_requested -or $receipt.flash_written) {
            throw 'CONTROL_PINS: Missing or invalid native observation receipt'
        }
        if($Stage.StartsWith('flash-')) {
            if($expectedHalt -and (!$receipt.observation.debug_state_restored -or
                $receipt.observation.flash_readback_mode -cne 'existing-paused-readback-v1')) {
                throw 'CONTROL_PINS: Paused Flash debug-state restoration required'
            }
            $matchedImage = ($receipt.observation.firmware_sha256 -ceq 'D45996856220F592C9F8D5F23347A55F25679712F56C5CBB3EED9F4256621303' -and $receipt.observation.compared_bytes -eq 124160) -or
                ($receipt.observation.firmware_sha256 -ceq '3F158DE122D3191DA617557B756A6AF5EE2F2E6B139530F64A51ED2BA7047F92' -and $receipt.observation.compared_bytes -eq 123592)
            if(!$receipt.observation.flash_readback_verified -or !$matchedImage -or
                ($ExpectedFirmwareSha256 -and $receipt.observation.firmware_sha256 -cne $ExpectedFirmwareSha256) -or
                ($Stage -ceq 'flash-after' -and ($null -eq $flashState.BeforeSha -or $receipt.observation.firmware_sha256 -cne $flashState.BeforeSha))) {
                throw 'CONTROL_PINS: Complete ordinary image readback required'
            }
            if($Stage -ceq 'flash-before'){$flashState.BeforeSha=$receipt.observation.firmware_sha256}
        } elseif(!$receipt.observation.digital_pad_observed -or $receipt.observation.stage -cne $Stage) {
            throw 'CONTROL_PINS: Digital pad result required'
        }
    }
    try {
        Snapshot 'flash-before'
        $Serial.ReadTimeout=100
        foreach($case in $cases) {
            foreach($pair in $case.commands) {
                $state=New-AppFramingState ([pscustomobject]@{expected=@($pair[1]);line_drops=0})
                $watch=[Diagnostics.Stopwatch]::StartNew()
                Write-AppSerialCommand -Serial $Serial -Path $WireLog -Command $pair[0] -Mode protected-reference
                $commands++
                while(!(Test-AppFramingComplete $state)) {
                    if($watch.ElapsedMilliseconds -ge 3000){throw 'CONTROL_PINS: Reply deadline; no replay'}
                    try {$line=Read-AppSerialLine -Serial $Serial -Path $WireLog} catch [TimeoutException] {continue}
                    if($watch.ElapsedMilliseconds -ge 3000){throw 'CONTROL_PINS: Late reply; no replay'}
                    [void](Receive-AppFramingLine -State $state -Line $line)
                }
            }
            Start-Sleep -Milliseconds 3
            Snapshot $case.id
            $observed+=$case.id
        }
        Snapshot 'flash-after'
    } catch {$failed=$_.Exception.Message; throw}
    finally {
        $Serial.ReadTimeout=$oldTimeout
        $passed=($null -eq $failed -and $observed.Count -eq $cases.Count -and $commands -eq $(if($EndpointsOnly){5}else{9}))
        $result=[ordered]@{passed=$passed;coverage=$coverage;full_suite_passed=($passed -and !$EndpointsOnly);
            endpoint_controls_passed=($passed -and [bool]$EndpointsOnly);commands_sent=$commands;
            stages_observed=$observed;error=$failed;halt_requested=[bool]$PausedFlash;reset_requested=$false;flash_written=$false;
            paused_flash_requested=[bool]$PausedFlash;pad_sampling_halt_requested=$false;
            optical_led_observed=$false;external_waveform_measured=$false;timing_verified=$false}
        $result | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $resultPath -Encoding UTF8
    }
    return [pscustomobject]$result
}
