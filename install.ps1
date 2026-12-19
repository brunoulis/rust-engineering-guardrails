<#
.SYNOPSIS
Universal one-command, memory-safe installer for rust-engineering-guardrails.

.DESCRIPTION
Downloads a lightweight runtime payload (zero Node/npm required) into a single
canonical directory (~/.agents/skills/rust-engineering-guardrails or
<project>\.agents\skills\rust-engineering-guardrails) and creates NTFS
Directory Junctions (no administrator rights needed) for detected harnesses.

Usage:
  irm https://raw.githubusercontent.com/brunoulis/rust-engineering-guardrails/main/install.ps1 | iex
  $env:RUST_RAILS_SCOPE="project"; irm https://raw.githubusercontent.com/brunoulis/rust-engineering-guardrails/main/install.ps1 | iex
  .\install.ps1 -Project . -Agent claude-code,cursor
#>

[CmdletBinding()]
param(
  [switch]$Global,
  [string]$Project = '',
  [string[]]$Agent = @(),
  [switch]$All,
  [switch]$Copy,
  [switch]$WithTool,
  [switch]$CleanCache,
  [int]$Jobs = 0,
  [string]$Ref = '',
  [string]$Source = '',
  [switch]$DryRun,
  [switch]$ListAgents,
  [switch]$Uninstall,
  [switch]$Force,
  [switch]$Help
)

$ErrorActionPreference = 'Stop'

$SkillName = 'rust-engineering-guardrails'
$RepoOwner = 'brunoulis'
$RepoName = 'rust-engineering-guardrails'
$DefaultRef = 'main'
$MinToolAvailMb = 1024
$MinFreeDiskMb = 1024
$ManifestName = '.install-manifest'

$AllAgents = @('agents', 'claude-code', 'cursor', 'gemini-cli', 'opencode', 'windsurf', 'copilot', 'hermes', 'roo', 'cline')

function Show-Usage {
  @'
Install rust-engineering-guardrails (universal, zero-Node, memory-safe).

Parameters:
  -Global                Install for the current user (default)
  -Project <dir>         Install into a project directory
  -Agent <list>          Comma-separated agents (repeatable).
                         Aliases: codex/antigravity -> agents, hermes-agent -> hermes
  -All                   Install junctions for all supported harnesses
  -Copy                  Copy files into each harness instead of creating junctions
  -WithTool              Build tools/rust-guardrails (--release --locked) if safe,
                         then promote binary to bin\ and delete target\ cache
  -CleanCache            Remove any leftover tools\rust-guardrails\target\ cache
  -Jobs <N>              Override detected Cargo build jobs (>= 1)
  -Ref <git-ref>         Branch, tag, or commit to download (default: main)
  -Source <dir>          Install from a local directory instead of downloading
  -DryRun                Print planned actions and detected RAM without writing
  -ListAgents            Show supported harnesses and target paths
  -Uninstall             Remove managed installation and junctions only
  -Force                 Overwrite unmanaged directories or bypass low-RAM tool guard
  -Help                  Show this help

Environment overrides (useful with `irm ... | iex`):
  RUST_RAILS_SCOPE (global|project), RUST_RAILS_PROJECT, RUST_RAILS_AGENTS,
  RUST_RAILS_ALL, RUST_RAILS_COPY, RUST_RAILS_WITH_TOOL, RUST_RAILS_REF,
  RUST_RAILS_SOURCE, RUST_RAILS_JOBS, RUST_RAILS_FORCE
'@ | Write-Host
}

if ($Help) {
  Show-Usage
  exit 0
}

function Is-TruthyEnv {
  param([string]$Val)
  return ($Val -eq '1' -or $Val -eq 'true' -or $Val -eq 'yes')
}

$scope = 'global'
if ($Project) {
  $scope = 'project'
} elseif ($env:RUST_RAILS_SCOPE) {
  $scope = $env:RUST_RAILS_SCOPE.ToLowerInvariant()
}
if ($Global) { $scope = 'global' }

if (-not $Project -and $env:RUST_RAILS_PROJECT) {
  $Project = $env:RUST_RAILS_PROJECT
}
if ($scope -eq 'project' -and -not $Project) {
  $Project = (Get-Location).Path
}
if ($scope -ne 'global' -and $scope -ne 'project') {
  throw "Invalid scope '$scope' (expected global or project)."
}
if ($scope -eq 'project') {
  if (-not (Test-Path -LiteralPath $Project -PathType Container)) {
    throw "Project directory does not exist: $Project"
  }
  $Project = (Resolve-Path -LiteralPath $Project).Path
}

if (-not $All -and (Is-TruthyEnv $env:RUST_RAILS_ALL)) { $All = $true }
if (-not $Copy -and (Is-TruthyEnv $env:RUST_RAILS_COPY)) { $Copy = $true }
if (-not $WithTool -and (Is-TruthyEnv $env:RUST_RAILS_WITH_TOOL)) { $WithTool = $true }
if (-not $Force -and (Is-TruthyEnv $env:RUST_RAILS_FORCE)) { $Force = $true }
if (-not $Ref) {
  $Ref = if ($env:RUST_RAILS_REF) { $env:RUST_RAILS_REF } else { $DefaultRef }
}
if (-not $Source -and $env:RUST_RAILS_SOURCE) {
  $Source = $env:RUST_RAILS_SOURCE
}
if ($Jobs -eq 0 -and $env:RUST_RAILS_JOBS) {
  $parsed = 0
  if (-not [int]::TryParse($env:RUST_RAILS_JOBS, [ref]$parsed) -or $parsed -lt 1) {
    throw 'RUST_RAILS_JOBS must be a positive integer.'
  }
  $Jobs = $parsed
}
if ($Jobs -ne 0 -and $Jobs -lt 1) {
  throw '-Jobs must be >= 1.'
}

function Normalize-Agent {
  param([string]$Name)
  switch ($Name.Trim().ToLowerInvariant()) {
    'agents' { return 'agents' }
    'codex' { return 'agents' }
    'antigravity' { return 'agents' }
    'claude' { return 'claude-code' }
    'claude-code' { return 'claude-code' }
    'cursor' { return 'cursor' }
    'gemini' { return 'gemini-cli' }
    'gemini-cli' { return 'gemini-cli' }
    'opencode' { return 'opencode' }
    'windsurf' { return 'windsurf' }
    'copilot' { return 'copilot' }
    'github-copilot' { return 'copilot' }
    'hermes' { return 'hermes' }
    'hermes-agent' { return 'hermes' }
    'roo' { return 'roo' }
    'roo-code' { return 'roo' }
    'cline' { return 'cline' }
    default { return '' }
  }
}

function Get-AgentTargetDir {
  param([string]$AgentName, [string]$ScopeName, [string]$ProjDir)
  $hermesHome = if ($env:HERMES_HOME) { $env:HERMES_HOME } else { Join-Path $HOME '.hermes' }
  if ($ScopeName -eq 'project') {
    switch ($AgentName) {
      'agents' { return Join-Path $ProjDir ".agents\skills\$SkillName" }
      'claude-code' { return Join-Path $ProjDir ".claude\skills\$SkillName" }
      'cursor' { return Join-Path $ProjDir ".cursor\skills\$SkillName" }
      'gemini-cli' { return Join-Path $ProjDir ".gemini\skills\$SkillName" }
      'opencode' { return Join-Path $ProjDir ".opencode\skills\$SkillName" }
      'windsurf' { return Join-Path $ProjDir ".windsurf\skills\$SkillName" }
      'copilot' { return Join-Path $ProjDir ".github\skills\$SkillName" }
      'hermes' { return Join-Path $ProjDir ".hermes\skills\$SkillName" }
      'roo' { return Join-Path $ProjDir ".roo\skills\$SkillName" }
      'cline' { return Join-Path $ProjDir ".cline\skills\$SkillName" }
    }
  } else {
    switch ($AgentName) {
      'agents' { return Join-Path $HOME ".agents\skills\$SkillName" }
      'claude-code' { return Join-Path $HOME ".claude\skills\$SkillName" }
      'cursor' { return Join-Path $HOME ".cursor\skills\$SkillName" }
      'gemini-cli' { return Join-Path $HOME ".gemini\skills\$SkillName" }
      'opencode' { return Join-Path $HOME ".config\opencode\skills\$SkillName" }
      'windsurf' { return Join-Path $HOME ".codeium\windsurf\skills\$SkillName" }
      'copilot' { return Join-Path $HOME ".copilot\skills\$SkillName" }
      'hermes' { return Join-Path $hermesHome "skills\$SkillName" }
      'roo' { return Join-Path $HOME ".roo\skills\$SkillName" }
      'cline' { return Join-Path $HOME ".cline\skills\$SkillName" }
    }
  }
}

function Test-AgentDetected {
  param([string]$AgentName)
  $hermesHome = if ($env:HERMES_HOME) { $env:HERMES_HOME } else { Join-Path $HOME '.hermes' }
  switch ($AgentName) {
    'agents' { return $true }
    'claude-code' { return (Test-Path (Join-Path $HOME '.claude')) -or [bool](Get-Command claude -ErrorAction SilentlyContinue) }
    'cursor' { return (Test-Path (Join-Path $HOME '.cursor')) -or [bool](Get-Command cursor -ErrorAction SilentlyContinue) }
    'gemini-cli' { return (Test-Path (Join-Path $HOME '.gemini')) -or [bool](Get-Command gemini -ErrorAction SilentlyContinue) }
    'opencode' { return (Test-Path (Join-Path $HOME '.config\opencode')) -or [bool](Get-Command opencode -ErrorAction SilentlyContinue) }
    'windsurf' { return (Test-Path (Join-Path $HOME '.codeium\windsurf')) }
    'copilot' { return (Test-Path (Join-Path $HOME '.copilot')) }
    'hermes' { return (Test-Path $hermesHome) -or [bool](Get-Command hermes -ErrorAction SilentlyContinue) }
    'roo' { return (Test-Path (Join-Path $HOME '.roo')) }
    'cline' { return (Test-Path (Join-Path $HOME '.cline')) }
    default { return $false }
  }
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
    return @{ Profile = 'medium'; Jobs = 2; DisableIncremental = $false }
  }
  if ($AvailMb -lt 2048 -or $TotalMb -le 8192) {
    return @{ Profile = 'low'; Jobs = 1; DisableIncremental = $true }
  }
  if ($AvailMb -lt 6144) {
    return @{ Profile = 'medium'; Jobs = 2; DisableIncremental = $false }
  }
  return @{ Profile = 'high'; Jobs = 4; DisableIncremental = $false }
}

function Test-ReparsePointTo {
  param([string]$Path, [string]$ExpectedTarget)
  if (-not (Test-Path -LiteralPath $Path)) { return $false }
  $item = Get-Item -LiteralPath $Path -Force
  if (-not ($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint)) { return $false }
  $target = $item.Target
  if (-not $target) { return $false }
  if ($target -is [array]) { $target = $target[0] }
  return ($target.TrimEnd('\') -ieq $ExpectedTarget.TrimEnd('\'))
}

function Test-ManagedDir {
  param([string]$Path)
  if (-not (Test-Path -LiteralPath $Path -PathType Container)) { return $false }
  $item = Get-Item -LiteralPath $Path -Force
  if ($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) { return $false }
  return (Test-Path -LiteralPath (Join-Path $Path $ManifestName) -PathType Leaf)
}

function Remove-SafePath {
  param([string]$Path)
  if (-not (Test-Path -LiteralPath $Path)) { return }
  $item = Get-Item -LiteralPath $Path -Force
  if ($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) {
    $item.Delete()
  } else {
    Remove-Item -LiteralPath $Path -Recurse -Force
  }
}

if ($ListAgents) {
  Write-Host "Supported harnesses ($scope scope):"
  foreach ($a in $AllAgents) {
    $det = if (Test-AgentDetected $a) { 'yes' } else { 'no' }
    $path = Get-AgentTargetDir -AgentName $a -ScopeName $scope -ProjDir $Project
    Write-Host ("  {0,-12} detected={1,-3} path={2}" -f $a, $det, $path)
  }
  exit 0
}

$mem = Get-SystemMemoryMb
$prof = Get-MemoryProfile -TotalMb $mem.TotalMb -AvailMb $mem.AvailMb
$effJobs = if ($Jobs -gt 0) { $Jobs } else { $prof.Jobs }

$canonicalDir = Get-AgentTargetDir -AgentName 'agents' -ScopeName $scope -ProjDir $Project

if ($Uninstall) {
  Write-Host "Uninstalling $SkillName ($scope scope)..."
  $removed = 0
  foreach ($a in $AllAgents) {
    if ($a -eq 'agents') { continue }
    $target = Get-AgentTargetDir -AgentName $a -ScopeName $scope -ProjDir $Project
    if (Test-ReparsePointTo -Path $target -ExpectedTarget $canonicalDir) {
      if ($DryRun) {
        Write-Host "  [dry-run] would remove junction: $target"
      } else {
        Remove-SafePath $target
        Write-Host "  removed junction: $target"
      }
      $removed++
    } elseif (Test-ManagedDir $target) {
      if ($DryRun) {
        Write-Host "  [dry-run] would remove managed copy: $target"
      } else {
        Remove-SafePath $target
        Write-Host "  removed managed copy: $target"
      }
      $removed++
    }
  }
  if (Test-ManagedDir $canonicalDir) {
    if ($DryRun) {
      Write-Host "  [dry-run] would remove canonical dir: $canonicalDir"
    } else {
      Remove-SafePath $canonicalDir
      Write-Host "  removed canonical dir: $canonicalDir"
    }
    $removed++
  } elseif (Test-Path -LiteralPath $canonicalDir) {
    [Console]::Error.WriteLine("  skipped unmanaged path: $canonicalDir")
  }
  if ($removed -eq 0) { Write-Host 'Nothing managed to remove.' }
  exit 0
}

if ($CleanCache) {
  $skillTarget = Join-Path $canonicalDir 'tools\rust-guardrails\target'
  if (Test-Path -LiteralPath $skillTarget -PathType Container) {
    $item = Get-Item -LiteralPath $skillTarget -Force
    if (-not ($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint)) {
      if ($DryRun) {
        Write-Host "[dry-run] would remove $skillTarget"
      } else {
        Remove-Item -LiteralPath $skillTarget -Recurse -Force
        Write-Host "Removed leftover build cache: $skillTarget"
      }
    }
  } else {
    Write-Host "No leftover skill build cache found at $skillTarget"
  }
  if (-not $WithTool) { exit 0 }
}

$selectedAgents = New-Object System.Collections.Generic.List[string]
$selectedAgents.Add('agents')

$rawAgentTokens = @()
foreach ($entry in $Agent) {
  $rawAgentTokens += ($entry -split ',')
}
if ($env:RUST_RAILS_AGENTS -and $rawAgentTokens.Count -eq 0) {
  $rawAgentTokens += ($env:RUST_RAILS_AGENTS -split ',')
}

if ($All) {
  foreach ($a in $AllAgents) {
    if (-not $selectedAgents.Contains($a)) { $selectedAgents.Add($a) }
  }
} elseif ($rawAgentTokens.Count -gt 0) {
  foreach ($raw in $rawAgentTokens) {
    $trimmed = $raw.Trim()
    if (-not $trimmed) { continue }
    $norm = Normalize-Agent $trimmed
    if (-not $norm) {
      throw "Unknown agent '$trimmed'. Run -ListAgents to see valid names."
    }
    if (-not $selectedAgents.Contains($norm)) { $selectedAgents.Add($norm) }
  }
} else {
  foreach ($a in $AllAgents) {
    if ((Test-AgentDetected $a) -and -not $selectedAgents.Contains($a)) {
      $selectedAgents.Add($a)
    }
  }
}

$incText = if ($prof.DisableIncremental) { 'off' } else { 'default' }
if ($mem.TotalMb -gt 0 -and $mem.AvailMb -gt 0) {
  Write-Host "RAM: $($mem.AvailMb) MB free / $($mem.TotalMb) MB total | profile=$($prof.Profile) | jobs=$effJobs | incremental=$incText"
} else {
  Write-Host "RAM: unknown | profile=$($prof.Profile) | jobs=$effJobs | incremental=default"
}

$modeText = if ($Copy) { 'copy' } else { 'junction' }
Write-Host "Scope: $scope | Canonical: $canonicalDir | Mode: $modeText"
Write-Host "Harnesses: $($selectedAgents -join ' ')"

if ($DryRun) {
  Write-Host 'Planned actions:'
  Write-Host "  [dry-run] install runtime payload -> $canonicalDir"
  foreach ($a in $selectedAgents) {
    if ($a -eq 'agents') { continue }
    $target = Get-AgentTargetDir -AgentName $a -ScopeName $scope -ProjDir $Project
    if ($Copy) {
      Write-Host "  [dry-run] copy -> $target"
    } else {
      Write-Host "  [dry-run] junction -> $target (target: $canonicalDir)"
    }
  }
  if ($WithTool) {
    Write-Host "  [dry-run] build tools/rust-guardrails (--release --locked, jobs=$effJobs) if cargo exists and RAM >= $MinToolAvailMb MB"
  }
  exit 0
}

if ((Test-Path -LiteralPath $canonicalDir) -and -not (Test-ManagedDir $canonicalDir) -and -not $Force) {
  throw "$canonicalDir already exists and was not installed by this script. Inspect local changes, then re-run with -Force."
}

$tmpRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("rust-rails-" + [System.Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $tmpRoot -Force | Out-Null

try {
  $stagingSrc = ''
  if ($Source) {
    if (-not (Test-Path -LiteralPath (Join-Path $Source 'SKILL.md') -PathType Leaf)) {
      throw "-Source directory does not contain SKILL.md: $Source"
    }
    $stagingSrc = (Resolve-Path -LiteralPath $Source).Path
    Write-Host "Source: local directory ($stagingSrc)"
  } else {
    $zipUrl = "https://github.com/$RepoOwner/$RepoName/archive/$Ref.zip"
    $zipPath = Join-Path $tmpRoot 'skill.zip'
    Write-Host "Downloading $zipUrl ..."
    Invoke-WebRequest -Uri $zipUrl -OutFile $zipPath -UseBasicParsing
    $extractDir = Join-Path $tmpRoot 'extract'
    Expand-Archive -Path $zipPath -DestinationPath $extractDir -Force
    $candidate = Get-ChildItem -LiteralPath $extractDir -Directory | Where-Object { Test-Path (Join-Path $_.FullName 'SKILL.md') } | Select-Object -First 1
    if (-not $candidate) {
      throw 'Downloaded archive did not contain SKILL.md.'
    }
    $stagingSrc = $candidate.FullName
  }

  $payloadDir = Join-Path $tmpRoot 'payload'
  New-Item -ItemType Directory -Path $payloadDir -Force | Out-Null

  foreach ($f in @('SKILL.md', 'engineering-guide.md', 'LICENSE')) {
    $srcFile = Join-Path $stagingSrc $f
    if (Test-Path -LiteralPath $srcFile -PathType Leaf) {
      Copy-Item -LiteralPath $srcFile -Destination (Join-Path $payloadDir $f) -Force
    }
  }
  foreach ($d in @('modes', 'policies', 'profiles', 'references', 'templates', 'contracts', 'scripts')) {
    $srcSub = Join-Path $stagingSrc $d
    if (Test-Path -LiteralPath $srcSub -PathType Container) {
      Copy-Item -LiteralPath $srcSub -Destination (Join-Path $payloadDir $d) -Recurse -Force
    }
  }
  $srcTool = Join-Path $stagingSrc 'tools\rust-guardrails'
  if (Test-Path -LiteralPath $srcTool -PathType Container) {
    $dstTool = Join-Path $payloadDir 'tools\rust-guardrails'
    New-Item -ItemType Directory -Path $dstTool -Force | Out-Null
    foreach ($tf in @('Cargo.toml', 'Cargo.lock', 'rustfmt.toml')) {
      $srcTf = Join-Path $srcTool $tf
      if (Test-Path -LiteralPath $srcTf -PathType Leaf) {
        Copy-Item -LiteralPath $srcTf -Destination (Join-Path $dstTool $tf) -Force
      }
    }
    $srcToolSrc = Join-Path $srcTool 'src'
    if (Test-Path -LiteralPath $srcToolSrc -PathType Container) {
      Copy-Item -LiteralPath $srcToolSrc -Destination (Join-Path $dstTool 'src') -Recurse -Force
    }
  }

  $manifestLines = @(
    "name=$SkillName"
    "repo=$RepoOwner/$RepoName"
    "ref=$Ref"
    "scope=$scope"
    "installed_at=$((Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ'))"
    "memory_profile=$($prof.Profile)"
  )
  Set-Content -LiteralPath (Join-Path $payloadDir $ManifestName) -Value $manifestLines -Encoding UTF8

  $canonicalParent = Split-Path -Parent $canonicalDir
  if (-not (Test-Path -LiteralPath $canonicalParent)) {
    New-Item -ItemType Directory -Path $canonicalParent -Force | Out-Null
  }
  if (Test-Path -LiteralPath $canonicalDir) {
    Remove-SafePath $canonicalDir
  }
  Move-Item -LiteralPath $payloadDir -Destination $canonicalDir
  Write-Host "Installed canonical skill -> $canonicalDir"

  foreach ($a in $selectedAgents) {
    if ($a -eq 'agents') { continue }
    $target = Get-AgentTargetDir -AgentName $a -ScopeName $scope -ProjDir $Project
    $targetParent = Split-Path -Parent $target
    if (Test-Path -LiteralPath $target) {
      if ((Test-ReparsePointTo -Path $target -ExpectedTarget $canonicalDir) -or (Test-ManagedDir $target)) {
        Remove-SafePath $target
      } elseif ($Force) {
        [Console]::Error.WriteLine("Warning: replacing unmanaged path $target (-Force).")
        Remove-SafePath $target
      } else {
        [Console]::Error.WriteLine("Warning: skipping $a ($target exists and is unmanaged; use -Force to replace).")
        continue
      }
    }
    if (-not (Test-Path -LiteralPath $targetParent)) {
      New-Item -ItemType Directory -Path $targetParent -Force | Out-Null
    }
    if ($Copy) {
      Copy-Item -LiteralPath $canonicalDir -Destination $target -Recurse -Force
      Write-Host "  copied [$a] -> $target"
    } else {
      New-Item -ItemType Junction -Path $target -Target $canonicalDir | Out-Null
      Write-Host "  linked [$a] -> $target"
    }
  }

  if ($WithTool) {
    $freeDiskMb = 0
    try {
      $qual = Split-Path -Qualifier (Resolve-Path -LiteralPath $canonicalDir).Path
      if ($qual) {
        $freeDiskMb = [int][math]::Floor([System.IO.DriveInfo]::new($qual).AvailableFreeSpace / 1MB)
      }
    } catch { $freeDiskMb = 0 }

    $cargoCmd = Get-Command cargo -ErrorAction SilentlyContinue
    if (-not $cargoCmd) {
      [Console]::Error.WriteLine('Skipping tool build: cargo not found on PATH (skill instructions still work).')
    } elseif (-not $Force -and $mem.AvailMb -gt 0 -and $mem.AvailMb -lt $MinToolAvailMb) {
      [Console]::Error.WriteLine("Skipping tool build: $($mem.AvailMb) MB free RAM < $MinToolAvailMb MB threshold (re-run with -WithTool -Force to override).")
    } elseif (-not $Force -and $freeDiskMb -gt 0 -and $freeDiskMb -lt $MinFreeDiskMb) {
      [Console]::Error.WriteLine("Skipping tool build: $freeDiskMb MB free disk < $MinFreeDiskMb MB threshold (re-run with -WithTool -Force to override).")
    } else {
      $toolDir = Join-Path $canonicalDir 'tools\rust-guardrails'
      $manifest = Join-Path $toolDir 'Cargo.toml'
      if (Test-Path -LiteralPath $manifest -PathType Leaf) {
        Write-Host "Building rust-guardrails (--release --locked, jobs=$effJobs, incremental=0)..."
        $prevJobs = $env:CARGO_BUILD_JOBS
        $prevInc = $env:CARGO_INCREMENTAL
        $env:CARGO_BUILD_JOBS = "$effJobs"
        $env:CARGO_INCREMENTAL = '0'
        try {
          & $cargoCmd.Source build --manifest-path $manifest --locked --release
          if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        } finally {
          $env:CARGO_BUILD_JOBS = $prevJobs
          $env:CARGO_INCREMENTAL = $prevInc
        }
        $binDir = Join-Path $canonicalDir 'bin'
        if (-not (Test-Path -LiteralPath $binDir)) {
          New-Item -ItemType Directory -Path $binDir -Force | Out-Null
        }
        Copy-Item -LiteralPath (Join-Path $toolDir 'target\release\rust-guardrails.exe') -Destination (Join-Path $binDir 'rust-guardrails.exe') -Force
        $targetDir = Join-Path $toolDir 'target'
        if (Test-Path -LiteralPath $targetDir) {
          Remove-Item -LiteralPath $targetDir -Recurse -Force
        }
        Write-Host "Promoted binary to $binDir\rust-guardrails.exe and removed temporary target\ cache."
      }
    }
  }

  $bytes = (Get-ChildItem -LiteralPath $canonicalDir -Recurse -File | Measure-Object -Property Length -Sum).Sum
  $kb = [int][math]::Ceiling($bytes / 1024)
  Write-Host "Done. Disk footprint: ~$kb KB (canonical + lightweight junctions)."
  Write-Host "Run safely with: $canonicalDir\scripts\run-guardrails.ps1 report <crate-dir> --format agent"
} finally {
  if (Test-Path -LiteralPath $tmpRoot) {
    Remove-Item -LiteralPath $tmpRoot -Recurse -Force -ErrorAction SilentlyContinue
  }
}
