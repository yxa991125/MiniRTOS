#requires -Version 5.1
<#
One directory per condition. Run from the firmware checkout; -SourceSha
defaults to HEAD. Python 3 (stdlib only) plans before reset and decodes
after capture; no subprocess or reply parsing in the traffic loop.
RateHz counts input lines, including silent ones. In silent_cpu, writes
carry up to four space/LFs or one tagged ECHO or STAT. SilentPerProbe is
the number of silent lines between probes, not the size of a write.
Timestamps measure Write return and ReadExisting return, not UART pin edges.
#>
[CmdletBinding()]
param(
    [string]$Chip = 'STM32F411RETx',
    [string]$Probe,
    [Parameter(Mandatory)][string]$Port,
    [ValidateRange(1,4000000)][int]$Baud = 115200,
    [Parameter(Mandatory)][ValidateSet('f411-nucleo','f303-discovery')][string]$BoardId,
    [Parameter(Mandatory)][string]$BuildId,
    [Parameter(Mandatory)][ValidateSet('D0','L','L-CPU','H')][string]$Deployment,
    [Parameter(Mandatory)][string]$Tuning,
    [Parameter(Mandatory)][string]$PriorityMap,
    [string]$Binary = 'target/thumbv7em-none-eabihf/release/app-protected-ref',
    [Parameter(Mandatory)][string]$OutputDir,
    [ValidateRange(1,9999)][int]$Blocks = 5,
    [Parameter(Mandatory)][ValidateSet('contract','cli_mix','wire_heavy','silent_cpu')][string]$Suite,
    [ValidateRange(0.01,5500)][double]$RateHz = $(switch ($Suite) {
        'silent_cpu' { 1000 }
        'wire_heavy' { 80 }
        default { 20 }
    }),
    [ValidateRange(6.5,3600)][double]$DurationSec = 6.5,
    [int]$Seed = 20261217,
    [ValidateRange(1,4096)][int]$SilentPerProbe = 15,
    [ValidateRange(1,187)][int]$EchoBytes = 120,
    [ValidateRange(2,1000000)][int]$StatEveryProbes = 20,
    [ValidateRange(0,3600000)][int]$PhaseOffsetMs = 0,
    [string]$SourceSha,
    [switch]$NoFlash
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$utf8 = [Text.UTF8Encoding]::new($false)
$decoder = Join-Path $PSScriptRoot 'p4_analyze.py'

function Save-Json($path, $value) {
    [IO.File]::WriteAllText($path, ($value | ConvertTo-Json -Depth 8 -Compress), $utf8)
}

function Invoke-Probe([string[]]$Arguments) {
    # Windows PowerShell promotes native stderr to ErrorRecord even on success.
    try {
        $ErrorActionPreference = 'Continue'
        $messages = & probe-rs @Arguments 2>&1
        $code = $LASTEXITCODE
    }
    finally { $ErrorActionPreference = 'Stop' }
    foreach ($message in $messages) { Write-Host "$message" }
    if ($code -ne 0) { throw "probe-rs $($Arguments[0]) failed ($code)" }
}

function Drain-Serial {
    $chunk = $serial.ReadExisting()
    if (!$chunk.Length) { return }
    # All LFs in one read share its completion timestamp (host observation).
    $us = [long]($sw.ElapsedTicks * $usPerTick)
    [void]$raw.Append($chunk)
    $start = 0
    while (($lf = $chunk.IndexOf([char]10, $start)) -ge 0) {
        [void]$partial.Append($chunk, $start, ($lf - $start))
        $rxTimes.Add($us)
        if ($partial.ToString().StartsWith('health:')) { $observed.Health = $true }
        [void]$partial.Clear()
        $start = $lf + 1
    }
    [void]$partial.Append($chunk, $start, ($chunk.Length - $start))
}

function Wait-Until([double]$deadline) {
    while ($sw.Elapsed.TotalSeconds -lt $deadline) {
        Drain-Serial
        if (($deadline - $sw.Elapsed.TotalSeconds) -gt 0.020) { Start-Sleep -Milliseconds 1 }
    }
}

function Capture-Block($index) {
    $base = Join-Path $dir.FullName ('block_{0:D2}' -f $index)
    $raw = [Text.StringBuilder]::new()
    $partial = [Text.StringBuilder]::new()
    $observed = @{ Health = $false }
    $rxTimes = [Collections.Generic.List[long]]::new()
    $txTimes = [long[]]::new($plan.frames.Length)
    $usPerTick = 1000000.0 / [Diagnostics.Stopwatch]::Frequency
    $serial.DiscardInBuffer()
    Invoke-Probe (@('reset') + $targetArgs)
    $sw = [Diagnostics.Stopwatch]::StartNew()
    try {
        Wait-Until (0.4 + $PhaseOffsetMs / 1000.0)
        $origin = $sw.Elapsed.TotalSeconds
        $last = $txTimes.Length - 1
        for ($i = 0; $i -lt $last; $i++) {
            $nextSend = $origin + $plan.frames[$i].due_us / 1000000.0
            while ($sw.Elapsed.TotalSeconds -lt $nextSend) {
                Drain-Serial
                if (($nextSend - $sw.Elapsed.TotalSeconds) -gt 0.020) { Start-Sleep -Milliseconds 1 }
            }
            $serial.Write($plan.frames[$i].wire)
            $txTimes[$i] = [long]($sw.ElapsedTicks * $usPerTick)
            Drain-Serial
        }
        Wait-Until ($origin + $plan.duration_us / 1000000.0)
        # Do not let a queued host write consume the quiet interval.
        $deadline = $sw.Elapsed.TotalSeconds + 2
        while ($serial.BytesToWrite -gt 0) {
            Drain-Serial
            if ($sw.Elapsed.TotalSeconds -gt $deadline) { throw 'UART TX backlog did not drain' }
        }
        $trafficEnd = [long]($sw.ElapsedTicks * $usPerTick)
        Wait-Until ($sw.Elapsed.TotalSeconds + 0.7)
        $serial.Write($plan.frames[$last].wire)
        $txTimes[$last] = [long]($sw.ElapsedTicks * $usPerTick)
        Wait-Until ($sw.Elapsed.TotalSeconds + 1.5)
        if (!$observed.Health -and $sw.Elapsed.TotalSeconds -lt 5.6) { Wait-Until 5.6 }
        Drain-Serial
    }
    finally {
        [IO.File]::WriteAllText("$base.raw.log", $raw.ToString(), $serial.Encoding)
    }
    $record = [ordered]@{
        capture = $config; block = $index; input_sha256 = $inputHash
        boot_banner_count = [regex]::Matches($raw.ToString(), 'boot ok \([^)]+\)|CortexOS\b').Count
        raw_sha256 = (Get-FileHash -LiteralPath "$base.raw.log" -Algorithm SHA256).Hash.ToLowerInvariant()
        start_us = [long]($origin * 1000000); end_us = $trafficEnd
        send_end_us = $txTimes; recv_end_us = $rxTimes.ToArray()
    }
    Save-Json "$base.json" $record
    & python -B $decoder --finalize "$base.json"
    if ($LASTEXITCODE -ne 0) { throw "Block $index failed integrity checks; retained $base.*" }
}

if (![Diagnostics.Stopwatch]::IsHighResolution) { throw 'High-resolution Stopwatch required' }
[void](Get-Command probe-rs -CommandType Application)
if (!$SourceSha) {
    $SourceSha = & git -C $PSScriptRoot rev-parse HEAD
    if ($LASTEXITCODE -ne 0) { throw 'Cannot determine firmware commit; specify -SourceSha' }
}
$elf = (Get-Item -LiteralPath $Binary).FullName
$targetArgs = @('--chip', $Chip, '--protocol', 'swd')
if ($Probe) { $targetArgs += @('--probe', $Probe) }
$dir = [IO.Directory]::CreateDirectory($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDir))
if ($dir.GetFileSystemInfos().Length) { throw "Non-empty OutputDir: $OutputDir" }
$metaPath = Join-Path $dir.FullName 'capture_meta.json'
$stream = [IO.File]::OpenRead($elf)
try {
    $config = [ordered]@{
        created_utc = [DateTime]::UtcNow.ToString('o')
        source_sha = $SourceSha; binary = $elf
        elf_sha256 = (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash.ToLowerInvariant()
        board_id = $BoardId.ToLowerInvariant(); build_id = $BuildId
        deployment = $Deployment.ToUpperInvariant(); tuning = $Tuning; priority_map = $PriorityMap
        chip = $Chip; probe = $Probe; port = $Port; baud = $Baud; no_flash = [bool]$NoFlash
        suite = $Suite.ToLowerInvariant(); blocks = $Blocks; rate_hz = $RateHz
        duration_sec = $DurationSec; seed = $Seed; silent_per_probe = $SilentPerProbe
        echo_bytes = $EchoBytes; stat_every_probes = $StatEveryProbes; phase_offset_ms = $PhaseOffsetMs
        stopwatch_hz = [Diagnostics.Stopwatch]::Frequency
    }
    $meta = [ordered]@{ capture = $config; completed_blocks = 0; block_sha256 = @() }
    Save-Json $metaPath $meta
    $json = & python -B $decoder --plan $metaPath
    if ($LASTEXITCODE -ne 0) { throw 'Cannot prepare traffic' }
    $plan = ConvertFrom-Json -InputObject $json
    $bytes = [Text.Encoding]::ASCII.GetBytes(($plan.frames.wire -join ''))
    $inputs = [IO.MemoryStream]::new($bytes)
    try { $inputHash = (Get-FileHash -InputStream $inputs -Algorithm SHA256).Hash.ToLowerInvariant() }
    finally { $inputs.Dispose() }
    if ($inputHash -cne $plan.input_sha256) { throw 'Serialized stream mismatch' }
    if ($plan.traffic_bytes * 10 -gt $Baud * $DurationSec -and $Suite -ne 'contract') {
        Write-Warning 'Offered traffic exceeds 8N1 input bandwidth. Host writes can queue; check achieved_hz. For silent_cpu at 5500 lines/s and 115200 baud, use -SilentPerProbe 127.'
    }
    Write-Host "ELF SHA-256: $($config.elf_sha256) input SHA-256: $inputHash"
    if (!$NoFlash) { Invoke-Probe (@('download') + $targetArgs + @('--verify', $elf)) }
    $serial = [IO.Ports.SerialPort]::new($Port, $Baud, [IO.Ports.Parity]::None, 8, [IO.Ports.StopBits]::One)
    try {
        $serial.Encoding = [Text.Encoding]::GetEncoding(28591) # preserve every RX byte
        $serial.ReadBufferSize = 65536
        $serial.WriteTimeout = 1500
        $serial.Open()
        for ($block = 1; $block -le $Blocks; $block++) {
            Write-Host "[$block/$Blocks] $Suite"
            Capture-Block $block
            $path = Join-Path $dir.FullName ('block_{0:D2}.json' -f $block)
            $meta.block_sha256 += (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
            $meta.completed_blocks = $block
            Save-Json $metaPath $meta
        }
    }
    finally { $serial.Dispose() }
}
finally { $stream.Dispose() }
