<#
.SYNOPSIS
  Variable MU Compressor - build one platform on GitHub Actions and download it.

.DESCRIPTION
  A macOS VST3/CLAP has to be linked with Apple's toolchain, and a Linux .so cannot be
  produced on Windows at all, so those two build on GitHub Actions
  (.github\workflows\build.yml). This script, dot-called by buildmac.ps1 and
  buildunix.ps1, does one platform:

    1. checks the tooling (git, the GitHub CLI, a logged-in session);
    2. checks that GitHub actually has the workflow, and **that it has this version** -
       GitHub builds what is pushed, so a tree that is not committed would build the
       previous release under the new number;
    3. starts the platform's leg (gh workflow run build.yml -f platforms=macos|linux);
    4. waits for it, and downloads the consolidated "binaries" artifact;
    5. stages it into binaries\, refreshes SHA256SUMS.txt and the site's download folder;
    6. packs the platform download.

  Nothing is uploaded. buildweb.ps1 is the last step of a release and the only one that
  publishes.

  NOTE: pure ASCII on purpose. Windows PowerShell 5.1 reads a BOMless UTF-8 script as
  ANSI, so one non-ASCII character breaks the whole file at parse time.
#>
param(
  [Parameter(Mandatory)][ValidateSet('macos', 'linux')][string]$Platform,
  [string]$Ref = '',
  [long]$RunId = 0
)

$ErrorActionPreference = 'Stop'
$Root = Split-Path -Parent $PSScriptRoot

. (Join-Path $PSScriptRoot 'release-artifacts.ps1')
. (Join-Path $PSScriptRoot 'release-packaging.ps1')

$Binaries = Join-Path $Root 'binaries'
$Downloads = Join-Path $Root 'website\dist\downloads'
$Workflow = '.github\workflows\build.yml'
$Label = if ($Platform -eq 'linux') { 'Linux' } else { 'macOS' }
$slug = Get-ProductSlug

function Step([string]$msg) { Write-Host ''; Write-Host "== $msg" -ForegroundColor Cyan }
function Fail([string]$msg) { Write-Host ''; Write-Host $msg -ForegroundColor Red; exit 1 }

function Invoke-Quiet([scriptblock]$Block) {
  # A native command's stderr becomes an ErrorRecord under 'Stop' on PowerShell 5.1, so
  # every gh call runs with 'Continue' and is judged by its exit code.
  $prev = $ErrorActionPreference
  $ErrorActionPreference = 'Continue'
  try { return (& $Block 2>&1 | Out-String) } finally { $ErrorActionPreference = $prev }
}

# --- 1. the tooling ----------------------------------------------------------
Step 'Checking the tooling'

if (-not (Get-Command git -ErrorAction SilentlyContinue)) {
  Fail 'Git was not found. Install it from https://git-scm.com/download/win and open a new terminal.'
}
if (-not (Get-Command gh -ErrorAction SilentlyContinue)) {
  Fail ("The GitHub CLI (gh) was not found. Install it once, then run 'gh auth login':`n" +
        '    winget install GitHub.cli')
}
$auth = Invoke-Quiet { & gh auth status }
if ($LASTEXITCODE -ne 0) { Fail "GitHub CLI is not logged in: run  gh auth login" }

$ownerRepo = (Invoke-Quiet { & gh repo view --json nameWithOwner --jq .nameWithOwner }).Trim()
if (-not $ownerRepo) {
  Fail 'Could not read the GitHub repository name (gh repo view). Is the "origin" remote set to the GitHub repository?'
}

$branch = $Ref
if (-not $branch) {
  $prev = $ErrorActionPreference
  $ErrorActionPreference = 'Continue'
  try { $branch = (& git -C $Root rev-parse --abbrev-ref HEAD 2>&1 | Out-String).Trim() } finally { $ErrorActionPreference = $prev }
}
if (-not $branch -or $branch -eq 'HEAD') { Fail 'Detached HEAD: check out a branch, or pass -Ref.' }
Write-Host "   $ownerRepo  branch $branch  platform $Platform"

# --- 2. GitHub must have this workflow and this version ----------------------
Step 'Checking what GitHub has'

$workflowText = Invoke-Quiet { & gh api "repos/$ownerRepo/contents/$($Workflow.Replace('\','/'))?ref=$branch" -H 'Accept: application/vnd.github.raw' }
if ($LASTEXITCODE -ne 0 -or -not $workflowText.Trim()) {
  Fail ("GitHub has no $Workflow on $branch.`n" +
        '    Run .\commit.ps1 first: GitHub builds what is pushed, not what is on disk.')
}

$version = Assert-VersionConsistent $Root
$remoteManifest = Invoke-Quiet { & gh api "repos/$ownerRepo/contents/plugin/Cargo.toml?ref=$branch" -H 'Accept: application/vnd.github.raw' }
$m = [regex]::Match($remoteManifest, '(?m)^version\s*=\s*"([^"]+)"')
if (-not $m.Success) { Fail "Could not read plugin/Cargo.toml from GitHub ($branch)." }
$remoteVersion = $m.Groups[1].Value
if ($remoteVersion -ne $version) {
  Fail ("GitHub has version $remoteVersion on $branch but this tree is $version.`n" +
        '    Run .\commit.ps1 first: this script builds the version GitHub has, and nothing else,`n' +
        '    so a Windows build and a macOS one can never carry different numbers.')
}
Write-Host "   version $version is on GitHub" -ForegroundColor Green

# --- 3. start the leg, or reuse a finished run -------------------------------
if ($RunId) {
  Step "Using run $RunId"
} else {
  Step "Starting the $Label build on GitHub"
  $start = Invoke-Quiet { & gh workflow run build.yml --ref $branch -f "platforms=$Platform" }
  if ($LASTEXITCODE -ne 0) { Fail "Could not start the workflow:`n$start" }
  # gh returns before the run is registered, so the newest dispatch run is looked up.
  Start-Sleep -Seconds 4
  $runs = Invoke-Quiet { & gh run list --workflow build.yml --branch $branch --event workflow_dispatch --limit 1 --json 'databaseId,url' }
  $parsed = $null
  try { $parsed = $runs | ConvertFrom-Json } catch { }
  if (-not $parsed -or -not $parsed.Count) { Fail 'The workflow started but no run could be found. Check the Actions tab on GitHub.' }
  $RunId = [long]$parsed[0].databaseId
  Write-Host "   run $RunId  $($parsed[0].url)"
}

Step "Waiting for run $RunId"
$watch = Invoke-Quiet { & gh run watch $RunId --exit-status --interval 30 }
if ($LASTEXITCODE -ne 0) {
  $summary = Invoke-Quiet { & gh run view $RunId }
  Write-Host $summary -ForegroundColor DarkGray
  Fail @"
The $Label build failed on GitHub. Nothing was downloaded and nothing was changed here.
    See it in full:   gh run view $RunId --log-failed
    Retry just it:    gh run rerun $RunId --failed
"@
}

# --- 4. download -------------------------------------------------------------
Step "Downloading the $Label artifact"
# **Under the project, not %TEMP%.** The unpacked artifact is tens of megabytes beside
# whatever else is in the temp folder; under target\ it is one delete away from gone.
$incoming = Join-Path $Root ("target\remote-$Platform-$RunId")
if (Test-Path $incoming) { Remove-Item $incoming -Recurse -Force -ErrorAction SilentlyContinue }
New-Item -ItemType Directory -Force -Path $incoming | Out-Null

$said = Invoke-Quiet { & gh run download $RunId --name 'binaries' --dir $incoming }
if ($LASTEXITCODE -ne 0) {
  Fail ("The 'binaries' artifact did not download from run $RunId.`n    gh said: " +
        ($said -replace "`r?`n", "`n    ") +
        "`n    By hand:  gh run download $RunId --name binaries --dir <folder>")
}

$items = @(Get-ChildItem -LiteralPath $incoming -Force)
if (-not $items.Count) { Fail "The downloaded artifact is empty ($incoming)." }

# --- 5. stage ----------------------------------------------------------------
Step "Staging into binaries\"
New-Item -ItemType Directory -Force -Path $Binaries | Out-Null
New-Item -ItemType Directory -Force -Path $Downloads | Out-Null

$staged = @()
$aside = Join-Path $Root 'target\replaced'
foreach ($item in $items) {
  if (Copy-Artifact $item.FullName $Binaries -AsideDir $aside) {
    $staged += $item.Name
  } else {
    Write-Host "  could not stage $($item.Name)" -ForegroundColor Yellow
  }
}
Write-Host ("  {0} item(s) staged: {1}" -f $staged.Count, ($staged -join ', '))

$gone = Remove-OldBinaries $Binaries $version
foreach ($n in @($gone)) { Write-Host "  removed an earlier version from binaries\: $n" -ForegroundColor DarkYellow }

# --- 6. pack and publish into the site's download folder ---------------------
Step "Packing the $Label download"

if ($Platform -eq 'macos') {
  $readme = @(
    "Variable MU Compressor $version",
    '',
    'macOS package. It holds:',
    '  - the VST3 and the CLAP bundle',
    '  - the standalone application, when the build made one',
    '',
    'VST3:  ~/Library/Audio/Plug-Ins/VST3/',
    'CLAP:  ~/Library/Audio/Plug-Ins/CLAP/',
    '',
    'The packages are not notarised. If macOS blocks one, control-click it and choose Open.',
    'The plugin is a stereo vari-mu compressor. It needs a stereo track or bus.',
    'Copyright (C) 2026 Nicolas Choukroun. All rights reserved.',
    'One licence, one person. https://variablemu.nikkoid.com/buy.html'
  )
  $zip = New-SitePackage -Product $slug -Version $version -Platform $Label `
      -Binaries $Binaries `
      -Include @(@{ Pattern = "$slug-{v}.dmg" }, @{ Pattern = "$slug-{v}.pkg" }) `
      -FromArchive @(@{ Archive = "$slug-Plugins-$Label-$version.zip"; Path = 'Variable MU Compressor.vst3' },
                     @{ Archive = "$slug-Plugins-$Label-$version.zip"; Path = 'Variable MU Compressor.clap' }) `
      -Readme $readme
} else {
  $readme = @(
    "Variable MU Compressor $version",
    '',
    'Linux package. It holds:',
    '  - the VST3 and the CLAP bundle',
    '  - the standalone application and its packages',
    '',
    'VST3:  ~/.vst3/',
    'CLAP:  ~/.clap/',
    '',
    'The plugin is a stereo vari-mu compressor. It needs a stereo track or bus.',
    'Copyright (C) 2026 Nicolas Choukroun. All rights reserved.',
    'One licence, one person. https://variablemu.nikkoid.com/buy.html'
  )
  $zip = New-SitePackage -Product $slug -Version $version -Platform $Label `
      -Binaries $Binaries `
      -Include @(@{ Pattern = "${slug}_${version}_amd64.deb" },
                 @{ Pattern = "$slug-$version-1.x86_64.rpm" },
                 @{ Pattern = "$slug*$version*.AppImage" }) `
      -FromArchive @(@{ Archive = "$slug-Plugins-$Label-$version.tar.gz"; Path = 'Variable MU Compressor.vst3' },
                     @{ Archive = "$slug-Plugins-$Label-$version.tar.gz"; Path = 'Variable MU Compressor.clap' }) `
      -Readme $readme
}

$nSums = Write-Checksums $Binaries $version
Write-Host "  SHA256SUMS.txt: $nSums file(s)"

$names = @($staged)
if ($zip) {
  Copy-Artifact $zip $Downloads -AsideDir $aside | Out-Null
  $names += (Split-Path $zip -Leaf)
}
$null = Sync-Downloads -Binaries $Binaries -Downloads $Downloads -Version $version -Only $names

if ($incoming -and (Test-Path $incoming)) {
  Remove-Item $incoming -Recurse -Force -ErrorAction SilentlyContinue
}

Step 'Done'
Write-Host ("   Variable MU Compressor {0} ({1}) is staged in binaries\ and website\dist\downloads\" -f $version, $Label) -ForegroundColor Green
Write-Host '   Nothing is published yet: .\buildweb.ps1 uploads, and it goes LAST.' -ForegroundColor Yellow
