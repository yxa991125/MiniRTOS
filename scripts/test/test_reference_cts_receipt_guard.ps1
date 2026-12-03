param([Parameter(Mandatory=$true)][string]$ResultPath)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../..')).Path
$source = Join-Path $root 'scripts/test/soak_default_app.ps1'
$tokens = $null
$errors = $null
$ast = [Management.Automation.Language.Parser]::ParseFile($source, [ref]$tokens, [ref]$errors)
if ($errors.Count -ne 0) { throw 'Invalid complete soak script AST' }
$guards = @($ast.FindAll({param($node)
    $node -is [Management.Automation.Language.IfStatementAst] -and
    $node.Extent.Text.Contains('CtsLogSaturation requires an exact bound ordinary Release receipt')
}, $true))
if ($guards.Count -ne 1) { throw 'Unique CTS image guard required' }
$guard = [ScriptBlock]::Create($guards[0].Extent.Text)
$images = @(
    '43E00BF47343C68BD7D28A03CD3D5F05D4FCEF720B29F7790AE436EFF36E4159',
    'B8F1AF5877A9A28554DBFCB6973834365ADE260EED28AD10E5696B803EE6AE69',
    'D45996856220F592C9F8D5F23347A55F25679712F56C5CBB3EED9F4256621303',
    ('0' * 64))
$cases = @()
foreach ($profile in @('debug', 'release')) {
    foreach ($digest in $images) {
        foreach ($enabled in @($false, $true)) {
            $CtsLogSaturation = $enabled
            $imageSelection = [pscustomobject]@{Provenance=[pscustomobject]@{profile=$profile; firmware_sha256=$digest}}
            $expected = (!$enabled) -or ($profile -ceq 'release' -and $digest -cne ('0' * 64))
            $accepted = $true
            try { & $guard } catch {
                if ($_.Exception.Message -cne 'APP_PRESSURE_CONFIG: CtsLogSaturation requires an exact bound ordinary Release receipt') { throw }
                $accepted = $false
            }
            if ($accepted -ne $expected) { throw "Wrong CTS guard result: $profile/$digest/$enabled" }
            $cases += [pscustomobject]@{profile=$profile; elf_sha256=$digest; cts=$enabled; accepted=$accepted}
        }
    }
}
$path = [IO.Path]::GetFullPath($ResultPath)
if (!$path.StartsWith((Join-Path $root 'runs/'), [StringComparison]::OrdinalIgnoreCase) -or (Test-Path -LiteralPath $path)) {
    throw 'Exclusive result path under runs required'
}
$record = [pscustomobject]@{passed=$true; combinations=$cases.Count; cases=$cases;
    source_sha256=(Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash;
    script_sha256=(Get-FileHash -LiteralPath $PSCommandPath -Algorithm SHA256).Hash;
    complete_script_parsed=$true; only_guard_executed=$true; hardware_access=$false}
[IO.File]::WriteAllText($path, ($record | ConvertTo-Json -Depth 6), (New-Object Text.UTF8Encoding($false)))
Write-Output ("CTS_GUARD_OFFLINE_PASS={0}" -f $cases.Count)
