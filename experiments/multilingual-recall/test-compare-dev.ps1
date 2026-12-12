#Requires -Version 7.5
# Synthetic report shapes only. No dataset, model, database or native gate.
$ErrorActionPreference = 'Stop'
$work = Join-Path $PSScriptRoot "../../target/compare-dev-self-test-$([guid]::NewGuid())"
[void][IO.Directory]::CreateDirectory($work)
$compare = Join-Path $PSScriptRoot 'compare-dev.ps1'
$a = Join-Path $work 'synthetic-a.json'
$b = Join-Path $work 'synthetic-b.json'
$out = Join-Path $work 'changes.json'

function New-SyntheticReport($Model) {
    $modes = @('literal','hybrid','semantic')
    $passes = @('first_pass','repeat_pass')
    $lane = @{model=$Model; profile='synthetic'; revision='test'; ready=$true; status='completed'}
    $hashes = @{}
    foreach ($key in 'cases','corpus','fixture','dataset_validator','metrics','capture_cases','capture_challenge') {
        $hashes[$key] = '0' * 64
    }
    $rows = @()
    $summaries = @()
    foreach ($mode in $modes) {
        foreach ($pass in $passes) {
            $score = @{recall=1; precision=0.2; reciprocalRank=1; ndcg=1; allEvidence=$true}
            $rows += @{
                lane='v1_retrieval'; mode=$mode; pass=$pass; split='dev'; gate='quality'; category='test'; id='sample'
                request=@{operation='search'; query='synthetic'}; expected=@{empty=$false; relevant=@{Note=2}}
                search=@{model=$Model; semanticUsed=($mode -ne 'literal'); effectiveMode=$mode; answerEvidence=@{ids=@('Note')}}
                status='passed'; hardFailure=$false; actual=@('Note'); observation=@(@{leadOnly=$null})
                ranking=$score; evidenceRanking=$score
            }
            $summaries += @{lane='v1_retrieval'; mode=$mode; pass=$pass; dimension='split'; label='dev'; attempted=1}
        }
    }
    return @{
        suite='synthetic'; corpus='synthetic'; reportVersion=1; results=$rows; summaries=$summaries
        configuration=@{k=5; splits=@('dev'); requestedModes=$modes; passes=$passes; modelAssets=$lane}
        lanes=@{learnedRetrieval=$lane}; provenance=@{compiledInputSha256=$hashes}
    }
}

$reference = New-SyntheticReport 'sentence-transformers/all-MiniLM-L6-v2'
$reference | ConvertTo-Json -Depth 16 | Set-Content -LiteralPath $a
$trial = New-SyntheticReport 'intfloat/multilingual-e5-small'
$changed = $trial.results[2]
$changed.actual = @('note','Note')
$changed.search.answerEvidence.ids = @('note')
$changed.observation = @(@{leadOnly=$null},@{leadOnly='name_only'})
$changed.ranking.reciprocalRank = 0.5
$changed.ranking.ndcg = 1 / [Math]::Log2(3)
$changed.evidenceRanking = @{recall=0; precision=0; reciprocalRank=0; ndcg=0; allEvidence=$false}
$trial.results[5].error = 'TEST_ERROR'
$trial.results[5].status = 'error'
$trial.results[5].hardFailure = $true
$trial | ConvertTo-Json -Depth 16 | Set-Content -LiteralPath $b
& $compare -MiniLM $a -E5 $b -Output $out
$runs = (Get-Content -LiteralPath $out -Raw | ConvertFrom-Json -AsHashtable).runs
$hybrid = $runs['hybrid/first_pass']
if ($hybrid.all.e5.candidates.mrrAt5 -ne 0.5 -or $hybrid.all.e5.candidates.mixedPages -ne 1 -or
    $hybrid.cohorts.evidence.outcomes.sample -ne 'candidateOnly' -or
    'evidence.source.Note' -cnotin $hybrid.cases[0].losses -or
    $runs['hybrid/repeat_pass'].all.lossIds.Count -or
    $runs['semantic/repeat_pass'].all.e5.errors[0] -cne 'sample' -or
    $runs['semantic/repeat_pass'].all.e5.candidates.scored -ne 0) { throw 'Incorrect paired outcomes' }

function Assert-Rejected($Expected, $Mutate) {
    $mock = New-SyntheticReport 'intfloat/multilingual-e5-small'
    & $Mutate $mock
    $mock | ConvertTo-Json -Depth 16 | Set-Content -LiteralPath $b
    try { & $compare -MiniLM $a -E5 $b -Output (Join-Path $work 'invalid.json') }
    catch { if ($_.Exception.Message.Contains($Expected)) { return }; throw }
    throw "Input should have been rejected for $Expected"
}
Assert-Rejected 'splits' { param($m) $m.configuration.splits = @('dev','seen') }
Assert-Rejected 'splits' { param($m) $m.configuration.splits = @('holdout-final') }
Assert-Rejected 'Disallowed split' { param($m) $m.results[0].split = 'holdout-words' }
Assert-Rejected 'Duplicate' { param($m) $m.results += $m.results[0] }
Assert-Rejected 'Incomplete' { param($m) $m.results = $m.results[0..4] }
Assert-Rejected 'Unknown query' { param($m) $m.results[0].id = 'Sample' }
Assert-Rejected 'request or judgments' { param($m) $m.results[0].request.query = 'different' }
Assert-Rejected 'request or judgments' { param($m) $m.results[0].expected.relevant.Note = 1 }
Assert-Rejected 'fixtures or scorer' { param($m) $m.provenance.compiledInputSha256.cases = '1' * 64 }
Assert-Rejected 'screened IDs' { param($m) $m.results[2].search.answerEvidence.ids = @('unseen') }
Write-Output 'Paired comparison and 10 invalid-input checks passed.'
