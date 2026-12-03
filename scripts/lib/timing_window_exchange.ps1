param(
    [Parameter(Mandatory=$true)][ValidateSet('COM6')][string]$Port,
    [Parameter(Mandatory=$true)][ValidateSet('START','END','FROZEN')][string]$Action,
    [Parameter(Mandatory=$true)][ValidatePattern('^[0-9a-f]{32}$')][string]$Nonce,
    [Parameter(Mandatory=$true)][string]$Output
)
$ErrorActionPreference = 'Stop'
if ($Nonce -ceq ('0'*32)) { throw 'Zero nonce' }
if (Test-Path -LiteralPath $Output) { throw 'Exchange output already exists' }
$null = New-Item -ItemType Directory -Path $Output
$serial = [IO.Ports.SerialPort]::new($Port,115200,[IO.Ports.Parity]::None,8,[IO.Ports.StopBits]::One)
$serial.DtrEnable=$false
$serial.RtsEnable=$false
$serial.Handshake=[IO.Ports.Handshake]::None
$serial.ReadTimeout=50
$serial.WriteTimeout=1500
$pre=[IO.File]::Open((Join-Path $Output 'pre.bin'),[IO.FileMode]::CreateNew)
$rx=[IO.File]::Open((Join-Path $Output 'rx.bin'),[IO.FileMode]::CreateNew)
$chunks=[IO.StreamWriter]::new((Join-Path $Output 'chunks.jsonl'),$false,[Text.UTF8Encoding]::new($false))
$chunks.AutoFlush=$true
$watch=[Diagnostics.Stopwatch]::StartNew()
$buffer=[byte[]]::new(512)
$status='failed'
$failure=$null
$closed=$false
try {
    $serial.Open()
    # Preserve the bounded pre-request tail; it is never a command reply.
    $until=$watch.ElapsedMilliseconds+100
    while ($watch.ElapsedMilliseconds -lt $until) {
        if ($serial.BytesToRead -gt 0) {
            $n=$serial.Read($buffer,0,[Math]::Min($buffer.Length,$serial.BytesToRead))
            $pre.Write($buffer,0,$n)
            if ($pre.Length -gt 65536) { throw 'Pre-request queue limit' }
        } else { Start-Sleep -Milliseconds 5 }
    }
    $request=[Text.Encoding]::ASCII.GetBytes("TIMING $Action $Nonce`r`n")
    [IO.File]::WriteAllBytes((Join-Path $Output 'request.bin'),$request)
    $serial.Write($request,0,$request.Length)
    $sent=$watch.ElapsedMilliseconds
    $until=$sent+3000
    $line=[Collections.Generic.List[byte]]::new()
    $seen=$false
    while ($watch.ElapsedMilliseconds -lt $until) {
        try { $n=$serial.Read($buffer,0,$buffer.Length) } catch [TimeoutException] { continue }
        if ($n -le 0) { throw 'Empty serial read' }
        $offset=$rx.Length
        $rx.Write($buffer,0,$n)
        $rx.Flush()
        $chunks.WriteLine((@{offset=$offset;count=$n;elapsed_ms=$watch.ElapsedMilliseconds} | ConvertTo-Json -Compress))
        if ($rx.Length -gt 65536) { throw 'Reply byte limit' }
        for ($i=0;$i -lt $n;$i++) {
            $line.Add($buffer[$i])
            if ($line.Count -gt 2048) { throw 'Reply line limit' }
            if ($buffer[$i] -eq 10) {
                $text=[Text.Encoding]::GetEncoding(28591).GetString($line.ToArray())
                if ($text.StartsWith('TIMING ') -or $text.StartsWith('ERR ')) {
                    if ($seen) { throw 'Duplicate witness reply' }
                    $seen=$true
                    $until=[Math]::Min($until,$watch.ElapsedMilliseconds+100)
                }
                $line.Clear()
            }
        }
    }
    if (!$seen) { throw 'Witness reply deadline' }
    if ($line.Count -ne 0) { throw 'Partial reply tail' }
    $status='received'
} catch { $failure=$_.Exception.Message }
finally {
    try { if ($serial.IsOpen) { $serial.Close() }; $serial.Dispose(); $closed=$true }
    catch { $failure=$_.Exception.Message; $status='failed' }
    $pre.Dispose()
    $rx.Dispose()
    $chunks.Dispose()
    @{status=$status;failure=$failure;port_closed=$closed;port=$Port;action=$Action;nonce=$Nonce;
      baud=115200;dtr=$false;rts=$false;retries=0;reset=$false;elapsed_ms=$watch.ElapsedMilliseconds} |
        ConvertTo-Json | Set-Content -LiteralPath (Join-Path $Output 'result.json') -Encoding UTF8
}
if ($status -ne 'received' -or !$closed) { throw "Witness exchange failed: $failure" }
