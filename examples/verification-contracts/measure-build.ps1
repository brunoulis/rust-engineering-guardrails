param(
    [Parameter(Mandatory=$true)][string]$BaselineManifest,
    [Parameter(Mandatory=$true)][string]$CandidateManifest,
    [Parameter(Mandatory=$true)][string]$OutputDirectory
)
$ErrorActionPreference = 'Stop'
$outputRoot = [IO.Path]::GetFullPath($OutputDirectory)
if (Test-Path -LiteralPath $outputRoot) { throw 'Use a fresh output directory to preserve prior measurements.' }
New-Item -ItemType Directory -Path $outputRoot | Out-Null
$results = @()
foreach ($entry in @(@{name='baseline'; manifest=$BaselineManifest}, @{name='candidate'; manifest=$CandidateManifest})) {
    $manifestPath = (Resolve-Path -LiteralPath $entry.manifest).Path
    $targetDirectory = Join-Path $outputRoot $entry.name
    $metadataText = & cargo metadata --manifest-path $manifestPath --locked --format-version 1
    if ($LASTEXITCODE -ne 0) { throw "metadata failed: $($entry.name)" }
    $metadataText | Set-Content -LiteralPath (Join-Path $outputRoot "$($entry.name)-metadata.json")
    $metadata = $metadataText | ConvertFrom-Json
    foreach ($phase in @('clean','warm')) {
        $timer = [Diagnostics.Stopwatch]::StartNew()
        & cargo build --manifest-path $manifestPath --locked --release --timings --target-dir $targetDirectory
        $buildExitCode = $LASTEXITCODE
        $timer.Stop()
        if ($buildExitCode -ne 0) { throw "build failed: $($entry.name) $phase" }
        $results += [pscustomobject]@{variant=$entry.name; phase=$phase; manifest=$manifestPath; seconds=$timer.Elapsed.TotalSeconds; packages=$metadata.packages.Count; workspaceMembers=$metadata.workspace_members.Count}
    }
}
$results | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $outputRoot 'measurements.json')
$results | Format-Table
