param(
    [Parameter(Mandatory = $true)]
    [string]$Port,
    [string]$Board = "f103rct6-generic",
    [int]$Baud = 0,
    [string]$Chip,
    [string]$Probe,
    [int]$Speed = 100,
    [int]$ReadTimeoutMs = 200,
    [int]$StartupWindowMs = 1200,
    [int]$DrainWindowMs = 300,
    [string]$Command,
    [switch]$ResetTarget
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = Split-Path -Parent (Split-Path -Parent $scriptDir)
. (Join-Path (Join-Path (Split-Path -Parent $scriptDir) 'lib') 'board_profiles.ps1')

$boardConfig = Resolve-BoardConfig -Name $Board
if ($Baud -le 0) {
    if ($boardConfig.PSObject.Properties.Name -contains 'baud') {
        $Baud = [int]$boardConfig.baud
    } else {
        $Baud = 115200
    }
}
$dtrEnable = if ($boardConfig.PSObject.Properties.Name -contains 'serial_dtr_enable') { [bool]$boardConfig.serial_dtr_enable } else { $false }
$rtsEnable = if ($boardConfig.PSObject.Properties.Name -contains 'serial_rts_enable') { [bool]$boardConfig.serial_rts_enable } else { $false }
if ([string]::IsNullOrWhiteSpace($Chip)) {
    $Chip = $boardConfig.chip
}

function Normalize-Line {
    param([string]$RawLine)
    if ($null -eq $RawLine) {
        return ""
    }

    $line = $RawLine -replace "[\u0000-\u0008\u000B\u000C\u000E-\u001F\u007F]", ""
    return $line.TrimEnd("`r", "`n").Trim()
}

function Read-AvailableLines {
    param(
        [System.IO.Ports.SerialPort]$Serial,
        [int]$WindowMs
    )

    $deadline = (Get-Date).AddMilliseconds($WindowMs)
    while ((Get-Date) -lt $deadline) {
        try {
            $line = Normalize-Line -RawLine ($Serial.ReadLine())
            if (-not [string]::IsNullOrWhiteSpace($line)) {
                Write-Host $line
                $deadline = (Get-Date).AddMilliseconds($WindowMs)
            }
        }
        catch [System.TimeoutException] {
        }
    }
}

function Reset-Target {
    param(
        [string]$ChipName,
        [string]$ProbeSelector,
        [int]$ProbeSpeed,
        [string]$Protocol
    )

    $resetArgs = @(
        'reset',
        '--chip', $ChipName,
        '--protocol', $Protocol,
        '--speed', $ProbeSpeed
    )
    if ($ProbeSelector) {
        $resetArgs += @('--probe', $ProbeSelector)
    }

    & probe-rs $resetArgs
    if ($LASTEXITCODE -ne 0) {
        throw "probe-rs reset failed"
    }
}

$serial = $null
try {
    $serial = New-Object System.IO.Ports.SerialPort $Port, $Baud, "None", 8, "One"
    $serial.NewLine = "`n"
    $serial.ReadTimeout = $ReadTimeoutMs
    $serial.WriteTimeout = 1000
    $serial.DtrEnable = $dtrEnable
    $serial.RtsEnable = $rtsEnable
    $serial.Open()
    $serial.DiscardInBuffer()
    $serial.DiscardOutBuffer()

    Write-Host ("opened {0} board={1} baud={2}" -f $Port, $boardConfig.name, $Baud)

    if ($ResetTarget) {
        Write-Host "resetting target via probe-rs..."
        Reset-Target -ChipName $Chip -ProbeSelector $Probe -ProbeSpeed $Speed -Protocol $boardConfig.probe_protocol
        Start-Sleep -Milliseconds 120
    }

    if ($StartupWindowMs -gt 0) {
        Read-AvailableLines -Serial $serial -WindowMs $StartupWindowMs
    }

    if (-not [string]::IsNullOrWhiteSpace($Command)) {
        $serial.Write($Command + "`r`n")
        Read-AvailableLines -Serial $serial -WindowMs $DrainWindowMs
        exit 0
    }

    Write-Host "interactive mode: type command, 'exit' to quit"
    while ($true) {
        $inputLine = Read-Host
        if ($inputLine -eq 'exit') {
            break
        }
        if ([string]::IsNullOrWhiteSpace($inputLine)) {
            continue
        }

        $serial.Write($inputLine + "`r`n")
        Read-AvailableLines -Serial $serial -WindowMs $DrainWindowMs
    }
}
finally {
    if ($null -ne $serial) {
        if ($serial.IsOpen) {
            $serial.Close()
        }
        $serial.Dispose()
    }
}
