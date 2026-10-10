param(
    [string]$BoardSpecPath = '',
    [string[]]$Board = @(),
    [switch]$IncludeOptionalBuilds,
    [switch]$EmitValidationReport,
    [switch]$EmitArtifactDrafts,
    [string]$ArtifactDraftOutDir = '',
    [switch]$SkipRegression
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = Split-Path -Parent (Split-Path -Parent $scriptDir)

function New-UniqueRunDirectory {
    param(
        [string]$Parent,
        [string]$BaseName
    )

    New-Item -ItemType Directory -Force -Path $Parent | Out-Null

    for ($i = 0; $i -lt 100; $i += 1) {
        $name = $BaseName
        if ($i -gt 0) {
            $name = "{0}_{1:D2}" -f $BaseName, $i
        }

        $candidate = Join-Path $Parent $name
        if (Test-Path -LiteralPath $candidate) {
            continue
        }

        New-Item -ItemType Directory -Path $candidate | Out-Null
        return $candidate
    }

    throw "unable to create unique run directory under $Parent for $BaseName"
}

$timestamp = Get-Date -Format 'yyyyMMdd_HHmmss_fff'
$runBaseName = "{0}_pid{1}" -f $timestamp, $PID
$outDir = New-UniqueRunDirectory -Parent (Join-Path $repoRoot 'runs/board_onboarding/checks') -BaseName $runBaseName
$runId = Split-Path -Leaf $outDir

$script:results = New-Object System.Collections.Generic.List[object]
$script:requiredFailed = $false
$script:stepIndex = 0

function Add-StepResult {
    param(
        [string]$Step,
        [string]$Status,
        [bool]$Required,
        [int]$ExitCode,
        [double]$Seconds,
        [string]$Command,
        [string]$StdoutPath,
        [string]$StderrPath,
        [string]$Note
    )

    $script:results.Add([pscustomobject]@{
        step = $Step
        status = $Status
        required = $Required
        exit_code = $ExitCode
        duration_s = [math]::Round($Seconds, 2)
        command = $Command
        stdout = $StdoutPath
        stderr = $StderrPath
        note = $Note
    })

    if ($Required -and $Status -ne 'PASS') {
        $script:requiredFailed = $true
    }
}

function Invoke-GateStep {
    param(
        [string]$Name,
        [bool]$Required,
        [string]$FilePath,
        [string[]]$Arguments
    )

    $script:stepIndex += 1
    $tag = "{0:D2}_{1}" -f $script:stepIndex, $Name
    $stdoutPath = Join-Path $script:outDir ($tag + '.stdout.log')
    $stderrPath = Join-Path $script:outDir ($tag + '.stderr.log')
    $command = $FilePath + ' ' + ($Arguments -join ' ')

    Write-Host ("[{0}] {1}" -f $tag, $command)
    $started = Get-Date
    $exitCode = -1
    $status = 'FAIL'
    $note = ''

    try {
        $proc = Start-Process -FilePath $FilePath -ArgumentList $Arguments -WorkingDirectory $repoRoot -NoNewWindow -Wait -PassThru -RedirectStandardOutput $stdoutPath -RedirectStandardError $stderrPath
        $exitCode = $proc.ExitCode
        if ($exitCode -eq 0) {
            $status = 'PASS'
        } else {
            $note = "exit_code=$exitCode"
        }
    } catch {
        $note = $_.Exception.Message
    }

    $seconds = ((Get-Date) - $started).TotalSeconds
    Add-StepResult -Step $Name -Status $status -Required $Required -ExitCode $exitCode -Seconds $seconds -Command $command -StdoutPath $stdoutPath -StderrPath $stderrPath -Note $note
}

function Add-SkippedStep {
    param(
        [string]$Name,
        [string]$Reason
    )

    $script:stepIndex += 1
    $tag = "{0:D2}_{1}" -f $script:stepIndex, $Name
    Write-Host ("[{0}] SKIP ({1})" -f $tag, $Reason)
    Add-StepResult -Step $Name -Status 'SKIP' -Required $false -ExitCode 0 -Seconds 0 -Command '' -StdoutPath '' -StderrPath '' -Note $Reason
}

$psh = 'powershell'
$prefix = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File')

$validationArgs = $prefix + @(Join-Path $repoRoot 'scripts/board/validate_board_specs.ps1')
if (-not [string]::IsNullOrWhiteSpace($BoardSpecPath)) {
    $validationArgs += @('-SpecPath', $BoardSpecPath)
}
foreach ($boardName in @($Board)) {
    if (-not [string]::IsNullOrWhiteSpace($boardName)) {
        $validationArgs += @('-Board', $boardName)
    }
}
if ($EmitValidationReport) {
    $validationArgs += @('-EmitReport', '-ReportDir', $outDir)
}

Invoke-GateStep -Name 'validate_board_specs' -Required $true -FilePath $psh -Arguments $validationArgs

if ($EmitArtifactDrafts) {
    if ([string]::IsNullOrWhiteSpace($ArtifactDraftOutDir)) {
        $ArtifactDraftOutDir = Join-Path $outDir 'artifact_drafts'
    }

    $artifactDraftArgs = $prefix + @(Join-Path $repoRoot 'scripts/board/generate_board_artifact_drafts.ps1')
    if (-not [string]::IsNullOrWhiteSpace($BoardSpecPath)) {
        $artifactDraftArgs += @('-SpecPath', $BoardSpecPath)
    }
    $artifactDraftArgs += @('-OutDir', $ArtifactDraftOutDir, '-Force')
    foreach ($boardName in @($Board)) {
        if (-not [string]::IsNullOrWhiteSpace($boardName)) {
            $artifactDraftArgs += @('-Board', $boardName)
        }
    }

    Invoke-GateStep -Name 'generate_artifact_drafts' -Required $true -FilePath $psh -Arguments $artifactDraftArgs
} else {
    Add-SkippedStep -Name 'generate_artifact_drafts' -Reason 'EmitArtifactDrafts not enabled'
}

if ($SkipRegression) {
    Add-SkippedStep -Name 'board_spec_compile_regression' -Reason 'SkipRegression enabled'
} else {
    $regressionArgs = $prefix + @(
        (Join-Path $repoRoot 'scripts/test/run_multiboard_regression.ps1'),
        '-BuildMatrixSource', 'BoardSpec',
        '-SkipSmoke'
    )
    if (-not [string]::IsNullOrWhiteSpace($BoardSpecPath)) {
        $regressionArgs += @('-BoardSpecPath', $BoardSpecPath)
    }
    foreach ($boardName in @($Board)) {
        if (-not [string]::IsNullOrWhiteSpace($boardName)) {
            $regressionArgs += @('-Board', $boardName)
        }
    }
    if ($IncludeOptionalBuilds) {
        $regressionArgs += '-IncludeBoardSpecOptionalBuilds'
    }

    Invoke-GateStep -Name 'board_spec_compile_regression' -Required $true -FilePath $psh -Arguments $regressionArgs
}

$summaryPath = Join-Path $outDir 'summary.json'
$metaPath = Join-Path $outDir 'meta.json'

[pscustomobject]@{
    timestamp = $timestamp
    run_id = $runId
    board_spec_path = $BoardSpecPath
    board_filter = @($Board)
    include_optional_builds = [bool]$IncludeOptionalBuilds
    emit_validation_report = [bool]$EmitValidationReport
    emit_artifact_drafts = [bool]$EmitArtifactDrafts
    artifact_draft_out_dir = $ArtifactDraftOutDir
    skip_regression = [bool]$SkipRegression
    git_sha = (& git -C $repoRoot rev-parse HEAD).Trim()
    output_dir = $outDir
} | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $metaPath -Encoding UTF8

$script:results.ToArray() | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $summaryPath -Encoding UTF8

$passCount = @($script:results.ToArray() | Where-Object { $_.status -eq 'PASS' }).Count
$failCount = @($script:results.ToArray() | Where-Object { $_.status -eq 'FAIL' }).Count
$skipCount = @($script:results.ToArray() | Where-Object { $_.status -eq 'SKIP' }).Count

Write-Host ("summary: pass={0} fail={1} skip={2}" -f $passCount, $failCount, $skipCount)
Write-Host ("output:  {0}" -f $outDir)

if ($script:requiredFailed) {
    exit 1
}
