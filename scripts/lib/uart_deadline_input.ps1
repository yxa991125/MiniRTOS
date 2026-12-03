# Pure prefix decoder. The collector owns the only write and capture epoch.
function New-UartDeadlineInput([int]$Variant) {
    if ($Variant -lt 1 -or $Variant -gt 12) { throw 'Explicit native UART variant required' }
    $kind = [int][Math]::Floor(($Variant - 1) / 3)
    return @{ variant = $Variant; operation = 13 + $kind; rx = ($kind -eq 0 -or $kind -eq 2);
        prefix = [Text.StringBuilder]::new(); armed = $false; input_requested = $false;
        input_attempted = $false; input_sent = $false }
}

function Update-UartDeadlineInput($State, [byte[]]$Bytes) {
    if ($State.armed) { return $false }
    if ($State.prefix.Length + $Bytes.Length -gt 4096) { throw 'Native UART admission prefix too long' }
    foreach ($byte in $Bytes) {
        if ($byte -ne 10 -and $byte -ne 13 -and ($byte -lt 32 -or $byte -ge 127)) {
            throw 'Non-ASCII native UART admission prefix'
        }
    }
    $null = $State.prefix.Append([Text.Encoding]::ASCII.GetString($Bytes))
    $text = $State.prefix.ToString()
    $end = $text.IndexOf("UART_DEADLINE_ARMED", [StringComparison]::Ordinal)
    if ($end -lt 0 -or $text.IndexOf("`r`n", $end, [StringComparison]::Ordinal) -lt 0) { return $false }
    $inputByte = if ($State.rx) { 211 } else { 0 }
    $pattern = '\Aboot ok \(F411\)\nreset=software\nMSP=0x([0-9a-f]{8}) PSP=0x00000000 VTOR=0x00000000\n' +
        'VEC PendSV=0x[0-9a-f]{8} SysTick=0x[0-9a-f]{8}\ncpu=84000000Hz\n' +
        "UART_DEADLINE_ARMED variant=$($State.variant) operation=$($State.operation) rx_input=$inputByte watchdog=false\r\n"
    $match = [regex]::Match($text, $pattern, [Text.RegularExpressions.RegexOptions]::CultureInvariant)
    if (-not $match.Success) { throw 'Native UART armed case/reset prefix mismatch' }
    $msp = [Convert]::ToUInt32($match.Groups[1].Value, 16)
    if ($msp -le 0x2001E000 -or $msp -gt 0x20020000 -or $msp % 8 -ne 0) { throw 'Native UART boot MSP range' }
    $State.armed = $true
    $State.input_requested = $State.rx
    return $State.input_requested
}

function Write-UartDeadlineInput($State, [byte[]]$Bytes, $Serial, [scriptblock]$Publish) {
    if (-not (Update-UartDeadlineInput $State $Bytes)) { return $false }
    $record = @{ variant = $State.variant; operation = $State.operation;
        bytes_base64 = '0w=='; count = 1; attempt = 1 }
    # Publish intent before touching the port. A failed/uncertain write must never retry.
    $null = & $Publish 'uart-input.intent.json' $record
    $State.input_attempted = $true
    try { $Serial.Write([byte[]]@(211), 0, 1) }
    catch { throw "Native UART input write outcome uncertain; no retry: $($_.Exception.Message)" }
    $State.input_sent = $true
    $null = & $Publish 'uart-input.sent.json' $record
    return $true
}

function Assert-UartDeadlineInputComplete($State) {
    if (-not $State.armed -or $State.input_requested -ne $State.rx -or
        $State.input_attempted -ne $State.rx -or $State.input_sent -ne $State.rx) {
        throw 'Native UART input admission or single-byte completion missing'
    }
}
