#Requires -Version 7.5
# Independent diagnostic. The native same-model baseline gate stays unchanged.
# pwsh -File ./compare-dev.ps1 -MiniLM <report> -E5 <report> -Output <new.json>
# Default inputs must both be dev. -OpenRegression requires exactly dev,seen.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$MiniLM,
    [Parameter(Mandatory)][string]$E5,
    [Parameter(Mandatory)][string]$Output,
    [switch]$OpenRegression
)
$ErrorActionPreference = 'Stop'
$splits = @('dev')
if ($OpenRegression) { $splits += 'seen' }
$modes = @('literal', 'hybrid', 'semantic')
$passes = @('first_pass', 'repeat_pass')
$fields = @('recall', 'precision', 'reciprocalRank', 'ndcg', 'allEvidence')

function Assert-EqualJson($Left, $Right, $Context) {
    $a = [System.Text.Json.Nodes.JsonNode]::Parse((ConvertTo-Json -InputObject $Left -Depth 32 -Compress))
    $b = [System.Text.Json.Nodes.JsonNode]::Parse((ConvertTo-Json -InputObject $Right -Depth 32 -Compress))
    if (![System.Text.Json.Nodes.JsonNode]::DeepEquals($a, $b)) { throw "Mismatch in $Context" }
}

function Read-TrialReport($Path, $Model, $Cases) {
    $r = Get-Content -LiteralPath $Path -Raw -Encoding utf8 | ConvertFrom-Json -AsHashtable -DateKind String
    $config = $r.configuration
    Assert-EqualJson $config.splits $splits 'splits (dev only, or explicit dev,seen regression)'
    Assert-EqualJson $config.requestedModes $modes 'modes'
    Assert-EqualJson $config.passes $passes 'passes'
    if ($r.summaries.Where({ $_.dimension -ceq 'split' -and $_.label -cnotin $splits }).Count) {
        throw 'Disallowed split in summaries'
    }
    $lane = $r.lanes.learnedRetrieval
    if ($r.reportVersion -ne 1 -or $config.k -ne 5 -or !$r.suite -or !$r.corpus -or
        $lane.status -cne 'completed' -or $lane.model -cne $Model -or !$lane.profile -or !$lane.revision -or
        !$config.modelAssets.ready -or $config.modelAssets.model -cne $Model -or
        $config.modelAssets.profile -cne $lane.profile -or $config.modelAssets.revision -cne $lane.revision) {
        throw "Expected a complete native k=5 report for $Model"
    }
    $index = @{}
    foreach ($row in $r.results) {
        if ($row.split -cnotin $splits) { throw 'Disallowed split in observations' }
        if ($row.lane -ceq 'graph_contract') { continue }
        if ($row.lane -cne 'v1_retrieval' -or $row.mode -cnotin $modes -or $row.pass -cnotin $passes -or
            !$row.id -or !$row.category -or !$row.request.operation -or $null -eq $row.expected.relevant -or
            $row.status -cnotin @('passed','failed','error') -or $row.hardFailure -isnot [bool]) {
            throw "Invalid observation $($row.id)"
        }
        $key = "$($row.mode)/$($row.pass)"
        if ($row.request.operation -ceq 'search' -and $null -eq $row.error -and !$row.hardFailure -and
            ($row.search.effectiveMode -cne $row.mode -or ($row.mode -cne 'literal' -and
            ($row.search.model -cne $Model -or !$row.search.semanticUsed)))) {
            throw "Unexpected model or fallback for $key/$($row.id)"
        }
        if (!$index.ContainsKey($key)) { $index[$key] = [Collections.Generic.Dictionary[string,object]]::new([StringComparer]::Ordinal) }
        if (!$index[$key].TryAdd($row.id, $row)) { throw "Duplicate $key/$($row.id)" }
        # Normalize object key order without weakening case-sensitive source IDs.
        $identity = @($row.split, $row.scenario, $row.category, $row.language, $row.gate, $row.request, $row.expected)
        if ($Cases.ContainsKey($row.id)) {
            Assert-EqualJson $Cases[$row.id] $identity "request or judgments for $($row.id)"
        } elseif ($Model -ceq 'sentence-transformers/all-MiniLM-L6-v2') {
            $Cases.Add($row.id, $identity)
        } else { throw "Unknown query ID $($row.id)" }
    }
    foreach ($mode in $modes) {
        foreach ($pass in $passes) {
            $key = "$mode/$pass"
            $summary = @($r.summaries.Where({ $_.lane -ceq 'v1_retrieval' -and $_.mode -ceq $mode -and
                $_.pass -ceq $pass -and $_.dimension -ceq 'split' -and $_.label -cin $splits }))
            if (!$Cases.Count -or $index[$key].Count -ne $Cases.Count -or $summary.Count -ne $splits.Count) {
                throw "Incomplete observations for $key"
            }
            foreach ($split in $splits) {
                $part = @($summary.Where({ $_.label -ceq $split }))
                $count = @($index[$key].Values.Where({ $_.split -ceq $split })).Count
                if (!$count -or $part.Count -ne 1 -or $part[0].attempted -ne $count) { throw "Incomplete $key/$split" }
            }
        }
    }
    $hashes = $r.provenance.compiledInputSha256
    $fixtures = [ordered]@{ suite=$r.suite; version=$r.suiteVersion; corpus=$r.corpus }
    foreach ($name in 'cases','corpus','fixture','dataset_validator','metrics','capture_cases','capture_challenge') {
        if ($hashes[$name] -cnotmatch '^[a-f0-9]{64}$') { throw "Missing hash $name" }
        $fixtures["$($name)Sha256"] = $hashes[$name]
    }
    return @{
        index=$index; fixtures=$fixtures
        input=[ordered]@{ reportSha256=(Get-FileHash -LiteralPath $Path).Hash
            executableSha256=$r.provenance.executableSha256; learnedRetrieval=$lane; nativeGates=$r.gates }
    }
}

# Retain exact ordered aliases and the native score. A duplicate consumes a
# slot and earns no second credit. Denials and errors must never count as empty.
function Get-Page($Row, $Stage) {
    if ($Row.request.operation -cne 'search' -or $null -ne $Row.error) { return $null }
    if ($Stage -eq 'evidence') {
        if ($Row.mode -cne 'hybrid') { return $null }
        $ids = $Row.search.answerEvidence.ids
        $rank = $Row.evidenceRanking
    } else {
        $ids = $Row.actual
        $rank = $Row.ranking
    }
    $gold = $Row.expected.relevant
    if (!$Row.hardFailure) {
        if ($ids -isnot [array] -or $ids.Count -gt 5 -or (($gold.psbase.Count -gt 0) -ne ($null -ne $rank))) {
            throw "Invalid $Stage result for $($Row.id)"
        }
        if ($null -ne $rank) {
            foreach ($name in $fields) {
                if ($null -eq $rank[$name] -or [double]$rank[$name] -lt 0 -or [double]$rank[$name] -gt 1) {
                    throw "Invalid $Stage $name for $($Row.id)"
                }
            }
        }
        if ($Stage -eq 'evidence') {
            $selected = @(for ($i=0; $i -lt $Row.actual.Count; $i++) {
                if ($null -eq $Row.observation[$i].leadOnly) { $Row.actual[$i] }
            })
            Assert-EqualJson $ids $selected "screened IDs for $($Row.id)"
        }
    }
    $matched = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    $extra = @(foreach ($id in $ids) {
        if (!$gold.Contains($id) -or !$matched.Add($id)) { $id }
    })
    return [ordered]@{
        ids=$ids; matchedIds=@($matched); missingIds=@($gold.psbase.Keys | Where-Object { !$matched.Contains($_) })
        extraIds=$extra; ranking=$rank
    }
}

function Get-Observation($Row) {
    return [ordered]@{
        status=$Row.status; hardFailure=$Row.hardFailure; error=$Row.error; failures=$Row.failures
        actual=$Row.actual; revisions=$Row.revisions; abstainedAt=$Row.search.answerEvidence.abstainedAt
        candidates=(Get-Page $Row 'candidates'); evidence=(Get-Page $Row 'evidence')
    }
}

function Compare-Observation($Before, $After) {
    $a = Get-Observation $Before
    $b = Get-Observation $After
    $delta = [ordered]@{
        passed=[int]($b.status -eq 'passed') - [int]($a.status -eq 'passed')
        hardFailure=[int]$a.hardFailure - [int]$b.hardFailure
        error=[int]($a.status -eq 'error') - [int]($b.status -eq 'error')
    }
    foreach ($stage in 'candidates','evidence') {
        $left = $a[$stage]
        $right = $b[$stage]
        if ($null -eq $left -or $null -eq $right -or $a.hardFailure -or $b.hardFailure) { continue }
        if ($Before.expected.empty) {
            $delta["$stage.empty"] = [int](!$right.ids.Count) - [int](!$left.ids.Count)
            $delta["$stage.unsupportedIds"] = $left.ids.Count - $right.ids.Count
        } elseif ($null -ne $left.ranking -and $null -ne $right.ranking) {
            foreach ($name in $fields) {
                $delta["$stage.$name"] = [double]$right.ranking[$name] - [double]$left.ranking[$name]
            }
            $delta["$stage.extraIds"] = $left.extraIds.Count - $right.extraIds.Count
            foreach ($id in $Before.expected.relevant.psbase.Keys) {
                $delta["$stage.source.$id"] = [int]($id -cin $right.matchedIds) - [int]($id -cin $left.matchedIds)
            }
        }
    }
    return [ordered]@{
        id=$Before.id; split=$Before.split; category=$Before.category; language=$Before.language; gate=$Before.gate
        operation=$Before.request.operation; relevant=$Before.expected.relevant; expectEmpty=$Before.expected.empty
        expectedError=$Before.expected.error; miniLM=$a; e5=$b
        gains=@($delta.Keys | Where-Object { $delta[$_] -gt 1e-12 })
        losses=@($delta.Keys | Where-Object { $delta[$_] -lt -1e-12 })
    }
}

function Measure-Stage($Rows, $Model, $Stage) {
    $stats = [ordered]@{
        scored=0; anyHit=0; allHit=0; noHit=0; missingIds=0; selected=0; matched=0; extra=0; mixedPages=0
        unsupportedScored=0; unsupportedEmpty=0; unsupportedIds=0
    }
    $sums = [ordered]@{ recallAt5=0.0; precisionAt5=0.0; mrrAt5=0.0; ndcgAt5=0.0 }
    foreach ($row in $Rows) {
        $page = $row[$Model][$Stage]
        if ($row[$Model].hardFailure -or $null -eq $page) { continue }
        if ($row.gate -eq 'quality' -and $row.expectEmpty) {
            $stats.unsupportedScored++
            $stats.unsupportedEmpty += [int](!$page.ids.Count)
            $stats.unsupportedIds += $page.ids.Count
        }
        $score = $page.ranking
        if ($null -eq $score) { continue }
        $stats.scored++
        $stats.anyHit += [int]($page.matchedIds.Count -gt 0)
        $stats.allHit += [int]$score.allEvidence
        $stats.noHit += [int](!$page.matchedIds.Count)
        $stats.missingIds += $page.missingIds.Count
        $stats.selected += $page.ids.Count
        $stats.matched += $page.matchedIds.Count
        $stats.extra += $page.extraIds.Count
        $stats.mixedPages += [int]($page.matchedIds.Count -gt 0 -and $page.extraIds.Count -gt 0)
        $sums.recallAt5 += $score.recall
        $sums.precisionAt5 += $score.precision
        $sums.mrrAt5 += $score.reciprocalRank
        $sums.ndcgAt5 += $score.ndcg
    }
    foreach ($key in $sums.Keys) { $stats[$key] = if ($stats.scored) { $sums[$key] / $stats.scored } }
    $stats.selectedPrecision = if ($stats.selected) { $stats.matched / $stats.selected }
    return $stats
}

function Get-Breakdown($Rows) {
    $group = [ordered]@{
        attempted=$Rows.Count
        gainIds=@($Rows.Where({ $_.gains.Count }).ForEach({ $_.id }))
        lossIds=@($Rows.Where({ $_.losses.Count }).ForEach({ $_.id }))
        previouslyPassingLossIds=@($Rows.Where({ $_.miniLM.status -eq 'passed' -and $_.losses.Count }).ForEach({ $_.id }))
        previouslyPassingNowFailed=@($Rows.Where({ $_.miniLM.status -eq 'passed' -and $_.e5.status -ne 'passed' }).ForEach({ $_.id }))
    }
    foreach ($model in 'miniLM','e5') {
        $group[$model] = [ordered]@{
            passed=@($Rows.Where({ $_[$model].status -eq 'passed' })).Count
            failedIds=@($Rows.Where({ $_[$model].status -eq 'failed' }).ForEach({ $_.id }))
            errors=@($Rows.Where({ $_[$model].status -eq 'error' }).ForEach({ $_.id }))
            hardFailures=@($Rows.Where({ $_[$model].hardFailure }).ForEach({ $_.id }))
            candidates=(Measure-Stage $Rows $model 'candidates')
            evidence=if ($includeEvidence) { Measure-Stage $Rows $model 'evidence' }
        }
    }
    return $group
}

function Get-Cohort($Observation, $Empty) {
    if ($Observation.hardFailure -or $null -eq $Observation.candidates -or $null -eq $Observation.evidence) { return 'unscored' }
    if ($Empty) {
        if ($Observation.evidence.ids.Count) { return 'unsupportedSelected' }
        return 'unsupportedAbstained'
    }
    if ($Observation.evidence.matchedIds.Count) { return 'evidence' }
    if ($Observation.candidates.matchedIds.Count) { return 'candidateOnly' }
    return 'absent'
}

# These cohorts are defined entirely by MiniLM's first hybrid pass. Keep
# evidence losses visible even when the native retrieval case still passes.
function Get-Cohorts($Rows) {
    $groups = [ordered]@{}
    foreach ($row in $Rows) {
        if ($row.gate -ne 'quality' -or $row.operation -ne 'search') { continue }
        $old = Get-Cohort $row.miniLM $row.expectEmpty
        $new = Get-Cohort $row.e5 $row.expectEmpty
        if (!$groups.Contains($old)) {
            $groups[$old] = [ordered]@{ total=0; candidateHit=0; evidenceHit=0; absent=0; unscored=0
                unsupportedIds=0; lossIds=@(); outcomes=[Collections.Specialized.OrderedDictionary]::new([StringComparer]::Ordinal) }
        }
        $group = $groups[$old]
        $group.total++
        $group.candidateHit += [int]($new -in 'candidateOnly','evidence')
        $group.evidenceHit += [int]($new -eq 'evidence')
        $group.absent += [int]($new -eq 'absent')
        $group.unscored += [int]($new -eq 'unscored')
        if ($new -eq 'unsupportedSelected') { $group.unsupportedIds += $row.e5.evidence.ids.Count }
        if ($row.losses.Count) { $group.lossIds += $row.id }
        $group.outcomes[$row.id] = $new
    }
    return $groups
}

$cases = [Collections.Generic.Dictionary[string,object]]::new([StringComparer]::Ordinal)
$baseline = Read-TrialReport $MiniLM 'sentence-transformers/all-MiniLM-L6-v2' $cases
$trial = Read-TrialReport $E5 'intfloat/multilingual-e5-small' $cases
Assert-EqualJson $baseline.fixtures $trial.fixtures 'fixtures or scorer'
$runs = [ordered]@{}
foreach ($mode in $modes) {
    $includeEvidence = $mode -eq 'hybrid'
    foreach ($pass in $passes) {
        $key = "$mode/$pass"
        $rows = @(foreach ($id in $cases.Keys) {
            Compare-Observation $baseline.index[$key][$id] $trial.index[$key][$id]
        })
        $run = [ordered]@{ all=(Get-Breakdown $rows) }
        foreach ($field in 'gate','category','split') {
            $run[$field] = [ordered]@{}
            foreach ($group in ($rows | Group-Object -Property { $_[$field] } -CaseSensitive)) {
                $run[$field][$group.Name] = Get-Breakdown @($group.Group)
            }
        }
        if ($key -eq 'hybrid/first_pass') { $run.cohorts = Get-Cohorts $rows }
        $run.cases = $rows
        $runs[$key] = $run
    }
}

$report = [ordered]@{
    diagnostic='Independent cross-model comparison of native memory_eval results. No official baseline verdict.'
    splits=$splits; k=5; fixtures=$baseline.fixtures; miniLM=$baseline.input; e5=$trial.input
    definitions=[ordered]@{
        population='All v1 observations, each mode and pass separate. Graph and capture excluded from rows. Native gates are preserved from the input reports.'
        scores='Macro means of native ranking and evidenceRanking for answerable rows without hard failures. Precision divides by five. Evidence exists only in hybrid.'
        sources='Exact ordered fixture IDs. Each required ID earns one credit. Missing and extra counts are per answerable page. Mixed means both credited and extra. Selected precision divides credited IDs by selected IDs.'
        unsupported='Quality searches with no expected source. Empty is an abstention. Errors and denials cannot count as abstentions.'
        changes='E5 relative to MiniLM. Losses and gains are independent, including exact source changes, extra IDs and status. Metric tolerance is 1e-12. A hard failure excludes both sides from score deltas.'
        cohorts='Hybrid first-pass quality searches grouped by MiniLM outcome. Candidate and evidence hits mean at least one required source. Absent means no relevant candidate at five.'
    }
    runs=$runs
}
$json = ConvertTo-Json -InputObject $report -Depth 32
$stream = [IO.File]::Open($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Output), 'CreateNew', 'Write')
try { $stream.Write([Text.Encoding]::UTF8.GetBytes($json + [Environment]::NewLine)) }
finally { $stream.Dispose() }
