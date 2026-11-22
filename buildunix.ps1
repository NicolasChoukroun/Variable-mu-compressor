<#
.SYNOPSIS
  Variable MU Compressor - build the LINUX version on GitHub Actions and download it
  into binaries\ and website\dist\downloads\.

.DESCRIPTION
  A Linux .so cannot be produced on Windows, so the build runs on GitHub Actions
  (.github\workflows\build.yml). This script starts the "linux" leg, waits for it, and
  downloads the standalone binary, the VST3 and CLAP bundles, the .deb, .rpm and AppImage
  into binaries\, then refreshes SHA256SUMS.txt and website\dist\downloads\. The shared
  logic is in scripts\build-remote.ps1 (also used by buildmac.ps1).

  GitHub builds what is pushed: run .\commit.ps1 first. This script builds the version
  buildwin.ps1 made and nothing else: it stops when the files in this folder disagree
  with each other, or when the pushed version is not the one on disk.

  What you need once: the project on GitHub, the workflow at
  .github\workflows\build.yml (pushed), and the GitHub CLI logged in (gh auth login).

.PARAMETER Ref
  Branch or tag to build on GitHub (default: the current branch).

.PARAMETER RunId
  Do not start a build: download and stage an ALREADY-finished run.

.EXAMPLE
  .\buildunix.ps1
  .\buildunix.ps1 -Ref v0.1.0
  .\buildunix.ps1 -RunId 43200432316
#>
param([string]$Ref = '', [long]$RunId = 0)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'scripts\release-artifacts.ps1')
if (Assert-Elevated $PSCommandPath $PSBoundParameters) { exit }

$fwd = @{ Platform = 'linux' }
if ($Ref) { $fwd.Ref = $Ref }
if ($RunId) { $fwd.RunId = $RunId }
& (Join-Path $PSScriptRoot 'scripts\build-remote.ps1') @fwd
exit $LASTEXITCODE
