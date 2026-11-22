<#
.SYNOPSIS
  Variable MU Compressor - build the macOS version on GitHub Actions and download it
  into binaries\ and website\dist\downloads\.

.DESCRIPTION
  A macOS VST3/CLAP has to be linked with Apple's toolchain, so the build runs on GitHub
  Actions (.github\workflows\build.yml). This script starts the "macos" leg, waits for
  it, downloads the bundles into binaries\, then refreshes SHA256SUMS.txt and
  website\dist\downloads\. The shared logic is in scripts\build-remote.ps1 (also used by
  buildunix.ps1).

  GitHub builds what is pushed: run .\commit.ps1 first. This script builds the version
  buildwin.ps1 made and nothing else: it stops when the files in this folder disagree
  with each other, or when the pushed version is not the one on disk.

  What you need once: the project on GitHub, the workflow at
  .github\workflows\build.yml (pushed), and the GitHub CLI logged in (gh auth login).

.PARAMETER Ref
  Branch or tag to build on GitHub (default: the current branch).

.PARAMETER RunId
  Do not start a build: download and stage an ALREADY-finished run. Use it when a run
  went green on GitHub but the files never arrived here.

.EXAMPLE
  .\buildmac.ps1
  .\buildmac.ps1 -Ref v0.1.0
  .\buildmac.ps1 -RunId 43200432316
#>
param([string]$Ref = '', [long]$RunId = 0)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'scripts\release-artifacts.ps1')
if (Assert-Elevated $PSCommandPath $PSBoundParameters) { exit }

$fwd = @{ Platform = 'macos' }
if ($Ref) { $fwd.Ref = $Ref }
if ($RunId) { $fwd.RunId = $RunId }
& (Join-Path $PSScriptRoot 'scripts\build-remote.ps1') @fwd
exit $LASTEXITCODE
