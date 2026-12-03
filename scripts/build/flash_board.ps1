param(
    [Parameter(Mandatory = $true)]
    [string]$Board,
    [Parameter(Mandatory = $true)]
    [string]$Image,
    [ValidateRange(0, 50000)][int]$Speed = 100,
    [string]$Probe,
    [switch]$ResetAfter,
    [switch]$SkipVerify,
    [switch]$AllowLegacyImage
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = Split-Path -Parent (Split-Path -Parent $scriptDir)
. (Join-Path (Join-Path (Split-Path -Parent $scriptDir) 'lib') 'board_profiles.ps1')
. (Join-Path (Join-Path (Split-Path -Parent $scriptDir) 'lib') 'firmware_identity.ps1')

$boardConfig = Resolve-BoardConfig -Name $Board
$imagePath = (Resolve-Path $Image).Path
# Keep the checked bytes stable through hashing, download and optional reset.
$imageLease = [IO.File]::Open($imagePath,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
try {
# The marker is inside the ELF, so renaming/copying it without metadata cannot
# accidentally turn a link audit into runnable board firmware.
if ([Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($imagePath)).Contains('CORTEXOS_LINK_AUDIT_ONLY_V1')) {
    throw 'Link-only MPU layout artifact is not flashable'
}
$identity = Read-FirmwareIdentity -Image $imagePath
if ($null -eq $identity) {
    if (!$AllowLegacyImage) { throw 'Legacy ELF has no firmware identity; explicit AllowLegacyImage is required' }
    Write-Warning 'Legacy image: board/mode identity cannot be verified from the ELF'
} else {
    Assert-FirmwareIdentity -Identity $identity -Board $boardConfig.name -ForFlash
}
$timestamp = Get-Date -Format 'yyyyMMdd_HHmmss'
$outDir = Join-Path (Join-Path $repoRoot 'runs/flash') ("{0}_{1}" -f $timestamp, $boardConfig.name)
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$metaPath = Join-Path $outDir 'flash_meta.json'
$logPath = Join-Path $outDir 'flash.log'
$gitSha = (& git -C $repoRoot rev-parse HEAD).Trim()

$downloadArgs = @(
    'download',
    '--chip', $boardConfig.chip,
    '--protocol', $boardConfig.probe_protocol,
    $imagePath
)
if ($Speed -gt 0) { $downloadArgs += @('--speed', $Speed) }
if ($Probe) {
    $downloadArgs += @('--probe', $Probe)
}
if (-not $SkipVerify) {
    $downloadArgs += '--verify'
}

$meta = [ordered]@{
    board = $boardConfig.name
    chip = $boardConfig.chip
    image = $imagePath
    firmware_sha256 = (Get-FileHash -LiteralPath $imagePath -Algorithm SHA256).Hash
    firmware_identity = $identity
    legacy_image = ($null -eq $identity)
    speed = $Speed
    probe_default_speed = ($Speed -eq 0)
    probe = $Probe
    reset_after = [bool]$ResetAfter
    verify = (-not $SkipVerify)
    git_sha = $gitSha
    download_command = ('probe-rs ' + ($downloadArgs -join ' '))
    output_dir = $outDir
}
$meta | ConvertTo-Json -Depth 4 | Set-Content -Path $metaPath -Encoding UTF8

Write-Host ("flashing board={0} image={1}" -f $boardConfig.name, $imagePath)
$stdoutPath = Join-Path $outDir 'flash.stdout.log'
$stderrPath = Join-Path $outDir 'flash.stderr.log'
$proc = Start-Process -FilePath 'probe-rs' -ArgumentList $downloadArgs -WorkingDirectory $repoRoot -NoNewWindow -Wait -PassThru -RedirectStandardOutput $stdoutPath -RedirectStandardError $stderrPath
if (Test-Path $stdoutPath) { Get-Content $stdoutPath | Tee-Object -FilePath $logPath -Append | Out-Null }
if (Test-Path $stderrPath) { Get-Content $stderrPath | Tee-Object -FilePath $logPath -Append | Out-Null }
if ($proc.ExitCode -ne 0) {
    exit $proc.ExitCode
}

if ($ResetAfter) {
    $resetArgs = @(
        'reset',
        '--chip', $boardConfig.chip,
        '--protocol', $boardConfig.probe_protocol
    )
    if ($Speed -gt 0) { $resetArgs += @('--speed', $Speed) }
    if ($Probe) {
        $resetArgs += @('--probe', $Probe)
    }
    Add-Content -Path $logPath -Value "`n[reset] probe-rs $($resetArgs -join ' ')"
    $resetOut = Join-Path $outDir 'reset.stdout.log'
    $resetErr = Join-Path $outDir 'reset.stderr.log'
    $resetProc = Start-Process -FilePath 'probe-rs' -ArgumentList $resetArgs -WorkingDirectory $repoRoot -NoNewWindow -Wait -PassThru -RedirectStandardOutput $resetOut -RedirectStandardError $resetErr
    if (Test-Path $resetOut) { Get-Content $resetOut | Tee-Object -FilePath $logPath -Append | Out-Null }
    if (Test-Path $resetErr) { Get-Content $resetErr | Tee-Object -FilePath $logPath -Append | Out-Null }
    if ($resetProc.ExitCode -ne 0) {
        exit $resetProc.ExitCode
    }
}

Write-Host ("meta: {0}" -f $metaPath)
} finally {
    $imageLease.Dispose()
}
