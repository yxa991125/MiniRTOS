# Offline command-forwarding fixture: no Python, probe or device is invoked.
if (!$env:CORTEXOS_OFFLINE_ARGS_OUT) { throw 'Explicit offline output required' }
@($args) | ConvertTo-Json -Depth 3 | Set-Content -LiteralPath $env:CORTEXOS_OFFLINE_ARGS_OUT -Encoding UTF8
$global:LASTEXITCODE = 0
