. (Join-Path $PSScriptRoot 'app_serial.ps1')

function Get-AppFramingPlan {
    param([ValidatePattern('^[0-9a-f]{6}$')][string]$Nonce = ([guid]::NewGuid().ToString('N').Substring(0,6)),
        [ValidateSet('protected-app','protected-reference')][string]$Mode='protected-app',
        [switch]$MaxLegalOnly)
    if ($Nonce -cnotmatch '^[0-9a-f]{6}$') { throw 'APP_FRAMING: Nonce pattern requires lowercase hexadecimal' }
    $encoding = [Text.Encoding]::GetEncoding(28591)
    function Case([string]$Id, [string[]]$Fragments, [string[]]$Expected, [int]$Drops = 0) {
        [pscustomobject]@{id=$Id; fragments=@($Fragments | ForEach-Object {
            [pscustomobject]@{bytes=$encoding.GetBytes($_); base64=[Convert]::ToBase64String($encoding.GetBytes($_))}
        }); expected=$Expected; line_drops=$Drops}
    }
    $payload = ('max-'+$Nonce+'-'+('X'*187)).Substring(0,187)
    $overflow = 'ECHO '+('Y'*188)
    $cases = @(
        Case 'max-192' @("ECHO $payload`r`n") @($payload)
        Case 'fragmented' @('EC', "HO frag-$Nonce", "-end`r", "`n") @("frag-$Nonce-end")
        Case 'coalesced' @("ECHO pair-$Nonce-1`nECHO pair-$Nonce-2`r`nECHO pair-$Nonce-3`n") @("pair-$Nonce-1","pair-$Nonce-2","pair-$Nonce-3")
        Case 'empty-cr' @("`r`n`n`r`r`nECHO empty-$Nonce`r`n") @("empty-$Nonce")
        Case 'filtered-noise' @("E$([char]0)C$([char]127)H$([char]128)O noise-$Nonce`r`n") @("noise-$Nonce")
        Case 'parser-errors' @("NO_SUCH_COMMAND`nLED BLINK`nPWM 101`nCNC BOGUS`nECHO errors-$Nonce`n") @('ERR unknown','ERR led','ERR pwm',$(if($Mode -eq 'protected-reference'){'ERR unsupported'}else{'ERR cnc'}),"errors-$Nonce")
        Case 'overflow-193' @("$overflow`r`nECHO recovered-$Nonce`n") @("recovered-$Nonce") 1
        Case 'overflow-tail' @($overflow,"PING`nECHO discard-$Nonce`n") @("discard-$Nonce") 1
    )
    $protocol='app-framing-v1'
    if ($MaxLegalOnly) { $cases=@($cases[0]); $protocol='app-maxline-v1' }
    [pscustomobject]@{protocol=$protocol; mode=$Mode; nonce=$Nonce; cases=$cases;
        case_timeout_ms=3000; fragment_quiet_ms=40; final_quiet_ms=80}
}

function New-AppFramingState($Case) {
    [pscustomobject]@{Case=$Case; Next=0; Drops=0; Background=0; Poisoned=$false; Reason=$null}
}

function Stop-AppFraming($State, [string]$Reason) {
    $State.Poisoned=$true
    $State.Reason=$Reason
    throw "APP_FRAMING: $Reason"
}

function Receive-AppFramingLine {
    param($State, [AllowEmptyString()][string]$Line, [bool]$RepliesAllowed=$true)
    if ($State.Poisoned) { throw 'APP_FRAMING: Session poisoned; no replay' }
    try { $value = Convert-AppSerialLine -Line $Line -Mode protected-app }
    catch { Stop-AppFraming $State 'Invalid received bytes' }
    if ($value -cmatch '^(health:|health_sample:|health_task |health_uart |diag:)') {
        $State.Background++
        return 'background-unaccepted'
    }
    if ($value -ceq 'ERR line_drop') {
        if ($State.Drops -ge $State.Case.line_drops) { Stop-AppFraming $State 'Unexpected/duplicate line_drop' }
        $State.Drops++
        return 'line-drop'
    }
    if (!$RepliesAllowed) { Stop-AppFraming $State 'Business reply before terminating LF' }
    if ($State.Next -ge $State.Case.expected.Count -or $value -cne $State.Case.expected[$State.Next]) {
        Stop-AppFraming $State 'Unexpected, duplicate or out-of-order business reply'
    }
    $State.Next++
    return 'reply'
}

function Test-AppFramingComplete($State) {
    !$State.Poisoned -and $State.Next -eq $State.Case.expected.Count -and $State.Drops -eq $State.Case.line_drops
}

function Invoke-AppFramingValidation {
    param($Serial, [Parameter(Mandatory=$true)][string]$OutputDir,
        [Parameter(Mandatory=$true)][string]$WireLog,
        [ValidateSet('protected-app','protected-reference')][string]$Mode='protected-app',
        [ValidatePattern('^[0-9a-f]{6}$')][string]$Nonce = ([guid]::NewGuid().ToString('N').Substring(0,6)),
        [switch]$MaxLegalOnly)
    $plan=Get-AppFramingPlan -Mode $Mode -Nonce $Nonce -MaxLegalOnly:$MaxLegalOnly
    $stem=if($MaxLegalOnly){'maxline'}else{'framing'}
    $planPath=Join-Path $OutputDir ($stem+'-plan.json')
    $resultPath=Join-Path $OutputDir ($stem+'-result.json')
    if ((Test-Path -LiteralPath $planPath) -or (Test-Path -LiteralPath $resultPath)) {
        throw 'APP_FRAMING: Refuse to overwrite prior evidence'
    }
    $plan | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $planPath -Encoding UTF8
    $records=[Collections.Generic.List[object]]::new()
    $clock=[Diagnostics.Stopwatch]::StartNew()
    $oldTimeout=$Serial.ReadTimeout
    $active=$null
    $passed=$false
    $errorText=$null
    function Read-One($State, [bool]$Allowed, [long]$Deadline) {
        if ($clock.ElapsedMilliseconds -ge $Deadline) { Stop-AppFraming $State 'Case deadline reached; no replay' }
        try { $raw=Read-AppSerialLine -Serial $Serial -Path $WireLog }
        catch [TimeoutException] {
            if ($clock.ElapsedMilliseconds -ge $Deadline) { Stop-AppFraming $State 'Case deadline reached; no replay' }
            return
        }
        if ($clock.ElapsedMilliseconds -ge $Deadline) { Stop-AppFraming $State 'Case deadline reached; no replay' }
        $null=Receive-AppFramingLine $State $raw $Allowed
    }
    function Quiet($State, [bool]$Allowed, [int]$Ms, [long]$Deadline) {
        $until=$clock.ElapsedMilliseconds+$Ms
        while ($clock.ElapsedMilliseconds -lt $until) { Read-One $State $Allowed $Deadline }
    }
    try {
        $Serial.ReadTimeout=50
        $baseline=New-AppFramingState ([pscustomobject]@{expected=@();line_drops=0})
        Quiet $baseline $false 80 ($clock.ElapsedMilliseconds+3000)
        foreach ($case in $plan.cases) {
            $active=New-AppFramingState $case
            $start=$clock.ElapsedMilliseconds
            $deadline=$start+$plan.case_timeout_ms
            $record=[ordered]@{id=$case.id;status='incomplete';writes_completed=0;replies=0;line_drops=0;elapsed_ms=$null}
            $records.Add($record)
            for ($i=0; $i -lt $case.fragments.Count; $i++) {
                if ($clock.ElapsedMilliseconds -ge $deadline) { Stop-AppFraming $active 'Case deadline reached before write; no replay' }
                $fragment=$case.fragments[$i]
                Add-AppSerialRecord -Path $WireLog -Endpoint app -Phase framing-tx-attempt -Text $fragment.base64 -Encoding base64
                $Serial.Write([byte[]]$fragment.bytes,0,$fragment.bytes.Length)
                Add-AppSerialRecord -Path $WireLog -Endpoint app -Phase framing-tx-written -Text $fragment.base64 -Encoding base64
                $record.writes_completed++
                if ($i+1 -lt $case.fragments.Count) { Quiet $active $false $plan.fragment_quiet_ms $deadline }
            }
            while (!(Test-AppFramingComplete $active)) { Read-One $active $true $deadline }
            Quiet $active $true $plan.final_quiet_ms $deadline
            $record.replies=$active.Next
            $record.line_drops=$active.Drops
            $record.elapsed_ms=$clock.ElapsedMilliseconds-$start
            $record.status='passed'
        }
        $passed=$true
        return [pscustomobject]@{passed=$true;cases=$records.Count;protocol=$plan.protocol;mode=$Mode}
    } catch {
        $errorText=$_.Exception.Message
        if ($records.Count -gt 0) {
            $record.status='failed'
            $record.replies=$active.Next
            $record.line_drops=$active.Drops
            $record.elapsed_ms=$clock.ElapsedMilliseconds-$start
        }
        throw
    } finally {
        $Serial.ReadTimeout=$oldTimeout
        [ordered]@{protocol=$plan.protocol;mode=$Mode;nonce=$plan.nonce;passed=$passed;cases=@($records);
            error=$errorText;runtime_image_attested=$false;isolation_verified=$false;
            timing_verified=$false;normal_app_accepted=$false;complete_goal=$false} |
            ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $resultPath -Encoding UTF8
    }
}
