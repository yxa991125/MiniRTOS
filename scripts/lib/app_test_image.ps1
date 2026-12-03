. (Join-Path $PSScriptRoot 'firmware_identity.ps1')

function Close-AppTestImage {
    param($Selection)
    if ($null -ne $Selection) {
        foreach ($lease in $Selection.Leases) { $lease.Dispose() }
        $Selection.Leases.Clear()
    }
}

function Open-AppTestImage {
    param(
        [Parameter(Mandatory=$true)]$BoardConfig,
        [ValidateSet('app','protected-app','protected-reference','protected-reference-rx-latency','protected-reference-timing')][string]$Mode = 'app',
        [string]$BuildMeta,
        [string]$Image,
        [Parameter(Mandatory=$true)][string]$RepoRoot,
        [bool]$WillFlash = $false,
        [string]$Chip
    )

    $leases = [Collections.Generic.List[IDisposable]]::new()
    $selection = [pscustomobject]@{
        Leases = $leases
        Image = $null
        Receipt = $null
        Sources = $null
        RepoRoot = $RepoRoot
        Provenance = [ordered]@{
            schema = 1; mode = $Mode.ToLowerInvariant(); board = $BoardConfig.name
            status = 'not-verified'; image = $null; firmware_sha256 = $null
            firmware_identity = $null; build_meta = $null; build_meta_sha256 = $null
            source_hashes = $null; source_hashes_sha256 = $null; profile = $null
            source_contents_verified = $false; authenticated = $false
            runtime_image_attested = $false; isolation_verified = $false
            resource_budget_verified = $false; timing_verified = $false
        }
    }
    function Lock-Input([string]$Path) {
        $resolved = (Resolve-Path -LiteralPath $Path -ErrorAction Stop).Path
        $lease = [IO.File]::Open($resolved, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
        $leases.Add($lease)
        return $resolved
    }
    try {
        if ($Mode -in @('protected-app','protected-reference','protected-reference-rx-latency','protected-reference-timing')) {
            if ($BoardConfig.name -ne 'f411-nucleo') { throw "$Mode requires f411-nucleo" }
            if (!$BuildMeta) { throw "$Mode requires -BuildMeta; no mutable target fallback" }
            if ($Chip -and $Chip -ne $BoardConfig.chip) { throw 'Chip does not match protected board profile' }
        }
        if ($BuildMeta) {
            $selection.Receipt = Lock-Input $BuildMeta
            $meta = Get-Content -LiteralPath $selection.Receipt -Raw -Encoding UTF8 | ConvertFrom-Json
            foreach ($field in @('board','feature','target','chip','profile','mode','status','runnable',
                'flash_allowed','exit_code','snapshot','output_dir','firmware_sha256','firmware_identity','mpu_case')) {
                if ($null -eq $meta -or $meta.PSObject.Properties.Name -notcontains $field) {
                    throw "Build receipt is missing $field"
                }
            }
            if ($meta.status -cne 'passed' -or $meta.exit_code -isnot [int] -or $meta.exit_code -ne 0 -or
                $meta.runnable -isnot [bool] -or !$meta.runnable -or
                $meta.flash_allowed -isnot [bool] -or !$meta.flash_allowed) { throw 'Build receipt is not a passed runnable build' }
            if ($meta.board -ne $BoardConfig.name -or $meta.feature -ne $BoardConfig.feature -or
                $meta.target -ne $BoardConfig.target -or $meta.chip -ne $BoardConfig.chip -or
                $meta.mode -ne $Mode -or @('debug','release') -notcontains $meta.profile -or
                $null -ne $meta.mpu_case) { throw 'Build receipt board/target/profile/mode does not match selection' }
            if ($meta.firmware_sha256 -isnot [string] -or $meta.firmware_sha256 -notmatch '^[0-9a-fA-F]{64}$') {
                throw 'Invalid build receipt firmware hash'
            }
            $receiptDir = Split-Path -Parent $selection.Receipt
            if ([IO.Path]::GetFullPath($meta.output_dir) -ne $receiptDir -or
                [IO.Path]::GetFullPath($meta.snapshot) -ne (Join-Path $receiptDir 'CortexOS.elf')) {
                throw 'Build receipt must select its own archived CortexOS.elf snapshot'
            }
            $snapshot = Lock-Input $meta.snapshot
            if ((Get-FileHash -LiteralPath $snapshot -Algorithm SHA256).Hash -ne $meta.firmware_sha256) {
                throw 'Build snapshot hash does not match receipt'
            }
            $selection.Sources = Lock-Input (Join-Path $receiptDir 'source_hashes.json')
            $sources = Get-Content -LiteralPath $selection.Sources -Raw -Encoding UTF8 | ConvertFrom-Json
            if ($null -eq $sources -or @($sources).Count -eq 0) { throw 'Empty build source manifest' }
            $paths = @{}
            foreach ($source in $sources) {
                if ($null -eq $source -or $source.PSObject.Properties.Name -notcontains 'path' -or
                    $source.PSObject.Properties.Name -notcontains 'sha256' -or
                    $source.path -isnot [string] -or [string]::IsNullOrWhiteSpace($source.path) -or
                    [IO.Path]::IsPathRooted($source.path) -or $source.path -match '(^|[\\/])\.\.([\\/]|$)' -or
                    $source.sha256 -isnot [string] -or $source.sha256 -notmatch '^[0-9a-fA-F]{64}$' -or
                    $paths.ContainsKey($source.path)) { throw 'Invalid or duplicate build source manifest entry' }
                $paths[$source.path] = $true
            }
            $selection.Image = if ($Image) { Lock-Input $Image } else { $snapshot }
            if ((Get-FileHash -LiteralPath $selection.Image -Algorithm SHA256).Hash -ne $meta.firmware_sha256) {
                throw 'Selected image hash does not match build receipt'
            }
            $selection.Provenance.build_meta = $selection.Receipt
            $selection.Provenance.build_meta_sha256 = (Get-FileHash -LiteralPath $selection.Receipt -Algorithm SHA256).Hash
            $selection.Provenance.source_hashes = $selection.Sources
            $selection.Provenance.source_hashes_sha256 = (Get-FileHash -LiteralPath $selection.Sources -Algorithm SHA256).Hash
            $selection.Provenance.profile = $meta.profile
        } elseif ($Image -or $WillFlash) {
            $path = if ($Image) { $Image } else { Join-Path $RepoRoot ("target/{0}/release/CortexOS" -f $BoardConfig.target) }
            $selection.Image = Lock-Input $path
        }
        if ($selection.Image) {
            $identity = Read-FirmwareIdentity -Image $selection.Image
            if ($null -eq $identity) { throw 'APP test image requires embedded firmware identity' }
            # This parser enforces the numeric role, variant and flags, not the file name.
            Assert-FirmwareIdentity -Identity $identity -Board $BoardConfig.name -Mode $Mode -ForFlash
            if ($BuildMeta) {
                foreach ($field in $identity.PSObject.Properties.Name) {
                    if ($null -eq $meta.firmware_identity -or $meta.firmware_identity.PSObject.Properties.Name -notcontains $field -or
                        (ConvertTo-Json -InputObject $meta.firmware_identity.$field -Compress) -cne
                        (ConvertTo-Json -InputObject $identity.$field -Compress)) { throw "Receipt embedded identity differs: $field" }
                }
            }
            $selection.Provenance.image = $selection.Image
            $selection.Provenance.firmware_sha256 = (Get-FileHash -LiteralPath $selection.Image -Algorithm SHA256).Hash
            $selection.Provenance.firmware_identity = $identity
            $selection.Provenance.status = if ($BuildMeta) { 'receipt-and-elf-verified' } else { 'elf-verified-no-receipt' }
        }
        return $selection
    } catch {
        Close-AppTestImage $selection
        throw "APP_IMAGE_PREFLIGHT: $($_.Exception.Message)"
    }
}

function Save-AppTestImage {
    param([Parameter(Mandatory=$true)]$Selection, [Parameter(Mandatory=$true)][string]$OutputDir,
        [Parameter(Mandatory=$true)][string]$EntryScript,[string[]]$AdditionalSources=@())
    if (Test-Path -LiteralPath (Join-Path $OutputDir 'image_preflight.json')) {
        throw 'APP_IMAGE_PREFLIGHT: Run already contains image evidence; choose a new run directory'
    }
    $evidence = Join-Path $OutputDir 'image'
    [void][IO.Directory]::CreateDirectory($evidence)
    if ($Selection.Receipt) {
        # CreateNew refuses to overwrite any earlier run's evidence.
        foreach ($item in @(
            @{ source = $Selection.Receipt; name = 'build_meta.json'; hash = $Selection.Provenance.build_meta_sha256 },
            @{ source = $Selection.Sources; name = 'source_hashes.json'; hash = $Selection.Provenance.source_hashes_sha256 },
            @{ source = $Selection.Image; name = 'CortexOS.elf'; hash = $Selection.Provenance.firmware_sha256 }
        )) {
            $destination = Join-Path $evidence $item.name
            $inputStream = $null; $outputStream = $null
            try {
                $inputStream = [IO.File]::OpenRead($item.source)
                $outputStream = [IO.File]::Open($destination, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
                $inputStream.CopyTo($outputStream)
            } finally {
                if ($inputStream) { $inputStream.Dispose() }
                if ($outputStream) { $outputStream.Dispose() }
            }
            $lease = [IO.File]::Open($destination, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
            $Selection.Leases.Add($lease)
            if ((Get-FileHash -LiteralPath $destination -Algorithm SHA256).Hash -ne $item.hash) {
                throw 'APP_IMAGE_PREFLIGHT: Archived evidence copy hash differs'
            }
        }
        $Selection.Image = Join-Path $evidence 'CortexOS.elf'
    }
    $Selection.Provenance['execution_image'] = $Selection.Image
    $sources = @($EntryScript) + $AdditionalSources + @('scripts/lib/app_test_image.ps1','scripts/lib/firmware_identity.ps1',
        'scripts/lib/board_profiles.ps1','scripts/config/board_profiles.json','scripts/build/flash_board.ps1' |
        ForEach-Object { Join-Path $Selection.RepoRoot $_ })
    $hashes = @(foreach ($source in $sources) {
        $path = (Resolve-Path -LiteralPath $source).Path
        $relative = $path.Substring($Selection.RepoRoot.Length + 1)
        $destination = Join-Path $OutputDir ('tool-source/' + $relative)
        [void][IO.Directory]::CreateDirectory((Split-Path $destination))
        Copy-Item -LiteralPath $path -Destination $destination
        $hash = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash
        if ((Get-FileHash -LiteralPath $destination -Algorithm SHA256).Hash -ne $hash) { throw 'Tool source changed while copying' }
        [ordered]@{ path=$relative; sha256=$hash }
    })
    $hashes | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $OutputDir 'tool-source-hashes.json') -Encoding UTF8
    $Selection.Provenance | ConvertTo-Json -Depth 8 |
        Set-Content -LiteralPath (Join-Path $OutputDir 'image_preflight.json') -Encoding UTF8
}
