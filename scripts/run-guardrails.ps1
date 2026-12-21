<#
.SYNOPSIS
RAM-safe PowerShell wrapper for rust-guardrails.

.DESCRIPTION
Detects live available RAM, caps Cargo parallelism and test threads, guards
against running builds/scans under critically low RAM (exit 75), lazily builds
rust-guardrails --release --locked when missing, and forwards --low-memory or
--jobs for report/gate. All wrapper notices go to stderr so stdout stays clean.
#>

[CmdletBinding(PositionalBinding = $false)]
param(
  [Parameter(ValueFromRemainingArguments = $true)]
  [object[]]$ToolArgs = @()
)

$ErrorActionPreference = 'Stop'
# PowerShell reads an unquoted `--skip fmt,clippy` as an array; give the comma list back.
$ToolArgs = @($ToolArgs | ForEach-Object { if ($_ -is [array]) { $_ -join ',' } else { "$_" } })
$MinLazyBuildMb = 1024
$MinBuildCmdMb = 768
$MinStaticCmdMb = 256
$MinFreeDiskMb = 1024

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$SkillDir = (Resolve-Path (Join-Path $ScriptDir '..')).Path
$SkillBin = Join-Path $SkillDir 'bin\rust-guardrails.exe'
$ToolDir = Join-Path $SkillDir 'tools\rust-guardrails'
$Manifest = Join-Path $ToolDir 'Cargo.toml'

if ($ToolArgs.Count -gt 0 -and $ToolArgs[0] -eq 'clean-cache') {
  $cleanArgs = if ($ToolArgs.Count -gt 1) { $ToolArgs[1..($ToolArgs.Count - 1)] } else { @() }
  & (Join-Path $ScriptDir 'clean-cache.ps1') @cleanArgs
  exit $LASTEXITCODE
}

function Write-Notice {
  param([string]$Message)
  [Console]::Error.WriteLine($Message)
}

function Get-SystemMemoryMb {
  try {
    $os = Get-CimInstance -ClassName Win32_OperatingSystem -ErrorAction Stop
    return @{
      TotalMb = [int][math]::Floor($os.TotalVisibleMemorySize / 1024)
      AvailMb = [int][math]::Floor($os.FreePhysicalMemory / 1024)
    }
  } catch {
    return @{ TotalMb = 0; AvailMb = 0 }
  }
}

function Get-MemoryProfile {
  param([int]$TotalMb, [int]$AvailMb)
  if ($TotalMb -le 0 -or $AvailMb -le 0) {
    return @{ Profile = 'medium'; Jobs = 2; DisableIncremental = $false; LowMemory = $false }
  }
  if ($AvailMb -lt 2048 -or $TotalMb -le 8192) {
    return @{ Profile = 'low'; Jobs = 1; DisableIncremental = $true; LowMemory = $true }
  }
  if ($AvailMb -lt 6144) {
    return @{ Profile = 'medium'; Jobs = 2; DisableIncremental = $false; LowMemory = $false }
  }
  return @{ Profile = 'high'; Jobs = 4; DisableIncremental = $false; LowMemory = $false }
}

function Assert-MinRam {
  param([int]$AvailMb, [int]$MinMb, [string]$Label)
  if ($env:RUST_RAILS_FORCE_MEM -eq '1') { return }
  if ($AvailMb -gt 0 -and $AvailMb -lt $MinMb) {
    Write-Notice "Error: only $AvailMb MB RAM available (minimum $MinMb MB for $Label)."
    Write-Notice 'Free memory and retry, skip build-backed checks, or set $env:RUST_RAILS_FORCE_MEM="1" to override.'
    exit 75
  }
}

$mem = Get-SystemMemoryMb
$prof = Get-MemoryProfile -TotalMb $mem.TotalMb -AvailMb $mem.AvailMb
$jobs = $prof.Jobs

if ($env:RUST_RAILS_JOBS) {
  $parsed = 0
  if (-not [int]::TryParse($env:RUST_RAILS_JOBS, [ref]$parsed) -or $parsed -lt 1) {
    Write-Notice 'Error: RUST_RAILS_JOBS must be a positive integer.'
    exit 64
  }
  $jobs = $parsed
}

if ($env:RUST_RAILS_PRINT_MEMORY -eq '1') {
  $di = if ($prof.DisableIncremental) { 1 } else { 0 }
  $lm = if ($prof.LowMemory) { 1 } else { 0 }
  Write-Notice "total_mb=$($mem.TotalMb) avail_mb=$($mem.AvailMb) profile=$($prof.Profile) jobs=$jobs disable_incremental=$di low_memory=$lm"
  exit 0
}

$cmd = if ($ToolArgs.Count -gt 0) { $ToolArgs[0] } else { 'help' }
$isMeta = $false
$hasJobsFlag = $false
$hasLowMemFlag = $false
$hasWithOrDeep = $false
$skipTokens = @()
$prevIsSkip = $false

foreach ($arg in $ToolArgs) {
  if ($prevIsSkip) {
    $skipTokens += ($arg -split ',')
    $prevIsSkip = $false
    continue
  }
  if ($arg -in @('--help', '-h', 'help', '--version', '-V', 'version')) { $isMeta = $true }
  if ($arg -eq '--jobs' -or $arg.StartsWith('--jobs=')) { $hasJobsFlag = $true }
  if ($arg -eq '--low-memory') { $hasLowMemFlag = $true }
  if ($arg -eq '--with' -or $arg -eq '--deep') { $hasWithOrDeep = $true }
  if ($arg -eq '--skip') { $prevIsSkip = $true }
  if ($arg.StartsWith('--skip=')) { $skipTokens += ($arg.Substring(7) -split ',') }
}

$isBuildBacked = $false
if ($cmd -eq 'gate') {
  if (-not (($skipTokens -contains 'clippy') -and ($skipTokens -contains 'test'))) {
    $isBuildBacked = $true
  }
} elseif ($cmd -eq 'report' -and $hasWithOrDeep) {
  $isBuildBacked = $true
}

function Get-FreeDiskMb {
  param([string]$Path)
  try {
    $resolved = if (Test-Path -LiteralPath $Path) { (Resolve-Path -LiteralPath $Path).Path } else { (Get-Location).Path }
    $qual = Split-Path -Qualifier $resolved
    if (-not $qual) { return 0 }
    $drive = [System.IO.DriveInfo]::new($qual)
    return [int][math]::Floor($drive.AvailableFreeSpace / 1MB)
  } catch {
    return 0
  }
}

function Assert-MinDisk {
  param([string]$Path, [string]$Label)
  if ($env:RUST_RAILS_FORCE_DISK -eq '1') { return }
  $freeMb = Get-FreeDiskMb $Path
  if ($freeMb -gt 0 -and $freeMb -lt $MinFreeDiskMb) {
    Write-Notice "Error: only $freeMb MB free disk space (minimum $MinFreeDiskMb MB for $Label)."
    Write-Notice "Clean Cargo build caches with: $(Join-Path $ScriptDir 'clean-cache.ps1') $Path -All"
    Write-Notice 'Or set $env:RUST_RAILS_FORCE_DISK="1" to override.'
    exit 75
  }
}

$releaseBin = Join-Path $ToolDir 'target\release\rust-guardrails.exe'
$debugBin = Join-Path $ToolDir 'target\debug\rust-guardrails.exe'
$binPath = $null
if (Test-Path -LiteralPath $SkillBin -PathType Leaf) {
  $binPath = $SkillBin
} elseif (Test-Path -LiteralPath $releaseBin -PathType Leaf) {
  $binPath = $releaseBin
} elseif (Test-Path -LiteralPath $debugBin -PathType Leaf) {
  $binPath = $debugBin
} else {
  $onPath = Get-Command rust-guardrails -ErrorAction SilentlyContinue
  if ($onPath) { $binPath = $onPath.Source }
}

if (-not $binPath) {
  if (-not (Test-Path -LiteralPath $Manifest -PathType Leaf)) {
    Write-Notice "Error: rust-guardrails binary not found and Cargo.toml missing at $Manifest."
    exit 1
  }
  $cargoCmd = Get-Command cargo -ErrorAction SilentlyContinue
  if (-not $cargoCmd) {
    Write-Notice 'Error: rust-guardrails binary not found and cargo is not on PATH.'
    Write-Notice 'Install Rust (1.96+) or inspect code using the skill references manually.'
    exit 1
  }
  Assert-MinRam -AvailMb $mem.AvailMb -MinMb $MinLazyBuildMb -Label 'building rust-guardrails'
  Assert-MinDisk -Path $SkillDir -Label 'building rust-guardrails'
  Write-Notice "[rust-rails] Building rust-guardrails (--release --locked, jobs=$jobs, incremental=0)..."
  $prevJobs = $env:CARGO_BUILD_JOBS
  $prevInc = $env:CARGO_INCREMENTAL
  $env:CARGO_BUILD_JOBS = "$jobs"
  $env:CARGO_INCREMENTAL = '0'
  try {
    # PowerShell reserves `1>&2`, so stdout is moved to stderr line by line.
    & $cargoCmd.Source build --manifest-path $Manifest --locked --release | ForEach-Object { Write-Notice $_ }
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
  } finally {
    $env:CARGO_BUILD_JOBS = $prevJobs
    $env:CARGO_INCREMENTAL = $prevInc
  }
  $binDir = Split-Path -Parent $SkillBin
  if (-not (Test-Path -LiteralPath $binDir)) {
    New-Item -ItemType Directory -Path $binDir -Force | Out-Null
  }
  Copy-Item -LiteralPath $releaseBin -Destination $SkillBin -Force
  $targetDir = Join-Path $ToolDir 'target'
  if (Test-Path -LiteralPath $targetDir) {
    Remove-Item -LiteralPath $targetDir -Recurse -Force
  }
  Write-Notice "[rust-rails] Promoted binary to $SkillBin and cleaned temporary Cargo target\ cache."
  $binPath = $SkillBin
}

if (-not $isMeta) {
  if ($isBuildBacked) {
    Assert-MinRam -AvailMb $mem.AvailMb -MinMb $MinBuildCmdMb -Label "build-backed $cmd"
    Assert-MinDisk -Path '.' -Label "build-backed $cmd"
  } else {
    Assert-MinRam -AvailMb $mem.AvailMb -MinMb $MinStaticCmdMb -Label "static $cmd"
  }
}

$incText = if ($prof.DisableIncremental) { 'off' } else { 'default' }
if ($mem.TotalMb -gt 0 -and $mem.AvailMb -gt 0) {
  Write-Notice "[rust-rails] RAM: $($mem.AvailMb) MB free / $($mem.TotalMb) MB total | profile=$($prof.Profile) | jobs=$jobs | incremental=$incText"
} else {
  Write-Notice "[rust-rails] RAM: unknown | profile=$($prof.Profile) | jobs=$jobs | incremental=default"
}

if (-not $env:CARGO_BUILD_JOBS) { $env:CARGO_BUILD_JOBS = "$jobs" }
if (-not $env:RUST_TEST_THREADS) { $env:RUST_TEST_THREADS = "$jobs" }
if ($prof.DisableIncremental -and -not $env:CARGO_INCREMENTAL) { $env:CARGO_INCREMENTAL = '0' }

$finalArgs = @() + $ToolArgs
if (-not $isMeta -and ($cmd -eq 'report' -or $cmd -eq 'gate')) {
  if (-not $hasJobsFlag -and -not $hasLowMemFlag) {
    if ($prof.LowMemory) {
      Write-Notice '[rust-rails] Low-memory profile: adding --low-memory (jobs=1, incremental=0).'
      $finalArgs += '--low-memory'
    } else {
      $finalArgs += @('--jobs', "$jobs")
    }
  }
}

& $binPath @finalArgs
exit $LASTEXITCODE
