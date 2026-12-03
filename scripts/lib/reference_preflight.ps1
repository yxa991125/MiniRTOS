function Test-ReferencePreflightOutput([string]$Text) {
    $names = @('last-image-overlap','last-image-priority','changed-identities','last-channel','last-rpc','missing-uart','health-members','missing-watchdog')
    $rows = @([regex]::Matches($Text, '(?m)^REFERENCE_PREFLIGHT case=([0-7]) name=([a-z-]+) rejected=true arena_words=14336 live=1 ready=0 services=0 waits=0 copies_zero=true claimed=0 starts=0 traces=0 tick=0 masks_restored=true valid=true\s*$'))
    $commit = @([regex]::Matches($Text, '(?m)^REFERENCE_PREFLIGHT_COMMIT rejected=8 images=4 services=true ids=1,2,3,4 claimed=1 starts=1 valid=true\s*$'))
    if ($rows.Count -ne 8 -or $commit.Count -ne 1 -or @([regex]::Matches($Text, '(?m)^REFERENCE_PREFLIGHT(?:\s|_)')).Count -ne 9) { return $false }
    foreach ($index in 0..7) {
        if ([int]$rows[$index].Groups[1].Value -ne $index -or $rows[$index].Groups[2].Value -cne $names[$index]) { return $false }
    }
    return $commit[0].Index -gt $rows[7].Index
}
