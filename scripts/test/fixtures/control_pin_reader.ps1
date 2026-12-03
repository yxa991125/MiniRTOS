# Host model only. The containing test result always records zero device access.
$output=$args[[Array]::IndexOf($args,'--output')+1]
$stage=$args[[Array]::IndexOf($args,'--stage')+1]
$pausedFlash=('--paused-flash' -in $args) -and $stage.StartsWith('flash-')
if(!$env:CORTEXOS_CONTROL_MODEL_ROOT -or !$output.StartsWith($env:CORTEXOS_CONTROL_MODEL_ROOT)) {throw 'Explicit host model output required'}
New-Item -ItemType Directory -Path $output -Force | Out-Null
@($args) | ConvertTo-Json -Depth 3 | Set-Content -LiteralPath (Join-Path $output 'model-argv.json') -Encoding UTF8
if($stage -ceq $env:CORTEXOS_CONTROL_MODEL_FAIL) {$global:LASTEXITCODE=1; return}
$observation=if($stage.StartsWith('flash-')) {
    @{flash_readback_verified=$true;compared_bytes=124160;firmware_sha256='D45996856220F592C9F8D5F23347A55F25679712F56C5CBB3EED9F4256621303';
        debug_state_restored=$true;flash_readback_mode='existing-paused-readback-v1'}
} else {@{digital_pad_observed=$true;stage=$stage}}
if($stage -ceq $env:CORTEXOS_CONTROL_MODEL_NO_RESTORE){$observation.debug_state_restored=$false}
@{status='observed';stage=$stage;observation=$observation;hardware_access=$true;
    process_tree_unknown=$false;halt_requested=$pausedFlash;reset_requested=$false;flash_written=$false;
    synthetic_host_model=$true} | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $output 'result.json') -Encoding UTF8
$global:LASTEXITCODE=0
