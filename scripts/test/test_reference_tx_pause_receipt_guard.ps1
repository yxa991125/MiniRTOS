param([Parameter(Mandatory=$true)][string]$ResultPath)
$ErrorActionPreference='Stop'
$root=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../..')).Path
$source=Join-Path $root 'scripts/test/soak_default_app.ps1'
$tokens=$null;$errors=$null
$ast=[Management.Automation.Language.Parser]::ParseFile($source,[ref]$tokens,[ref]$errors)
if($errors.Count){throw 'Invalid complete soak script AST'}
$message='APP_PRESSURE_CONFIG: DebugTxPause requires the current explicitly bound Debug receipt'
$guards=@($ast.FindAll({param($node)
    $node -is [Management.Automation.Language.IfStatementAst] -and $node.Extent.Text.Contains($message)
},$true))
if($guards.Count -ne 1){throw 'Unique DebugTxPause image guard required'}
$images=@('D9A7E8AF1ECE61F555891CB754C600B34269CC034A1D4AFD7A6D58B6311599C9',
    'B50F1EC84D423393E7B044D9832380C8B8B16FB82F412CBDB35BDC7C7E088FD7',
    '86B32458DFAA5D0CB92004072D02A98FFA2A967C9B8419EA81506F3403F5FF4B',
    '033EAEDDF78CF0F3C78C6DF137E6C45EB022CC506D11FE338B8A02A3F46AF880')
$actual=@($guards[0].FindAll({param($node)
    $node -is [Management.Automation.Language.StringConstantExpressionAst] -and $node.Value -cmatch '^[0-9A-F]{64}$'
},$true) | ForEach-Object Value | Sort-Object -Unique)
if(($actual -join ',') -cne (($images | Sort-Object) -join ',')){throw 'Guard fixture does not cover the exact allowlist'}
$guard=[ScriptBlock]::Create($guards[0].Extent.Text)
$cases=@()
foreach($profile in @('debug','release')){
    foreach($digest in @($images+@('0'*64))){
        foreach($enabled in @($false,$true)){
            $DebugTxPause=$enabled
            $imageSelection=[pscustomobject]@{Provenance=[pscustomobject]@{profile=$profile;firmware_sha256=$digest}}
            $expected=(!$enabled)-or($profile -ceq 'debug' -and $digest -cne ('0'*64))
            $accepted=$true
            try{& $guard}catch{
                if($_.Exception.Message -cne $message){throw}
                $accepted=$false
            }
            if($accepted -ne $expected){throw "Wrong TX pause guard result: $profile/$digest/$enabled"}
            $cases+=@{profile=$profile;elf_sha256=$digest;enabled=$enabled;accepted=$accepted}
        }
    }
}
$path=[IO.Path]::GetFullPath($ResultPath)
if(!$path.StartsWith((Join-Path $root 'runs/'),[StringComparison]::OrdinalIgnoreCase)-or(Test-Path -LiteralPath $path)){throw 'New result under runs required'}
$record=@{passed=$true;combinations=$cases.Count;cases=$cases;complete_script_parsed=$true;
    only_guard_executed=$true;hardware_access=$false;
    source_sha256=(Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash;
    script_sha256=(Get-FileHash -LiteralPath $PSCommandPath -Algorithm SHA256).Hash}
[IO.File]::WriteAllText($path,($record | ConvertTo-Json -Depth 6),(New-Object Text.UTF8Encoding($false)))
Write-Output "TX_PAUSE_GUARD_OFFLINE_PASS=$($cases.Count)"
