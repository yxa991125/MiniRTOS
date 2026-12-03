param(
    [Parameter(Mandatory = $true)][string]$Port,
    [Parameter(Mandatory = $true)][int]$Baud,
    [Parameter(Mandatory = $true)][string]$Run,
    [Parameter(Mandatory = $true)][ValidatePattern('^[0-9a-f]{32}$')][string]$Token,
    [ValidateRange(1, 12)][int]$UartDeadlineVariant = 1
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$uartInput = $null
if ($PSBoundParameters.ContainsKey('UartDeadlineVariant')) {
    . (Join-Path $PSScriptRoot 'uart_deadline_input.ps1')
    $uartInput = New-UartDeadlineInput $UartDeadlineVariant
}
if ($Port -notmatch '^COM[1-9][0-9]*$' -or $Baud -ne 115200) { throw 'Explicit F411 virtual serial endpoint required' }
$folder = (Resolve-Path -LiteralPath $Run).Path
$utf8 = New-Object Text.UTF8Encoding($false)
function Save-NewJson([string]$Name, $Value) {
    $path = Join-Path $folder $Name
    $stream = [IO.File]::Open($path, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::Read)
    try {
        $bytes = $utf8.GetBytes(($Value | ConvertTo-Json -Depth 6 -Compress) + "`n")
        $stream.Write($bytes, 0, $bytes.Length)
        $stream.Flush()
    } finally { $stream.Dispose() }
}
$serial = $null
$pre = $null
$capture = $null
$journal = $null
$watch = [Diagnostics.Stopwatch]::StartNew()
$result = [ordered]@{ status = 'incomplete'; token = $Token; pid = $PID; armed = $false;
    bytes_pre_reset = 0; bytes_capture = 0; serial_closed = $false; error = $null }
$code = 2
try {
    foreach ($name in @('serial.ready.json','serial.result.json','serial.arm','serial.stop')) {
        if (Test-Path -LiteralPath (Join-Path $folder $name)) { throw 'Stale serial control file' }
    }
    if ($null -ne $uartInput) {
        foreach ($name in @('uart-input.intent.json', 'uart-input.sent.json')) {
            if (Test-Path -LiteralPath (Join-Path $folder $name)) { throw 'Stale native UART input record' }
        }
    }
    $pre = [IO.File]::Open((Join-Path $folder 'serial.pre-reset.bin'), [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::Read)
    $capture = [IO.File]::Open((Join-Path $folder 'serial.capture.bin'), [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::Read)
    $journal = [IO.StreamWriter]::new((Join-Path $folder 'serial.chunks.jsonl'), $false, $utf8)
    $journal.AutoFlush = $true
    $serial = New-Object IO.Ports.SerialPort($Port, $Baud, [IO.Ports.Parity]::None, 8, [IO.Ports.StopBits]::One)
    $serial.DtrEnable = $false
    $serial.RtsEnable = $false
    $serial.ReadTimeout = 50
    if ($null -ne $uartInput) { $serial.WriteTimeout = 500 }
    $serial.ReadBufferSize = 16384
    $serial.Open()
    $opened = $watch.ElapsedMilliseconds
    $ready = $false
    $stopRequested = $false
    $lastBytesAt = $watch.ElapsedMilliseconds
    $buffer = New-Object byte[] 512
    while ($watch.Elapsed.TotalSeconds -lt 90) {
        if (-not $ready -and $watch.ElapsedMilliseconds - $opened -ge 250) {
            Save-NewJson 'serial.ready.json' @{ token = $Token; pid = $PID; port = $Port; baud = $Baud }
            $ready = $true
        }
        $arm = Join-Path $folder 'serial.arm'
        if (-not $result.armed -and (Test-Path -LiteralPath $arm)) {
            if ([IO.File]::ReadAllText($arm) -ne $Token) { throw 'Serial arm token mismatch' }
            $result.armed = $true
        }
        $available = $serial.BytesToRead
        if ($available -gt 0) {
            $count = $serial.Read($buffer, 0, [Math]::Min($available, $buffer.Length))
            if ($count -le 0) { throw 'Serial read returned no bytes' }
            $phase = if ($result.armed) { 'capture' } else { 'pre-reset' }
            $target = if ($result.armed) { $capture } else { $pre }
            $target.Write($buffer, 0, $count)
            $target.Flush()
            $lastBytesAt = $watch.ElapsedMilliseconds
            if ($result.armed) { $result.bytes_capture += $count } else { $result.bytes_pre_reset += $count }
            $journal.WriteLine((@{ phase = $phase; elapsed_ticks = $watch.ElapsedTicks;
                bytes_base64 = [Convert]::ToBase64String($buffer, 0, $count) } | ConvertTo-Json -Compress))
            if ($result.bytes_pre_reset + $result.bytes_capture -gt 65536) { throw 'Serial capture limit exceeded' }
            if ($result.armed -and $null -ne $uartInput) {
                $publishInput = {
                    param($name, $value)
                    Save-NewJson $name @{ token = $Token; pid = $PID; elapsed_ticks = $watch.ElapsedTicks;
                        stopwatch_frequency = [Diagnostics.Stopwatch]::Frequency; input = $value }
                }
                $null = Write-UartDeadlineInput $uartInput ([byte[]]$buffer[0..($count - 1)]) $serial $publishInput
            }
        }
        $stop = Join-Path $folder 'serial.stop'
        if (Test-Path -LiteralPath $stop) {
            if ([IO.File]::ReadAllText($stop) -ne $Token) { throw 'Serial stop token mismatch' }
            if (-not $result.armed) { throw 'Serial stopped without a reset boundary' }
            if (!$stopRequested) { $stopRequested = $true; $lastBytesAt = $watch.ElapsedMilliseconds }
            if ($watch.ElapsedMilliseconds - $lastBytesAt -ge 100) {
                if ($null -ne $uartInput) { Assert-UartDeadlineInputComplete $uartInput }
                $result.status = 'passed'
                $code = 0
                break
            }
        }
        Start-Sleep -Milliseconds 10
    }
    if ($result.status -ne 'passed') { throw 'Serial collector hard deadline exceeded' }
} catch {
    $result.status = 'failed'
    $result.error = $_.Exception.Message
} finally {
    if ($null -ne $uartInput) {
        $result['uart_input'] = @{ variant = $uartInput.variant; armed = $uartInput.armed;
            requested = $uartInput.input_requested; attempted = $uartInput.input_attempted; sent = $uartInput.input_sent }
    }
    if ($null -ne $serial) {
        try { if ($serial.IsOpen) { $serial.Close() }; $result.serial_closed = $true }
        catch { $result.status = 'failed'; $result.error = $_.Exception.Message; $code = 2 }
        $serial.Dispose()
    }
    foreach ($stream in @($pre, $capture, $journal)) { if ($null -ne $stream) { $stream.Dispose() } }
    $result['elapsed_ticks'] = $watch.ElapsedTicks
    $result['stopwatch_frequency'] = [Diagnostics.Stopwatch]::Frequency
    Save-NewJson 'serial.result.json' $result
}
exit $code
