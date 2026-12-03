param(
    [Parameter(Mandatory=$true)][string]$BuildMatrix,
    [Parameter(Mandatory=$true)][string]$ProbeBuildMeta,
    [Parameter(Mandatory=$true)][string]$AuditBuildMeta
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$testScriptPath = $MyInvocation.MyCommand.Path
. (Join-Path $root 'scripts/lib/board_profiles.ps1')
. (Join-Path $root 'scripts/lib/app_test_image.ps1')
$run = Join-Path $root ('runs/app-image-tests/' + (Get-Date -Format 'yyyyMMdd-HHmmss') + '-' + [guid]::NewGuid().ToString('N').Substring(0,6))
[void][IO.Directory]::CreateDirectory($run)
$checks = [Collections.Generic.List[object]]::new()
$matrix = Get-Content -LiteralPath $BuildMatrix -Raw -Encoding UTF8 | ConvertFrom-Json
$board = Resolve-BoardConfig 'f411-nucleo'
$normal = $null
$referenceReceipts = [Collections.Generic.List[string]]::new()
$completed = $false
$realInputs = [Collections.Generic.List[object]]::new()
function Require($Condition, [string]$Message) { if (!$Condition) { throw $Message } }
function Check([string]$Name, [scriptblock]$Body) {
    try { & $Body; $checks.Add([ordered]@{ name=$Name; passed=$true }); Write-Host "PASS $Name" }
    catch { $checks.Add([ordered]@{ name=$Name; passed=$false; error=$_.Exception.Message }); throw }
}
function Reject([scriptblock]$Body, [string]$Expected) {
    $caught = $false
    try { & $Body } catch {
        Require ($_.Exception.Message.Contains('APP_IMAGE_PREFLIGHT:') -and $_.Exception.Message.Contains($Expected)) "Unexpected rejection: $_"
        $caught = $true
    }
    Require $caught 'Invalid input was accepted'
}
function Fixture([string]$Name, [scriptblock]$Mutate) {
    $dir = Join-Path $run $Name
    [void][IO.Directory]::CreateDirectory($dir)
    $meta = Get-Content -LiteralPath $normal -Raw -Encoding UTF8 | ConvertFrom-Json
    Copy-Item -LiteralPath $meta.snapshot -Destination (Join-Path $dir 'CortexOS.elf')
    Copy-Item -LiteralPath (Join-Path (Split-Path $normal) 'source_hashes.json') -Destination $dir
    $meta.output_dir = $dir; $meta.snapshot = Join-Path $dir 'CortexOS.elf'
    & $Mutate $meta $dir
    $receipt = Join-Path $dir 'build_meta.json'
    $meta | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $receipt -Encoding UTF8
    return $receipt
}
function Child-Check([string]$Name, [string]$ScriptName, [string]$Arguments, [string]$Expected, [bool]$BoundaryControl=$false, [string]$Operation='serial') {
    Check $Name {
        $script = (Join-Path $root "scripts/test/$ScriptName.ps1").Replace("'", "''")
        $tokens=$null; $errors=$null
        $ast=[Management.Automation.Language.Parser]::ParseFile($script,[ref]$tokens,[ref]$errors)
        Require ($errors.Count -eq 0) 'CLI script has syntax errors'
        # Both formal scripts construct serial through New-Object. Refuse the
        # test itself if a direct .NET constructor could escape this stub.
        $direct = @($ast.FindAll({param($n)
            $n -is [Management.Automation.Language.InvokeMemberExpressionAst] -and
            $n.Extent.Text -match '(?i)SerialPort.*::new'
        },$true))
        Require ($direct.Count -eq 0 -and $ast.Extent.Text -match 'New-Object System.IO.Ports.SerialPort') 'Serial constructor is not guarded'
        $attempt=Join-Path $run "$Name.device-attempt.json"
        $guard = "`$global:OfflineDeviceAttemptPath='$($attempt.Replace("'","''"))'; function global:Stop-OfflineDevice { param(`$Operation, `$Arguments); @{operation=`$Operation;arguments=@(`$Arguments)} | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath `$global:OfflineDeviceAttemptPath -Encoding UTF8; throw 'OFFLINE_DEVICE_FORBIDDEN' }; "
        $guard += "function global:probe-rs { Stop-OfflineDevice 'probe' `$args }; function global:powershell { Stop-OfflineDevice 'flash' `$args }; function global:Start-Process { Stop-OfflineDevice 'process' `$args }; "
        $guard += "function global:New-Object { if (`$args -contains 'System.IO.Ports.SerialPort') { Stop-OfflineDevice 'serial' `$args }; Microsoft.PowerShell.Utility\New-Object @args }; "
        $code = "`$ErrorActionPreference='Stop'; `$ProgressPreference='SilentlyContinue'; [Console]::OutputEncoding=[Text.UTF8Encoding]::new(`$false); $guard & '$script' $Arguments"
        $info=[Diagnostics.ProcessStartInfo]::new()
        $info.FileName=Join-Path $PSHOME 'powershell.exe'
        $info.Arguments='-NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand ' + [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($code))
        $info.UseShellExecute=$false; $info.CreateNoWindow=$true
        $info.RedirectStandardOutput=$true; $info.RedirectStandardError=$true
        $info.EnvironmentVariables['PATH']="$env:SystemRoot/System32;$PSHOME;$(Split-Path (Get-Command git -CommandType Application).Source)"
        $info.StandardOutputEncoding=[Text.Encoding]::UTF8; $info.StandardErrorEncoding=[Text.Encoding]::UTF8
        $p=[Diagnostics.Process]::new(); $p.StartInfo=$info
        try {
            [void]$p.Start(); $stdout=$p.StandardOutput.ReadToEndAsync(); $stderr=$p.StandardError.ReadToEndAsync()
            if (!$p.WaitForExit(20000)) { $p.Kill(); $p.WaitForExit(); throw 'Offline CLI test timed out' }
            $out=$stdout.GetAwaiter().GetResult(); $err=$stderr.GetAwaiter().GetResult()
            $out | Set-Content -LiteralPath "$run/$Name.stdout.log" -Encoding UTF8
            $err | Set-Content -LiteralPath "$run/$Name.stderr.log" -Encoding UTF8
            $code | Set-Content -LiteralPath "$run/$Name.command.txt" -Encoding UTF8
            Require ($p.ExitCode -ne 0 -and ($out+$err).Contains($Expected)) "CLI did not produce expected rejection: $err"
            Require (($out+$err).Contains('OFFLINE_DEVICE_FORBIDDEN') -eq $BoundaryControl) 'Unexpected device boundary access'
            Require ((Test-Path -LiteralPath $attempt) -eq $BoundaryControl) 'Device attempt evidence differs'
            if ($BoundaryControl) {
                $attempted=Get-Content -LiteralPath $attempt -Raw -Encoding UTF8 | ConvertFrom-Json
                Require ($attempted.operation -eq $Operation) 'Wrong first device operation'
                if ($Operation -eq 'flash') {
                    $a=@($attempted.arguments)
                    $imageIndex=[Array]::IndexOf($a,'-Image')
                    Require ($imageIndex -ge 0 -and ($a -join ' ') -match 'scripts[\\/]build[\\/]flash_board\.ps1') 'Protected flash bypassed formal entry'
                    $imagePath=$a[$imageIndex+1]
                    Require ($imagePath -match '[\\/]image[\\/]CortexOS\.elf$') 'Protected flash did not select its pinned run snapshot'
                    $preflight=Get-Content -LiteralPath (Join-Path (Split-Path (Split-Path $imagePath)) 'image_preflight.json') -Raw -Encoding UTF8 | ConvertFrom-Json
                    Require ((Get-FileHash -LiteralPath $imagePath).Hash -eq $preflight.firmware_sha256) 'Selected flash bytes differ from preflight'
                }
            }
        } finally { $p.Dispose() }
    }
}
try {
    foreach ($item in $matrix) {
        $receipt=Join-Path $root ('runs/build/' + $item.directory + '/build_meta.json')
        $meta=Get-Content -LiteralPath $receipt -Raw -Encoding UTF8 | ConvertFrom-Json
        Require ($item.status -eq 'passed' -and $item.elf -eq $meta.firmware_sha256) 'Build matrix differs from receipt'
        $realInputs.Add([ordered]@{ receipt=$receipt; receipt_sha256=(Get-FileHash -LiteralPath $receipt).Hash;
            image=$meta.snapshot; image_sha256=(Get-FileHash -LiteralPath $meta.snapshot).Hash;
            source_hashes_sha256=(Get-FileHash -LiteralPath (Join-Path (Split-Path $receipt) 'source_hashes.json')).Hash })
        if ($meta.mode -eq 'protected-app' -and $meta.profile -eq 'release') { $normal=$receipt }
        if ($meta.mode -eq 'protected-reference') { $referenceReceipts.Add($receipt) }
        Check ("real-$($meta.board)-$($meta.profile)-$($meta.mode)") {
            if ($meta.mode -in @('app','protected-app','protected-reference')) {
                $s=Open-AppTestImage -BoardConfig (Resolve-BoardConfig $meta.board) -Mode $meta.mode -BuildMeta $receipt -RepoRoot $root
                try {
                    Require ($s.Provenance.status -eq 'receipt-and-elf-verified') 'Receipt was not verified'
                    Require (!$s.Provenance.runtime_image_attested -and !$s.Provenance.authenticated) 'Preflight invented attestation'
                } finally { Close-AppTestImage $s }
            } else {
                Reject { Open-AppTestImage -BoardConfig $board -Mode protected-app -BuildMeta $receipt -RepoRoot $root } 'does not match selection'
            }
        }
        if ($meta.mode -eq 'app') {
            Check ("trusted-no-receipt-$($meta.board)-$($meta.profile)") {
                $s=Open-AppTestImage -BoardConfig (Resolve-BoardConfig $meta.board) -Image $meta.snapshot -RepoRoot $root
                try { Require ($s.Provenance.status -eq 'elf-verified-no-receipt') 'Trusted explicit image compatibility failed' }
                finally { Close-AppTestImage $s }
            }
        }
    }
    Require ($null -ne $normal) 'Matrix lacks protected release image'
    Check 'trusted-capture-only-default-needs-no-local-image' {
        $s=Open-AppTestImage -BoardConfig $board -RepoRoot $root
        try { Require ($null -eq $s.Image -and $s.Provenance.status -eq 'not-verified') 'Legacy capture-only path fabricated image identity' }
        finally { Close-AppTestImage $s }
    }
    Check 'protected-missing-receipt' { Reject { Open-AppTestImage -BoardConfig $board -Mode protected-app -RepoRoot $root } 'requires -BuildMeta' }
    Check 'protected-wrong-board' { Reject { Open-AppTestImage -BoardConfig (Resolve-BoardConfig f407-c63a) -Mode protected-app -BuildMeta $normal -RepoRoot $root } 'requires f411' }
    Check 'protected-wrong-chip' { Reject { Open-AppTestImage -BoardConfig $board -Mode protected-app -BuildMeta $normal -RepoRoot $root -Chip STM32F103RC } 'Chip does not match' }
    Check 'protected-missing-file' { Reject { Open-AppTestImage -BoardConfig $board -Mode protected-app -BuildMeta (Join-Path $run 'absent.json') -RepoRoot $root } 'absent.json' }
    $mutations = [ordered]@{
        'failed-receipt' = @{ edit={param($m,$d) $m.status='failed'}; expected='not a passed' }
        'exit-receipt' = @{ edit={param($m,$d) $m.exit_code=101}; expected='not a passed' }
        'string-bool' = @{ edit={param($m,$d) $m.runnable='true'}; expected='not a passed' }
        'flash-forbidden' = @{ edit={param($m,$d) $m.flash_allowed=$false}; expected='not a passed' }
        'missing-status' = @{ edit={param($m,$d) $m.PSObject.Properties.Remove('status')}; expected='missing status' }
        'wrong-target' = @{ edit={param($m,$d) $m.target='thumbv7m-none-eabi'}; expected='does not match selection' }
        'wrong-board' = @{ edit={param($m,$d) $m.board='f103c8-bluepill'}; expected='does not match selection' }
        'wrong-profile' = @{ edit={param($m,$d) $m.profile='fake'}; expected='does not match selection' }
        'wrong-feature' = @{ edit={param($m,$d) $m.feature='board-f103c8-bluepill'}; expected='does not match selection' }
        'probe-variant' = @{ edit={param($m,$d) $m.mpu_case='core'}; expected='does not match selection' }
        'bad-hash' = @{ edit={param($m,$d) $m.firmware_sha256='0'*64}; expected='snapshot hash' }
        'malformed-hash' = @{ edit={param($m,$d) $m.firmware_sha256='x'}; expected='Invalid build receipt firmware hash' }
        'wrong-snapshot' = @{ edit={param($m,$d) $m.snapshot=Join-Path $d 'renamed.elf'}; expected='own archived' }
        'wrong-output-dir' = @{ edit={param($m,$d) $m.output_dir=Split-Path $d}; expected='own archived' }
        'bad-identity' = @{ edit={param($m,$d) $m.firmware_identity.hardware_protection_requested=$false}; expected='identity differs' }
        'missing-sources' = @{ edit={param($m,$d) Remove-Item -LiteralPath (Join-Path $d 'source_hashes.json')}; expected='source_hashes.json' }
        'empty-sources' = @{ edit={param($m,$d) '[]' | Set-Content -LiteralPath (Join-Path $d 'source_hashes.json')}; expected='Empty build source' }
        'bad-source-hash' = @{ edit={param($m,$d) '[{"path":"src/main.rs","sha256":"x"}]' | Set-Content -LiteralPath (Join-Path $d 'source_hashes.json')}; expected='Invalid or duplicate' }
        'traversal-source' = @{ edit={param($m,$d) @(@{path='../x';sha256=('0'*64)}) | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $d 'source_hashes.json')}; expected='Invalid or duplicate' }
    }
    $fixtures=@{}
    foreach ($name in $mutations.Keys) {
        $fixture=Fixture $name $mutations[$name].edit; $fixtures[$name]=$fixture
        Check $name { Reject { Open-AppTestImage -BoardConfig $board -Mode protected-app -BuildMeta $fixture -RepoRoot $root } $mutations[$name].expected }
    }
    Check 'failure-releases-read-leases' {
        $path=Join-Path (Split-Path $fixtures['bad-identity']) 'CortexOS.elf'
        $f=[IO.File]::Open($path,[IO.FileMode]::Open,[IO.FileAccess]::Write,[IO.FileShare]::None); $f.Dispose()
    }
    Check 'snapshot-copy-and-read-lease' {
        $s=Open-AppTestImage -BoardConfig $board -Mode protected-app -BuildMeta $normal -RepoRoot $root
        try {
            Save-AppTestImage -Selection $s -OutputDir (Join-Path $run 'positive-copy') -EntryScript $testScriptPath
            foreach ($path in @($s.Leases | ForEach-Object { $_.Name })) {
                $rejected=$false
                try { $f=[IO.File]::Open($path,[IO.FileMode]::Open,[IO.FileAccess]::Write,[IO.FileShare]::None); $f.Dispose() }
                catch [IO.IOException] { $rejected=$true }
                Require $rejected 'Pinned input remained writable'
            }
            Require ((Get-FileHash -LiteralPath $s.Image).Hash -eq $s.Provenance.firmware_sha256) 'Copied image differs'
            $hashBefore=(Get-FileHash -LiteralPath $s.Image).Hash
            $rejected=$false
            try { Save-AppTestImage -Selection $s -OutputDir (Join-Path $run 'positive-copy') -EntryScript $testScriptPath }
            catch { $rejected=$_.Exception.Message.Contains('Run already contains image evidence') }
            Require ($rejected -and (Get-FileHash -LiteralPath $s.Image).Hash -eq $hashBefore) 'Existing evidence was overwritten'
        } finally { Close-AppTestImage $s }
        $f=[IO.File]::Open($s.Image,[IO.FileMode]::Open,[IO.FileAccess]::Write,[IO.FileShare]::None); $f.Dispose()
    }
    $renamed=Join-Path $run 'renamed-normal.elf'
    Copy-Item -LiteralPath (Join-Path (Split-Path $normal) 'CortexOS.elf') -Destination $renamed
    Check 'byte-identical-explicit-copy' {
        $s=Open-AppTestImage -BoardConfig $board -Mode protected-app -BuildMeta $normal -Image $renamed -RepoRoot $root
        Close-AppTestImage $s
    }
    $trusted = ($matrix | Where-Object { $_.mode -eq 'app' -and $_.board -eq 'f411-nucleo' -and $_.profile -eq 'release' } | Select-Object -First 1)
    # Matrix rows are not used as mode authority; read the actual receipts above.
    Require ($null -ne $trusted) 'Matrix lacks trusted F411 release image'
    $trustedImage = Join-Path $root ('runs/build/' + $trusted.directory + '/CortexOS.elf')
    Check 'explicit-image-mismatches-receipt' { Reject { Open-AppTestImage -BoardConfig $board -Mode protected-app -BuildMeta $normal -Image $trustedImage -RepoRoot $root } 'Selected image hash' }
    $roleFixtures=@{}
    $roleImages=[ordered]@{
        app=$trustedImage
        bench=(Join-Path $root ('runs/build/' + ($matrix | Where-Object mode -eq 'bench' | Select-Object -First 1).directory + '/CortexOS.elf'))
    }
    foreach ($item in @($matrix | Where-Object mode -eq 'protected-app-timing')) {
        $roleImages["timing-$($item.profile)"]=Join-Path $root ('runs/build/' + $item.directory + '/CortexOS.elf')
    }
    foreach ($entry in @(@{name='probe';receipt=$ProbeBuildMeta;mode='mpu-probe'}, @{name='audit';receipt=$AuditBuildMeta;mode='mpu-entry-layout'})) {
        $path=(Resolve-Path -LiteralPath $entry.receipt).Path
        $m=Get-Content -LiteralPath $path -Raw -Encoding UTF8 | ConvertFrom-Json
        Require ($m.status -eq 'passed' -and $m.mode -eq $entry.mode -and (Get-FileHash -LiteralPath $m.snapshot).Hash -eq $m.firmware_sha256) 'Wrong-role input receipt is invalid'
        $realInputs.Add([ordered]@{receipt=$path;receipt_sha256=(Get-FileHash -LiteralPath $path).Hash;image=$m.snapshot;image_sha256=$m.firmware_sha256})
        $roleImages[$entry.name]=$m.snapshot
    }
    foreach ($role in $roleImages.Keys) {
        # Forge a superficially successful protected receipt around the actual
        # wrong-role bytes. Only the ELF parser should decide the real mode.
        $wrongRole=$roleImages[$role]
        $receipt=Fixture "renamed-$role" {param($m,$d)
            Copy-Item -LiteralPath $wrongRole -Destination $m.snapshot -Force
            $m.firmware_sha256=(Get-FileHash -LiteralPath $m.snapshot).Hash
        }
        $roleFixtures[$role]=$receipt
        Check "renamed-$role-rejected-by-elf" {
            Reject { Open-AppTestImage -BoardConfig $board -Mode protected-app -BuildMeta $receipt -RepoRoot $root } 'identity mode does not match'
        }
    }
    foreach ($script in @('run_app_smoke','soak_default_app')) {
        $base="-Board f411-nucleo -Port OFFLINE_FORBIDDEN -Mode protected-app"
        Child-Check "$script-missing-receipt" $script $base 'APP_IMAGE_PREFLIGHT: protected-app requires -BuildMeta'
        Child-Check "$script-failed-receipt" $script "$base -BuildMeta '$($fixtures['failed-receipt'])'" 'APP_IMAGE_PREFLIGHT: Build receipt is not a passed'
        Child-Check "$script-hash-mismatch" $script "$base -BuildMeta '$($fixtures['bad-hash'])'" 'APP_IMAGE_PREFLIGHT: Build snapshot hash'
        $negativeArgs = if ($script -eq 'run_app_smoke') { '-Flash' } else { '-NoFlash -NoReset' }
        Child-Check "$script-negative-flags" $script "$base $negativeArgs" 'APP_IMAGE_PREFLIGHT: protected-app requires -BuildMeta'
        foreach ($role in $roleFixtures.Keys) {
            Child-Check "$script-renamed-$role" $script "$base -BuildMeta '$($roleFixtures[$role])'" 'Firmware identity mode does not match'
        }
        Child-Check "$script-wrong-board" $script "-Board f407-c63a -Port OFFLINE_FORBIDDEN -Mode protected-app -BuildMeta '$normal'" 'protected-app requires f411'
        $imageArg=if($script -eq 'run_app_smoke'){'-Image'}else{'-Binary'}
        Child-Check "$script-explicit-mismatch" $script "$base -BuildMeta '$normal' $imageArg '$trustedImage'" 'Selected image hash'
        $noFlash = if ($script -eq 'run_app_smoke') { '' } else { "-NoFlash -NoReset -OutputRoot '$run/cli-soak'" }
        Child-Check "$script-positive-boundary" $script "$base -BuildMeta '$normal' $noFlash" 'OFFLINE_DEVICE_FORBIDDEN' $true
        $flashFlag=if($script -eq 'run_app_smoke'){'-Flash'}else{"-OutputRoot '$run/cli-soak-flash'"}
        Child-Check "$script-flash-boundary" $script "$base -BuildMeta '$normal' $flashFlag" 'OFFLINE_DEVICE_FORBIDDEN' $true 'flash'
        Child-Check "$script-trusted-default-boundary" $script "-Board f411-nucleo -Port OFFLINE_FORBIDDEN $noFlash" 'OFFLINE_DEVICE_FORBIDDEN' $true
        $trustedFlag=if($script -eq 'run_app_smoke'){"-Image '$trustedImage'"}else{"-Binary '$trustedImage'"}
        Child-Check "$script-trusted-explicit-boundary" $script "-Board f411-nucleo -Port OFFLINE_FORBIDDEN $noFlash $trustedFlag" 'OFFLINE_DEVICE_FORBIDDEN' $true
    }
    Child-Check 'soak-no-uncertain-replay' 'soak_default_app' "-Board f411-nucleo -Port OFFLINE_FORBIDDEN -Mode protected-app -BuildMeta '$normal' -RetryLimit 1" 'protected-app requires RetryLimit 0'
    Child-Check 'soak-no-chip-override' 'soak_default_app' "-Board f411-nucleo -Chip STM32F103RC -Port OFFLINE_FORBIDDEN -Mode protected-app -BuildMeta '$normal'" 'Chip does not match protected board profile'
    Child-Check 'full-health-no-trusted-mode' 'soak_default_app' '-Board f411-nucleo -Port OFFLINE_FORBIDDEN -FullHealth -NoFlash' 'FullHealth requires protected-app'
    Child-Check 'full-health-stat-required' 'soak_default_app' "-Board f411-nucleo -Port OFFLINE_FORBIDDEN -FullHealth -StatEvery 0 -Mode protected-app -BuildMeta '$normal'" 'STAT enabled'
    Child-Check 'full-health-minimum-duration' 'soak_default_app' "-Board f411-nucleo -Port OFFLINE_FORBIDDEN -FullHealth -DurationSec 14 -Mode protected-app -BuildMeta '$normal'" 'DurationSec at least 15'
    Child-Check 'full-health-protected-device-boundary' 'soak_default_app' "-Board f411-nucleo -Port OFFLINE_FORBIDDEN -FullHealth -StatEvery 1 -Mode protected-app -BuildMeta '$normal' -NoFlash" 'OFFLINE_DEVICE_FORBIDDEN' $true
    foreach($reference in $referenceReceipts) {
        $referenceMeta=Get-Content -Raw -Encoding UTF8 -LiteralPath $reference|ConvertFrom-Json
        $profile=$referenceMeta.profile
        Check "reference-$profile-no-receipt" {Reject {Open-AppTestImage -BoardConfig $board -Mode protected-reference -RepoRoot $root} 'requires -BuildMeta'}
        Check "reference-$profile-unsupported-platform" {Reject {Open-AppTestImage -BoardConfig (Resolve-BoardConfig f407-c63a) -Mode protected-reference -BuildMeta $reference -RepoRoot $root} 'requires f411'}
        Check "reference-$profile-wrong-chip" {Reject {Open-AppTestImage -BoardConfig $board -Mode protected-reference -BuildMeta $reference -RepoRoot $root -Chip STM32F103RC} 'Chip does not match'}
        Check "reference-$profile-not-role7" {Reject {Open-AppTestImage -BoardConfig $board -Mode protected-app -BuildMeta $reference -RepoRoot $root} 'does not match selection'}
        Check "role7-not-reference-$profile" {Reject {Open-AppTestImage -BoardConfig $board -Mode protected-reference -BuildMeta $normal -RepoRoot $root} 'does not match selection'}
        $oldNormal=$normal
        try {
            $normal=$reference
            $refFixtures=@{}
            foreach($name in $mutations.Keys) {
                $mutation=$mutations[$name]
                $fixture=Fixture "reference-$profile-$name" $mutation.edit
                $refFixtures[$name]=$fixture
                Check "reference-$profile-$name" {Reject {Open-AppTestImage -BoardConfig $board -Mode protected-reference -BuildMeta $fixture -RepoRoot $root} $mutation.expected}
            }
            foreach($role in @('role7')+@($roleImages.Keys)) {
                $wrongRole=if($role -eq 'role7'){(Get-Content -Raw -Encoding UTF8 -LiteralPath $oldNormal|ConvertFrom-Json).snapshot}else{$roleImages[$role]}
                $receipt=Fixture "reference-$profile-renamed-$role" {param($m,$d)
                    Copy-Item -LiteralPath $wrongRole -Destination $m.snapshot -Force
                    $m.firmware_sha256=(Get-FileHash -LiteralPath $m.snapshot).Hash
                }
                $refFixtures["renamed-$role"]=$receipt
                Check "reference-$profile-renamed-$role-elf-reject" {Reject {Open-AppTestImage -BoardConfig $board -Mode protected-reference -BuildMeta $receipt -RepoRoot $root} 'identity mode does not match'}
            }
            foreach($script in @('run_app_smoke','soak_default_app')) {
                $base="-Board f411-nucleo -Port OFFLINE_FORBIDDEN -Mode protected-reference"
                Child-Check "$script-reference-$profile-no-receipt" $script $base 'protected-reference requires -BuildMeta'
                Child-Check "$script-reference-$profile-failed-receipt" $script "$base -BuildMeta '$($refFixtures['failed-receipt'])'" 'not a passed'
                Child-Check "$script-reference-$profile-hash" $script "$base -BuildMeta '$($refFixtures['bad-hash'])'" 'snapshot hash'
                foreach($role in @('role7')+@($roleImages.Keys)) {
                    Child-Check "$script-reference-$profile-renamed-$role" $script "$base -BuildMeta '$($refFixtures["renamed-$role"])'" 'identity mode does not match'
                }
                $noFlash=if($script -eq 'run_app_smoke'){''}else{"-NoFlash -NoReset -OutputRoot '$run/reference-$profile-soak'"}
                Child-Check "$script-reference-$profile-serial-boundary" $script "$base -BuildMeta '$reference' $noFlash" 'OFFLINE_DEVICE_FORBIDDEN' $true
                $flashFlag=if($script -eq 'run_app_smoke'){'-Flash'}else{"-OutputRoot '$run/reference-$profile-flash'"}
                Child-Check "$script-reference-$profile-flash-boundary" $script "$base -BuildMeta '$reference' $flashFlag" 'OFFLINE_DEVICE_FORBIDDEN' $true 'flash'
            }
            Child-Check "reference-$profile-no-retry" 'soak_default_app' "-Board f411-nucleo -Port OFFLINE_FORBIDDEN -Mode protected-reference -BuildMeta '$reference' -RetryLimit 1" 'protected-reference requires RetryLimit 0'
            Child-Check "reference-$profile-no-stat" 'soak_default_app' "-Board f411-nucleo -Port OFFLINE_FORBIDDEN -Mode protected-reference -BuildMeta '$reference' -FullHealth -StatEvery 0" 'STAT enabled'
            Child-Check "reference-$profile-short-health" 'soak_default_app' "-Board f411-nucleo -Port OFFLINE_FORBIDDEN -Mode protected-reference -BuildMeta '$reference' -FullHealth -DurationSec 14" 'DurationSec at least 15'
            Child-Check "reference-$profile-full-health-boundary" 'soak_default_app' "-Board f411-nucleo -Port OFFLINE_FORBIDDEN -Mode protected-reference -BuildMeta '$reference' -FullHealth -StatEvery 1 -NoFlash -OutputRoot '$run/reference-$profile-health'" 'OFFLINE_DEVICE_FORBIDDEN' $true
        } finally {$normal=$oldNormal}
    }
    $completed=$true
} finally {
    $inputs=@('scripts/lib/app_test_image.ps1','scripts/lib/board_profiles.ps1','scripts/lib/firmware_identity.ps1',
        'scripts/lib/app_serial.ps1','scripts/lib/app_framing.ps1','scripts/lib/app_health.ps1','scripts/lib/bridge_protocol.ps1','scripts/config/board_profiles.json','scripts/build/flash_board.ps1','scripts/test/run_app_smoke.ps1','scripts/test/soak_default_app.ps1','scripts/test/run_app_image_tests.ps1')
    $hashes=@(foreach($path in $inputs){
        $source=Join-Path $root $path; $dest=Join-Path $run ('source/'+$path)
        [void][IO.Directory]::CreateDirectory((Split-Path $dest)); Copy-Item -LiteralPath $source -Destination $dest
        [ordered]@{path=$path;sha256=(Get-FileHash -LiteralPath $source).Hash}
    })
    $hashes | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath "$run/source_hashes.json" -Encoding UTF8
    $realInputs | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath "$run/real_inputs.json" -Encoding UTF8
    [ordered]@{ checks=@($checks); passed=@($checks|Where-Object passed).Count; failed=@($checks|Where-Object {!$_.passed}).Count;
        completed=$completed; hardware_access=$false; protocol_executed=$false; isolation_verified=$false; build_matrix=(Resolve-Path -LiteralPath $BuildMatrix).Path;
        build_matrix_sha256=(Get-FileHash -LiteralPath $BuildMatrix).Hash
    } | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath "$run/result.json" -Encoding UTF8
    Write-Host "Artifacts: $run"
}
