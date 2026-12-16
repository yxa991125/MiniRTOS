#requires -Version 5.1
[CmdletBinding()]
param(
    [string]$Chip = 'STM32F411RETx',
    [string]$Probe,
    [Parameter(Mandatory)][string]$Port,
    [ValidateRange(1, 4000000)][int]$Baud = 115200,
    [ValidateRange(1, 9999)][int]$Runs = 10,
    [string]$Binary = 'target/thumbv7em-none-eabihf/release/app-protected-bench',
    [Parameter(Mandatory)][string]$OutputDir,
    [ValidateRange(1, 3600000)][int]$ReadTimeoutMs = 45000,
    [switch]$NoFlash
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$utf8 = [Text.UTF8Encoding]::new($false)
$elf = (Get-Item -LiteralPath $Binary).FullName
$targetArgs = @('--chip', $Chip, '--protocol', 'swd')
if ($Probe) { $targetArgs += @('--probe', $Probe) }
$directory = [IO.Directory]::CreateDirectory($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDir))
$metaPath = Join-Path $directory.FullName 'capture_meta.json'
if ((Test-Path -LiteralPath $metaPath) -or $directory.GetFiles('run_*.log').Length) {
    throw "Capture directory already contains evidence: $OutputDir"
}

# Hold the hashed ELF open read-only through download and all resets.
$stream = [IO.File]::OpenRead($elf)
try {
    $sha = (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash.ToLowerInvariant()
    $meta = [ordered]@{
        created_utc = [DateTime]::UtcNow.ToString('o')
        chip = $Chip
        probe = $Probe
        port = $Port
        baud = $Baud
        runs = $Runs
        read_timeout_ms = $ReadTimeoutMs
        binary = $elf
        elf_sha256 = $sha
        no_flash = [bool]$NoFlash
        completed_runs = 0
    }
    [IO.File]::WriteAllText($metaPath, ($meta | ConvertTo-Json), $utf8)
    Write-Host "ELF SHA-256: $sha"
    if (-not $NoFlash) {
        & probe-rs download @targetArgs --verify $elf
        if ($LASTEXITCODE -ne 0) { throw "probe-rs download failed ($LASTEXITCODE)" }
    }

    $serial = [IO.Ports.SerialPort]::new($Port, $Baud, [IO.Ports.Parity]::None, 8, [IO.Ports.StopBits]::One)
    try {
        $serial.ReadBufferSize = 65536
        $serial.Open()
        for ($run = 1; $run -le $Runs; $run++) {
            $log = Join-Path $directory.FullName ('run_{0:D2}.log' -f $run)
            Write-Host "[$run/$Runs] $log"
            $serial.DiscardInBuffer()
            & probe-rs reset @targetArgs
            if ($LASTEXITCODE -ne 0) { throw "probe-rs reset failed ($LASTEXITCODE)" }

            $clock = [Diagnostics.Stopwatch]::StartNew()
            $capture = [Text.StringBuilder]::new()
            $done = $false
            try {
                while ($clock.ElapsedMilliseconds -lt $ReadTimeoutMs) {
                    $chunk = $serial.ReadExisting()
                    if (-not $chunk.Length) {
                        Start-Sleep -Milliseconds 10
                        continue
                    }
                    # ReadExisting preserves trailing spaces and partial lines.
                    $start = [Math]::Max(0, $capture.Length - 18)
                    [void]$capture.Append($chunk)
                    $tail = $capture.ToString($start, $capture.Length - $start)
                    if ($tail -cmatch '\nbench complete\r?\n') {
                        $done = $true
                        break
                    }
                }
            }
            finally {
                [IO.File]::WriteAllText($log, $capture.ToString(), $utf8)
            }
            if (-not $done) { throw "No bench complete within $ReadTimeoutMs ms; partial log: $log" }
            $meta.completed_runs = $run
            [IO.File]::WriteAllText($metaPath, ($meta | ConvertTo-Json), $utf8)
        }
    }
    finally {
        $serial.Dispose()
    }
}
finally {
    $stream.Dispose()
}
