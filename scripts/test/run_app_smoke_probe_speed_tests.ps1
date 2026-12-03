$ErrorActionPreference='Stop'
$root=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$path=Join-Path $root 'scripts/test/run_app_smoke.ps1'
$tokens=$null
$errors=$null
$ast=[Management.Automation.Language.Parser]::ParseFile($path,[ref]$tokens,[ref]$errors)
if($errors.Count){throw 'Smoke parse failed'}
$assignment=@($ast.FindAll({param($n)
    $n -is [Management.Automation.Language.AssignmentStatementAst] -and
    $n.Left.Extent.Text -eq '$resetArgs' -and $n.Operator -eq 'Equals'
},$true))
if($assignment.Count -ne 1){throw 'Expected unique reset argument initializer'}
$speed=@($ast.FindAll({param($n)
    $n -is [Management.Automation.Language.IfStatementAst] -and
    $n.Clauses[0].Item1.Extent.Text -eq '$ProbeSpeed -gt 0'
},$true))
if($speed.Count -ne 1){throw 'Expected unique optional speed clause'}
# Execute only the parsed argument constructors, not the serial or probe operations.
$construct=[scriptblock]::Create($assignment[0].Extent.Text+"`n"+$speed[0].Extent.Text+"`nreturn `$resetArgs")
$boardConfig=[pscustomobject]@{chip='STM32F411RETx';probe_protocol='swd'}
foreach($ProbeSpeed in @(0,100,1800,50000)) {
    $actual=@(& $construct)
    $expected=@('reset','--chip','STM32F411RETx','--protocol','swd')
    if($ProbeSpeed -gt 0){$expected+=@('--speed',$ProbeSpeed)}
    if(($actual -join '|') -ne ($expected -join '|')){throw "Wrong reset arguments for $ProbeSpeed"}
}
$param=@($ast.ParamBlock.Parameters | Where-Object {$_.Name.VariablePath.UserPath -eq 'ProbeSpeed'})[0]
$range=@($param.Attributes | Where-Object {$_.TypeName.FullName -eq 'ValidateRange'})
if($range.Count -ne 1 -or ($range[0].PositionalArguments.Extent.Text -join ',') -ne '0,50000') {
    throw 'ProbeSpeed range changed'
}
'PASS: four reset-speed argument cases and parameter range; no hardware access'
