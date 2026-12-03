param([Parameter(Mandatory = $true)][string]$Cases)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
. (Join-Path (Split-Path -Parent $PSScriptRoot) 'lib/uart_deadline_input.ps1')
$rows = Get-Content -LiteralPath $Cases -Raw -Encoding UTF8 | ConvertFrom-Json
if (@($rows).Count -ne 12) { throw 'All twelve cases required' }
$boundaries = 0
$refusals = 0
foreach ($row in $rows) {
    $bytes = [Text.Encoding]::ASCII.GetBytes($row.prefix)
    $rx = $row.variant -in @(1, 2, 3, 7, 8, 9)
    for ($split = 1; $split -lt $bytes.Length; $split++) {
        $state = New-UartDeadlineInput $row.variant
        if (Update-UartDeadlineInput $state $bytes[0..($split - 1)]) { throw 'Input before complete armed line' }
        $send = Update-UartDeadlineInput $state $bytes[$split..($bytes.Length - 1)]
        if ($send -ne $rx -or -not $state.armed) { throw 'Missing/extra RX input' }
        if (Update-UartDeadlineInput $state $bytes) { throw 'Duplicate input request' }
        $boundaries++
    }
    $badPrefixes = @($row.prefix.Replace('reset=software', 'reset=pin'),
        $row.prefix.Replace('watchdog=false', 'watchdog=true'),
        $row.prefix.Replace('cpu=84000000', 'cpu=16000000'),
        $row.prefix.Replace('MSP=0x2001fe00', 'MSP=0x20018000'),
        ('old bytes' + $row.prefix), $row.prefix.Replace('operation=', 'operation=0'),
        $row.prefix.Replace("boot ok (F411)`n", "boot ok (F411)`r`n"))
    foreach ($bad in $badPrefixes) {
        $state = New-UartDeadlineInput $row.variant
        $rejected = $false
        try { $null = Update-UartDeadlineInput $state ([Text.Encoding]::ASCII.GetBytes($bad)) }
        catch { $rejected = $true }
        if (-not $rejected) { throw 'Bad armed prefix accepted' }
        $refusals++
    }
    $state = New-UartDeadlineInput $row.variant
    $rejected = $false
    try { $null = Update-UartDeadlineInput $state ([byte[]]@(0, 211)) } catch { $rejected = $true }
    if (-not $rejected) { throw 'Non-ASCII prefix accepted' }
    $refusals++
}
Write-Output "NATIVE_UART_INPUT_TESTS boundaries=$boundaries refusals=$refusals hardware=false"
