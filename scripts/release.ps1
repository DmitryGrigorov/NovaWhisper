# Build the portable Windows release: one executable, no installer.
#
#   scripts\release.ps1                 # test, build, copy to release\NovaWhisper-<version>.exe
#                                       # and pack release\NovaWhisper-<version>-windows.zip
#   scripts\release.ps1 -SkipTests      # build and pack only
#   scripts\release.ps1 -NoPackage      # only the small exe, no zip
#   scripts\release.ps1 -Publish        # also create the GitHub release v<version>
#
# The zip is the ready-to-run package: NovaWhisper.exe plus the frozen speech
# engine (whispr-gateway folder) side by side, so the PC needs no Python.
# Build the engine first with scripts\build-gateway.ps1.
#
# The version comes from [workspace.package] in Cargo.toml - bump it there
# before a release. The executable carries the gateway sources; on a PC
# without a gateway the app unpacks them and shows the local-models guide.
# release\ is not in git. -Publish needs the gh CLI and a notes file
# (default release\notes-<version>.md, written in English).
param(
  [switch]$SkipTests,
  [switch]$Publish,
  [switch]$NoPackage,
  [string]$NotesFile
)
$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
Set-Location $repo

function Invoke-Checked {
  param([string]$What, [scriptblock]$Command)
  & $Command
  if ($LASTEXITCODE -ne 0) { throw "$What failed (exit code $LASTEXITCODE)" }
}

$cargoToml = Get-Content (Join-Path $repo "Cargo.toml") -Raw
if ($cargoToml -notmatch '(?ms)^\[workspace\.package\].*?^version\s*=\s*"([^"]+)"') {
  throw "No version under [workspace.package] in Cargo.toml"
}
$version = $Matches[1]
$tag = "v$version"

if (-not $SkipTests) {
  Invoke-Checked "Rust tests" { cargo test --workspace }
  $python = Join-Path $repo "server\gateway\.venv\Scripts\python.exe"
  Push-Location (Join-Path $repo "server\gateway")
  try { Invoke-Checked "Gateway tests" { & $python -m pytest -q } } finally { Pop-Location }
}

$running = Get-Process whispr-desktop -ErrorAction SilentlyContinue |
  Where-Object { $_.Path -eq (Join-Path $repo "target\release\whispr-desktop.exe") }
if ($running) {
  throw "target\release\whispr-desktop.exe is running (PID $($running.Id -join ', ')). Quit it from the tray, then run this again."
}

Invoke-Checked "Release build" { cargo build --release -p whispr-desktop }

$outDir = Join-Path $repo "release"
New-Item -ItemType Directory -Force $outDir | Out-Null
$asset = Join-Path $outDir "NovaWhisper-$version.exe"
Copy-Item (Join-Path $repo "target\release\whispr-desktop.exe") $asset -Force
$sizeMb = [math]::Round((Get-Item $asset).Length / 1MB, 1)
Write-Host ""
Write-Host "Built $asset ($sizeMb MB)"

# Ready-to-run package: the app finds whispr-gateway next to its own exe.
$assets = @($asset)
if (-not $NoPackage) {
  $sidecar = Join-Path $repo "apps\desktop\src-tauri\gateway\whispr-gateway"
  if (-not (Test-Path (Join-Path $sidecar "whispr-gateway.exe"))) {
    throw "No speech engine in $sidecar - run scripts\build-gateway.ps1 first, or pass -NoPackage."
  }
  $package = Join-Path $outDir "NovaWhisper-$version-windows.zip"
  $stageDir = Join-Path $env:TEMP "NovaWhisper-$version-windows"
  if (Test-Path $stageDir) { Remove-Item -Recurse -Force $stageDir }
  New-Item -ItemType Directory $stageDir | Out-Null
  Copy-Item $asset (Join-Path $stageDir "NovaWhisper.exe")
  Copy-Item -Recurse $sidecar (Join-Path $stageDir "whispr-gateway")
  if (Test-Path $package) { Remove-Item $package }
  # bsdtar in Windows 10+ writes a zip for the .zip suffix; Compress-Archive
  # is slow and limited for files this size.
  Invoke-Checked "Zip" { tar.exe -a -c -f $package -C $stageDir NovaWhisper.exe whispr-gateway }
  Remove-Item -Recurse -Force $stageDir
  $zipMb = [math]::Round((Get-Item $package).Length / 1MB)
  Write-Host "Built $package ($zipMb MB)"
  if ((Get-Item $package).Length -ge 2GB) { throw "$package is over the 2 GB limit of a GitHub release file." }
  $assets += $package
}

if (-not $Publish) {
  Write-Host "To publish: scripts\release.ps1 -SkipTests -Publish   (creates GitHub release $tag)"
  return
}

if (-not $NotesFile) { $NotesFile = Join-Path $outDir "notes-$version.md" }
if (-not (Test-Path $NotesFile)) { throw "Release notes not found: $NotesFile" }
if (git status --porcelain) { throw "Uncommitted changes - commit and push before publishing." }
Invoke-Checked "Fetch" { git fetch origin --quiet }
$head = git rev-parse HEAD
git merge-base --is-ancestor $head origin/main
if ($LASTEXITCODE -ne 0) { throw "HEAD is not on origin/main - merge and push before publishing." }

Invoke-Checked "GitHub release" {
  gh release create $tag @assets --title $version --notes-file $NotesFile --target $head
}
Write-Host "Published $tag"
