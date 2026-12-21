<#
.SYNOPSIS
Safe lifecycle-aware Cargo compilation-cache cleaner for rust-engineering-guardrails.

.DESCRIPTION
Modes:
  default               Trim target\*\incremental, target\doc, and skill target\.
  -All                  Remove entire Cargo target\ directories under Root.
  -OlderThanDays N      Inactive target\ -> remove wholly; active target\ -> prune
                        stale entries in deps\, build\, incremental\, doc\, flycheck*,
                        and rust-analyzer older than N days.
  -BudgetGb G           LRU-evict oldest Cargo target\ directories until total <= G GB.
  -BudgetMb M           Same as -BudgetGb, in MB.
  -Sweep                Preset: -OlderThanDays 14 -BudgetGb 25.
  -IncludeCargoCache    Also clean $CARGO_HOME\registry\src and git\checkouts.

Safety: never follows reparse points/symlinks, only removes target\ beside a
Cargo.toml (except the skill's own tools\rust-guardrails\target\), and never
touches .git, sources, Cargo.toml, Cargo.lock, .rust-guardrails, or
$CARGO_HOME\{bin,credentials*,config.toml}.
#>

[CmdletBinding()]
param(
  [Parameter(Position = 0)]
  [string]$Root = '.',
  [switch]$Sweep,
  [int]$OlderThanDays = -1,
  [int]$BudgetGb = 0,
  [int]$BudgetMb = 0,
  [switch]$IncludeCargoCache,
  [switch]$All,
  [int]$IfOverMb = 0,
  [switch]$SkillOnly,
  [switch]$DryRun,
  [switch]$Help
)

$ErrorActionPreference = 'Stop'

if ($Help) {
  @'
Clean Cargo compilation caches safely with lifecycle retention and LRU budgets.

Usage:
  .\clean-cache.ps1 [Root] [options]

Options:
  -Sweep                Preset: -OlderThanDays 14 -BudgetGb 25
  -OlderThanDays <N>    Inactive Cargo target\ (>= N days old): remove entirely.
                        Active Cargo target\: prune stale entries in deps\, build\,
                        incremental\, doc\, flycheck*, and rust-analyzer.
  -BudgetGb <GB>        LRU-evict oldest Cargo target\ directories until total <= GB.
  -BudgetMb <MB>        Same as -BudgetGb, in MB.
  -IncludeCargoCache    Also clean $CARGO_HOME\registry\src and git\checkouts.
  -All                  Remove entire Cargo target\ directories under Root.
  -IfOverMb <MB>        Only delete if total discovered cache size >= MB.
  -SkillOnly            Clean only the skill's tools\rust-guardrails\target\.
  -DryRun               Show planned removals, LRU evictions, and MB without deleting.
  -Help                 Show this help
'@ | Write-Host
  exit 0
}

if ($IfOverMb -lt 0) { throw '-IfOverMb must be a non-negative integer.' }
if ($BudgetGb -lt 0) { throw '-BudgetGb must be >= 0.' }
if ($BudgetMb -lt 0) { throw '-BudgetMb must be >= 0.' }
if ($BudgetGb -gt 0 -and $BudgetMb -eq 0) { $BudgetMb = $BudgetGb * 1024 }

if ($Sweep) {
  if ($OlderThanDays -lt 0) { $OlderThanDays = 14 }
  if ($BudgetMb -eq 0) { $BudgetMb = 25 * 1024 }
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

function Is-ReparsePoint {
  param([System.IO.FileSystemInfo]$Item)
  return [bool]($Item.Attributes -band [System.IO.FileAttributes]::ReparsePoint)
}

function Get-DirBytes {
  param([string]$Path)
  if (-not (Test-Path -LiteralPath $Path)) { return [long]0 }
  $item = Get-Item -LiteralPath $Path -Force
  if (-not $item.PSIsContainer) { return [long]$item.Length }
  $sum = (Get-ChildItem -LiteralPath $Path -Recurse -File -Force -ErrorAction SilentlyContinue | Measure-Object -Property Length -Sum).Sum
  if (-not $sum) { return [long]0 }
  return [long]$sum
}

function Get-LatestMtimeUtc {
  param([string]$Path)
  $item = Get-Item -LiteralPath $Path -Force
  $latest = $item.LastWriteTimeUtc
  if ($item.PSIsContainer) {
    $stack = New-Object System.Collections.Generic.Stack[object]
    $stack.Push(@{ Path = $Path; Depth = 0 })
    while ($stack.Count -gt 0) {
      $cur = $stack.Pop()
      if ($cur.Depth -ge 3) { continue }
      $children = Get-ChildItem -LiteralPath $cur.Path -Force -ErrorAction SilentlyContinue
      foreach ($ch in $children) {
        if (Is-ReparsePoint $ch) { continue }
        if ($ch.LastWriteTimeUtc -gt $latest) { $latest = $ch.LastWriteTimeUtc }
        if ($ch.PSIsContainer -and ($cur.Depth + 1) -lt 3) {
          $stack.Push(@{ Path = $ch.FullName; Depth = $cur.Depth + 1 })
        }
      }
    }
  }
  return $latest
}

function Get-FreeDiskMb {
  param([string]$Path)
  try {
    $qual = Split-Path -Qualifier (Resolve-Path -LiteralPath $Path).Path
    if (-not $qual) { return 0 }
    return [int][math]::Floor([System.IO.DriveInfo]::new($qual).AvailableFreeSpace / 1MB)
  } catch {
    return 0
  }
}

$cutoffUtc = if ($OlderThanDays -ge 0) { (Get-Date).ToUniversalTime().AddDays(-$OlderThanDays) } else { $null }
$actions = New-Object System.Collections.Generic.List[object]
$fullTargets = New-Object System.Collections.Generic.HashSet[string]([System.StringComparer]::OrdinalIgnoreCase)

function Test-UnderFullTarget {
  param([string]$Path)
  foreach ($ft in $fullTargets) {
    if ($Path.Equals($ft, [System.StringComparison]::OrdinalIgnoreCase)) { return $true }
    if ($Path.StartsWith($ft.TrimEnd('\') + '\', [System.StringComparison]::OrdinalIgnoreCase)) { return $true }
  }
  return $false
}

function Add-Action {
  param([string]$Reason, [string]$Path)
  if (-not (Test-Path -LiteralPath $Path)) { return }
  $item = Get-Item -LiteralPath $Path -Force
  if (Is-ReparsePoint $item) { return }
  if (Test-UnderFullTarget $Path) { return }
  foreach ($existing in $actions) {
    if ($existing.Path.Equals($Path, [System.StringComparison]::OrdinalIgnoreCase)) { return }
  }
  [long]$b = Get-DirBytes $Path
  $actions.Add([pscustomobject]@{
    Reason = $Reason
    Bytes  = $b
    Mb     = [int][math]::Floor($b / 1MB)
    Path   = $Path
  })
  if ($Reason -in @('full-target', 'inactive-target', 'lru-evict')) {
    [void]$fullTargets.Add($Path)
  }
}

Add-Action -Reason 'skill-cache' -Path $SkillTarget

$cargoTargets = New-Object System.Collections.Generic.List[string]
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
        if (Test-Path -LiteralPath (Join-Path $current 'Cargo.toml') -PathType Leaf) {
          $cargoTargets.Add($d.FullName)
        }
        continue
      }
      $stack.Push($d.FullName)
    }
  }
}

# Pass 1: --all, age-based retention, or default incremental/doc trim.
foreach ($tdir in $cargoTargets) {
  if ($All) {
    Add-Action -Reason 'full-target' -Path $tdir
  } elseif ($cutoffUtc) {
    $lm = Get-LatestMtimeUtc $tdir
    if ($lm -lt $cutoffUtc) {
      Add-Action -Reason 'inactive-target' -Path $tdir
    } else {
      $docDir = Join-Path $tdir 'doc'
      if ((Test-Path -LiteralPath $docDir -PathType Container) -and (Get-LatestMtimeUtc $docDir) -lt $cutoffUtc) {
        Add-Action -Reason 'stale-doc' -Path $docDir
      }
      $extraDirs = Get-ChildItem -LiteralPath $tdir -Directory -Force -ErrorAction SilentlyContinue |
        Where-Object { -not (Is-ReparsePoint $_) -and ($_.Name -like 'flycheck*' -or $_.Name -eq 'rust-analyzer') }
      foreach ($ed in $extraDirs) {
        if ((Get-LatestMtimeUtc $ed.FullName) -lt $cutoffUtc) {
          Add-Action -Reason 'stale-ide-cache' -Path $ed.FullName
        }
      }
      $profiles = Get-ChildItem -LiteralPath $tdir -Directory -Force -ErrorAction SilentlyContinue
      foreach ($p in $profiles) {
        if (Is-ReparsePoint $p) { continue }
        foreach ($sub in @('deps', 'build', 'incremental')) {
          $subDir = Join-Path $p.FullName $sub
          if (-not (Test-Path -LiteralPath $subDir -PathType Container)) { continue }
          $subItems = Get-ChildItem -LiteralPath $subDir -Force -ErrorAction SilentlyContinue
          foreach ($si in $subItems) {
            if (Is-ReparsePoint $si) { continue }
            if ($si.LastWriteTimeUtc -lt $cutoffUtc) {
              Add-Action -Reason "stale-$sub" -Path $si.FullName
            }
          }
        }
      }
    }
  } elseif ($BudgetMb -eq 0) {
    Add-Action -Reason 'doc' -Path (Join-Path $tdir 'doc')
    $profiles = Get-ChildItem -LiteralPath $tdir -Directory -Force -ErrorAction SilentlyContinue
    foreach ($p in $profiles) {
      if (-not (Is-ReparsePoint $p)) {
        Add-Action -Reason 'incremental' -Path (Join-Path $p.FullName 'incremental')
      }
    }
  }
}

# Pass 2: optional LRU budget across remaining Cargo target\ directories.
if (-not $SkillOnly -and -not $All -and $BudgetMb -gt 0) {
  [long]$budgetBytes = [long]$BudgetMb * 1MB
  [long]$remTotal = 0
  $lruList = New-Object System.Collections.Generic.List[object]
  foreach ($tdir in $cargoTargets) {
    if (Test-UnderFullTarget $tdir) { continue }
    [long]$fullBytes = Get-DirBytes $tdir
    [long]$prunedBytes = 0
    $prefix = $tdir.TrimEnd('\') + '\'
    foreach ($a in $actions) {
      if ($a.Path.StartsWith($prefix, [System.StringComparison]::OrdinalIgnoreCase)) {
        $prunedBytes += $a.Bytes
      }
    }
    [long]$remBytes = [math]::Max([long]0, $fullBytes - $prunedBytes)
    $remTotal += $remBytes
    $lruList.Add([pscustomobject]@{
      MtimeUtc = Get-LatestMtimeUtc $tdir
      RemBytes = $remBytes
      Path     = $tdir
    })
  }

  if ($remTotal -gt $budgetBytes) {
    $sorted = $lruList | Sort-Object -Property MtimeUtc
    foreach ($entry in $sorted) {
      if ($remTotal -le $budgetBytes) { break }
      $prefix = $entry.Path.TrimEnd('\') + '\'
      for ($i = $actions.Count - 1; $i -ge 0; $i--) {
        if ($actions[$i].Path.StartsWith($prefix, [System.StringComparison]::OrdinalIgnoreCase)) {
          $actions.RemoveAt($i)
        }
      }
      Add-Action -Reason 'lru-evict' -Path $entry.Path
      $remTotal -= $entry.RemBytes
    }
  }
}

# Pass 3: optional global Cargo cache cleanup.
if ($IncludeCargoCache) {
  $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
  foreach ($sub in @('registry\src', 'git\checkouts')) {
    $base = Join-Path $cargoHome $sub
    if (-not (Test-Path -LiteralPath $base -PathType Container)) { continue }
    $baseItem = Get-Item -LiteralPath $base -Force
    if (Is-ReparsePoint $baseItem) { continue }
    if ($cutoffUtc) {
      $buckets = Get-ChildItem -LiteralPath $base -Directory -Force -ErrorAction SilentlyContinue
      foreach ($bucket in $buckets) {
        if (Is-ReparsePoint $bucket) { continue }
        $entries = Get-ChildItem -LiteralPath $bucket.FullName -Directory -Force -ErrorAction SilentlyContinue
        foreach ($e in $entries) {
          if (-not (Is-ReparsePoint $e) -and (Get-LatestMtimeUtc $e.FullName) -lt $cutoffUtc) {
            Add-Action -Reason 'cargo-cache-stale' -Path $e.FullName
          }
        }
      }
    } else {
      Add-Action -Reason 'cargo-cache' -Path $base
    }
  }
}

if ($actions.Count -eq 0) {
  Write-Host 'No matching Cargo compilation caches to clean.'
  exit 0
}

[long]$totalBytes = 0
foreach ($a in $actions) { $totalBytes += $a.Bytes }
$totalMb = [int][math]::Floor($totalBytes / 1MB)

if ($IfOverMb -gt 0 -and $totalMb -lt $IfOverMb) {
  Write-Host "Found $($actions.Count) cache item(s) totaling $totalMb MB (< threshold $IfOverMb MB); nothing removed."
  exit 0
}

$modeLabel = if ($Sweep) { "sweep (older-than=${OlderThanDays}d, budget=${BudgetMb}MB)" }
  elseif ($SkillOnly) { 'skill cache only' }
  elseif ($All) { 'all Cargo target\ + skill cache' }
  elseif ($OlderThanDays -ge 0 -and $BudgetMb -gt 0) { "older-than=${OlderThanDays}d + LRU budget=${BudgetMb}MB" }
  elseif ($OlderThanDays -ge 0) { "older-than=${OlderThanDays}d" }
  elseif ($BudgetMb -gt 0) { "LRU budget=${BudgetMb}MB" }
  else { 'incremental/doc + skill cache' }

Write-Host "Cache cleanup ($modeLabel): $($actions.Count) item(s), ~$totalMb MB"

[long]$reclaimedBytes = 0
foreach ($a in $actions) {
  if ($DryRun) {
    Write-Host "  [dry-run] [$($a.Reason)] would remove ($($a.Mb) MB): $($a.Path)"
  } else {
    Remove-Item -LiteralPath $a.Path -Recurse -Force
    Write-Host "  [$($a.Reason)] removed ($($a.Mb) MB): $($a.Path)"
    $reclaimedBytes += $a.Bytes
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
exit 0
