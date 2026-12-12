#Requires -Version 7.5
# Export the complete open comparison. Refuse a single-pass or drifting report.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Comparison,
    [Parameter(Mandatory)][string]$Output
)
$ErrorActionPreference = 'Stop'
$report = Get-Content -LiteralPath $Comparison -Raw -Encoding utf8 |
    ConvertFrom-Json -AsHashtable -DateKind String
if ($report.k -ne 5 -or ($report.splits -join ',') -cne 'dev,seen' -or
    $report.runs.Count -ne 6) {
    throw 'Expected the open, six-run diagnostic from compare-dev.ps1.'
}
$out = foreach ($mode in 'literal','hybrid','semantic') {
    $first = $report.runs["$mode/first_pass"].cases
    $repeat = $report.runs["$mode/repeat_pass"].cases
    if (!$first.Count -or $first.Count -ne $repeat.Count) { throw "Incomplete $mode" }
    $seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    for ($i = 0; $i -lt $first.Count; $i++) {
        $case = $first[$i]
        if (!$case.id -or !$seen.Add($case.id) -or $case.split -cnotin 'dev','seen') {
            throw "Unexpected case in $mode"
        }
        $a = ConvertTo-Json -InputObject $case -Depth 32 -Compress
        $b = ConvertTo-Json -InputObject $repeat[$i] -Depth 32 -Compress
        if ($a -cne $b) { throw "Result changed in $mode on repeat for $($case.id)" }
        $row = [ordered]@{
            mode=$mode; split=$case.split; gate=$case.gate; question=$case.id
            category=$case.category; expected=($case.relevant.psbase.Keys -join '|')
        }
        foreach ($arm in 'miniLM','e5') {
            $r = $case[$arm]
            $row["$arm-status"] = $r.status
            $row["$arm-candidates"] = $r.candidates.ids -join '|'
            $row["$arm-evidence"] = $r.evidence.ids -join '|'
            $row["$arm-evidence-extras"] = $r.evidence.extraIds -join '|'
        }
        $row.gains = $case.gains -join '|'
        $row.losses = $case.losses -join '|'
        [pscustomobject]$row
    }
}
$out | Export-Csv -LiteralPath $Output -NoTypeInformation -NoClobber -Encoding utf8 -UseQuotes AsNeeded
