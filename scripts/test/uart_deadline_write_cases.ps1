param([Parameter(Mandatory = $true)][string]$Cases)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
. (Join-Path (Split-Path -Parent $PSScriptRoot) 'lib/uart_deadline_input.ps1')
$rows = Get-Content -LiteralPath $Cases -Raw -Encoding UTF8 | ConvertFrom-Json
if (@($rows).Count -ne 12) { throw 'All twelve cases required' }
$checks = 0
function Require($value, [string]$message) { if (-not $value) { throw $message } }
function New-FakeSerial([bool]$FailWrite) {
    $serial = [pscustomobject]@{ fail = $FailWrite; attempts = 0; bytes = [Collections.Generic.List[byte]]::new() }
    $serial | Add-Member ScriptMethod Write {
        param([byte[]]$bytes, [int]$offset, [int]$count)
        $this.attempts++
        if ($this.fail) { throw 'simulated port timeout' }
        for ($n = $offset; $n -lt $offset + $count; $n++) { $this.bytes.Add($bytes[$n]) }
    }
    return $serial
}
foreach ($row in $rows) {
    $bytes = [Text.Encoding]::ASCII.GetBytes($row.prefix)
    $rx = $row.variant -in @(1, 2, 3, 7, 8, 9)
    foreach ($failure in @('none', 'intent', 'write', 'sent')) {
        $state = New-UartDeadlineInput $row.variant
        $port = New-FakeSerial ($failure -eq 'write')
        $records = [Collections.Generic.List[string]]::new()
        $publish = {
            param($name, $record)
            Require ($record.bytes_base64 -eq '0w==' -and $record.count -eq 1 -and $record.attempt -eq 1) 'Unexpected input bytes'
            if (($failure -eq 'intent' -and $name -eq 'uart-input.intent.json') -or
                ($failure -eq 'sent' -and $name -eq 'uart-input.sent.json')) { throw 'simulated record failure' }
            $records.Add($name)
        }.GetNewClosure()
        $threw = $false
        try { $null = Write-UartDeadlineInput $state $bytes $port $publish } catch { $threw = $true }
        Require ($threw -eq ($rx -and $failure -ne 'none')) 'Unexpected transport/publication outcome'
        $attempts = if ($rx -and $failure -ne 'intent') { 1 } else { 0 }
        Require ($port.attempts -eq $attempts -and $state.input_attempted -eq ($attempts -eq 1)) 'Wrong write count'
        Require (-not (Write-UartDeadlineInput $state $bytes $port $publish)) 'Repeated input'
        Require ($port.attempts -eq $attempts) 'Uncertain write retried'
        $canComplete = $false
        try { Assert-UartDeadlineInputComplete $state; $canComplete = $true } catch { }
        # A sent-record publication error is terminal to the collector even if the port returned.
        Require ($canComplete -eq (-not $rx -or $failure -in @('none', 'sent'))) 'Wrong local completion state'
        if ($rx -and $failure -eq 'none') {
            Require (($records -join ',') -eq 'uart-input.intent.json,uart-input.sent.json') 'Missing ordered records'
            Require ($port.bytes.Count -eq 1 -and $port.bytes[0] -eq 211) 'Wrong wire input'
        }
        if (-not $rx) { Require ($records.Count -eq 0 -and $port.bytes.Count -eq 0) 'TX case wrote input' }
        $checks++
    }
    foreach ($split in @(1, ($bytes.Length - 1))) {
        $state = New-UartDeadlineInput $row.variant
        $port = New-FakeSerial $false
        $publish = { param($name, $record) }
        Require (-not (Write-UartDeadlineInput $state $bytes[0..($split - 1)] $port $publish)) 'Partial prefix wrote input'
        Require ($port.attempts -eq 0) 'Write before complete ARMED'
        Require ((Write-UartDeadlineInput $state $bytes[$split..($bytes.Length - 1)] $port $publish) -eq $rx) 'Split admission failed'
        Assert-UartDeadlineInputComplete $state
        $checks++
    }
    $state = New-UartDeadlineInput $row.variant
    $port = New-FakeSerial $false
    $failed = $false
    try { $null = Write-UartDeadlineInput $state ([Text.Encoding]::ASCII.GetBytes('stale' + $row.prefix)) $port { throw 'must not publish' } }
    catch { $failed = $true }
    Require ($failed -and $port.attempts -eq 0) 'Stale epoch wrote input'
    $checks++
}
$tokens = $null
$errors = $null
$collector = Join-Path (Split-Path -Parent $PSScriptRoot) 'lib/app_isolation_serial.ps1'
$ast = [Management.Automation.Language.Parser]::ParseFile($collector, [ref]$tokens, [ref]$errors)
Require ($errors.Count -eq 0) 'Collector parse error'
$writes = @($ast.FindAll({ param($node)
    $node -is [Management.Automation.Language.CommandAst] -and $node.GetCommandName() -eq 'Write-UartDeadlineInput'
}, $true))
Require ($writes.Count -eq 1) 'Unexpected collector write path'
$gate = $writes[0].Parent
while ($null -ne $gate -and $gate -isnot [Management.Automation.Language.IfStatementAst]) { $gate = $gate.Parent }
Require ($null -ne $gate -and $gate.Clauses[0].Item1.Extent.Text -eq '$result.armed -and $null -ne $uartInput') 'Write outside explicit capture gate'
Require ($ast.Extent.Text.Contains("`$PSBoundParameters.ContainsKey('UartDeadlineVariant')")) 'Native writes enabled by default'
$checks++
Write-Output "NATIVE_UART_WRITE_TESTS checks=$checks hardware=false"
