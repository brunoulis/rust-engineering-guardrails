<#
.SYNOPSIS
Safe Cargo compilation-cache cleaner for rust-engineering-guardrails.

.DESCRIPTION
By default, removes only target/*/incremental, target/doc, and the skill's own
leftover tools\rust-guardrails\target\ cache (preserving compiled binaries).
With -All, removes entire Cargo target\ directories under Root (only when a
sibling Cargo.toml exists). Never follows reparse points/symlinks.
#>

[CmdletBinding()]
param(
  [Parameter(Position = 0)]
  [string]$Root = '.',
  [switch]$All,
  [int]$IfOverMb = 0,
  [switch]$SkillOnly,
  [switch]$DryRun,
  [switch]$Help
)

$ErrorActionPreference = 'Stop'

if ($Help) {
  @'
Clean Cargo compilation caches safely to avoid filling disks.

Usage:
  .\clean-cache.ps1 [Root] [options]

Options:
  -All                Remove entire Cargo target\ directories under Root
                      (only where a sibling Cargo.toml exists), plus the
                      skill's own tools\rust-guardrails\target\.
  -IfOverMb <MB>      Only delete if total discovered cache size >= <MB>.
  -SkillOnly          Clean only the skill's tools\rust-guardrails\target\.
  -DryRun             List matching paths and reclaimable MB without deleting.
  -Help               Show this help
'@ | Write-Host
  exit 0
}

if ($IfOverMb -lt 0) {
  throw '-IfOverMb must be a non-negative integer.'
}

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$SkillDir = (Resolve-Path (Join-Path $ScriptDir '..')).Path
$SkillTarget = Join-Path $SkillDir 'tools\rust-guardrails\target'

if (-not $SkillOnly) {
  if (-not (Test-Path -LiteralPath $Root -PathType Container)) {
    throw "Root directory does not exist: $Root"
  }
  $Root = (Resolve-Path -LiteralPath $Root).Path
}

function Get-DirBytes {
  param([string]$Path)
  if (-not (Test-Path -LiteralPath $Path)) { return [long]0 }
  $sum = (Get-ChildItem -LiteralPath $Path -Recurse -File -Force -ErrorAction SilentlyContinue | Measure-Object -Property Length -Sum).Sum
  if (-not $sum) { return [long]0 }
  return [long]$sum
}

function Is-ReparsePoint {
  param([System.IO.FileSystemInfo]$Item)
  return [bool]($Item.Attributes -band [System.IO.FileAttributes]::ReparsePoint)
}

function Get-FreeDiskMb {
  param([string]$Path)
  try {
    $qual = Split-Path -Qualifier (Resolve-Path -LiteralPath $Path).Path
    if (-not $qual) { return 0 }
    $drive = [System.IO.DriveInfo]::new($qual)
    return [int][math]::Floor($drive.AvailableFreeSpace / 1MB)
  } catch {
    return 0
  }
}

$candidates = New-Object System.Collections.Generic.List[string]
function Add-Candidate {
  param([string]$Path)
  if (-not (Test-Path -LiteralPath $Path -PathType Container)) { return }
  $item = Get-Item -LiteralPath $Path -Force
  if (Is-ReparsePoint $item) { return }
  if (-not $candidates.Contains($Path)) {
    $candidates.Add($Path)
  }
}

Add-Candidate $SkillTarget

if (-not $SkillOnly) {
  $skipNames = @('.git', 'node_modules', '.dart_tool')
  $stack = New-Object System.Collections.Generic.Stack[string]
  $stack.Push($Root)
  while ($stack.Count -gt 0) {
    $current = $stack.Pop()
    $dirs = Get-ChildItem -LiteralPath $current -Directory -Force -ErrorAction SilentlyContinue
    foreach ($d in $dirs) {
      if (Is-ReparsePoint $d) { continue }
      if ($skipNames -contains $d.Name) { continue }
      if ($d.Name -eq 'target') {
        # Safety: only clean target\ directories belonging to a Cargo project.
        if (Test-Path -LiteralPath (Join-Path $current 'Cargo.toml') -PathType Leaf) {
          if ($All) {
            Add-Candidate $d.FullName
          } else {
            Add-Candidate (Join-Path $d.FullName 'doc')
            $profiles = Get-ChildItem -LiteralPath $d.FullName -Directory -Force -ErrorAction SilentlyContinue
            foreach ($p in $profiles) {
              if (-not (Is-ReparsePoint $p)) {
                Add-Candidate (Join-Path $p.FullName 'incremental')
              }
            }
          }
        }
        continue
      }
      $stack.Push($d.FullName)
    }
  }
}

if ($candidates.Count -eq 0) {
  Write-Host 'No Cargo compilation caches found.'
  exit 0
}

[long]$totalBytes = 0
$sized = @()
foreach ($c in $candidates) {
  [long]$b = Get-DirBytes $c
  $totalBytes += $b
  $sized += [pscustomobject]@{ Path = $c; Bytes = $b; Mb = [int][math]::Floor($b / 1MB) }
}
$totalMb = [int][math]::Floor($totalBytes / 1MB)

if ($IfOverMb -gt 0 -and $totalMb -lt $IfOverMb) {
  Write-Host "Found $($sized.Count) cache path(s) totaling $totalMb MB (< threshold $IfOverMb MB); nothing removed."
  exit 0
}

$modeLabel = if ($SkillOnly) { 'skill cache only' } elseif ($All) { 'all Cargo target\ + skill cache' } else { 'incremental/doc + skill cache' }
Write-Host "Cache cleanup ($modeLabel): $($sized.Count) path(s), ~$totalMb MB"

[long]$reclaimedBytes = 0
foreach ($entry in $sized) {
  if ($DryRun) {
    Write-Host "  [dry-run] would remove ($($entry.Mb) MB): $($entry.Path)"
  } else {
    Remove-Item -LiteralPath $entry.Path -Recurse -Force
    Write-Host "  removed ($($entry.Mb) MB): $($entry.Path)"
    $reclaimedBytes += $entry.Bytes
  }
}

if ($DryRun) {
  Write-Host "Dry-run complete. Reclaimable: ~$totalMb MB."
} else {
  $checkDir = if ($SkillOnly) { $SkillDir } else { $Root }
  $freeMb = Get-FreeDiskMb $checkDir
  $reclaimedMb = [int][math]::Floor($reclaimedBytes / 1MB)
  Write-Host "Done. Reclaimed: ~$reclaimedMb MB | Free disk: $freeMb MB."
}
