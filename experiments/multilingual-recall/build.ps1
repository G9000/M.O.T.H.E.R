# Build the probe with exactly the libraries from the locked application build.
# Expose private encoder helpers only to a scratch copy, never to the application.
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '../..')
try {
    $scratch = 'target/multilingual-recall'
    [void][IO.Directory]::CreateDirectory((Join-Path $PWD $scratch))
    $source = Get-Content -Raw -Encoding UTF8 src/embedding.rs
    # Keep the module's Rust unit tests last in the generated source.
    $wrapper = 'include!("../../experiments/multilingual-recall/e5.rs");' + "`n"
    $source = $source.Insert($source.IndexOf('#[cfg(test)]'), $wrapper)
    [IO.File]::WriteAllText((Join-Path $PWD "$scratch/encoder.rs"), $source)
    $libraries = @('mother','serde','serde_json','sha2','tempfile','tokenizers','chrono','uuid',
                   'candle_core','candle_nn','candle_transformers')
    $artifacts = @{}
    cargo build --locked --offline --release --lib --message-format=json-render-diagnostics |
        ForEach-Object {
            $message = ConvertFrom-Json -InputObject $_
            $name = $message.target.name
            if ($message.reason -eq 'compiler-artifact' -and $name -in $libraries -and
                ($name -ne 'sha2' -or $message.package_id -match '#sha2@0\.10\.')) {
                $library = $message.filenames | Where-Object { $_ -like '*.rlib' }
                if ($library) { $artifacts[$name] = $library }
            }
        }
    if ($LASTEXITCODE -ne 0) { throw 'Locked application build failed' }
    $deps = Split-Path $artifacts.serde
    $flags = @('--edition=2024','-O', '-L', "dependency=$deps", '--out-dir', $scratch)
    foreach ($name in $libraries) {
        if (!$artifacts[$name]) { throw "Missing build artifact for $name" }
        $flags += @('--extern', "$name=$($artifacts[$name])")
    }
    $main = 'experiments/multilingual-recall/probe.rs'
    rustc @flags --test --crate-name probe_tests $main
    if ($LASTEXITCODE -ne 0) { throw 'Test build failed' }
    & "$scratch/probe_tests"
    if ($LASTEXITCODE -ne 0) { throw 'Probe tests failed' }
    rustc @flags $main
    if ($LASTEXITCODE -ne 0) { throw 'Probe build failed' }
} finally {
    Pop-Location
}
