<#
.SYNOPSIS
  Variable MU Compressor - build the Windows plugin (VST3 + CLAP), the app, stage it,
  and install it for this machine.

.DESCRIPTION
  One script, no hidden steps:

    0. reads the workspace's real target directory from `cargo metadata`, because the
       Cargo.toml at the root is a workspace and every member's artifacts land in one
       folder at the *workspace* root - reading plugin\target\ is how a stale exe once
       shipped;
    0b. patch-bumps the version (0.1.7 -> 0.1.8) and writes it into every file that
       carries it, BEFORE anything compiles;
    1. builds the panel: ui\ runs tsc and esbuild, then tools\assemble_ui.mjs inlines
       it into plugin\src\ui.html, which the binary embeds with include_str!;
    2. runs the workspace's tests (engine, plugin; -SkipTests to skip);
    3. builds the cdylib and bundles it with `cargo nih-plug bundle`, which produces
       the two bundles a host understands:
           Variable MU Compressor.vst3\Contents\x86_64-win\Variable MU Compressor.vst3
           Variable MU Compressor.clap
    3b. builds the desktop app with Tauri;
    3c. compiles the installer with NSIS, if makensis can be found;
    4. checks the panel really is embedded and that nothing staged is older than it;
    5. closes a running copy of the app - it holds a lock on its own exe - then copies
       the exe, the bundles and the installer into binaries\, zips the plugins, and
       writes SHA256SUMS.txt;
    6. installs the VST3 and the CLAP for this machine (unless -NoPluginInstall),
       asking Windows for the one elevation prompt that Program Files needs.

  **The bundle names contain spaces**, because that is the product's name and what a
  host shows. The *downloads* use the slug (VariableMUCompressor-<v>-Windows.zip),
  because a file name with spaces in it breaks a URL, a shell command and every "save
  as" dialog at once.

  NOTE: this file is deliberately pure ASCII. Windows PowerShell 5.1 reads a BOMless
  UTF-8 script as ANSI, so an em dash in a string breaks the whole script.

.PARAMETER SkipTests
  Do not run the tests (a fast loop only; never for a build that ships).

.PARAMETER NoBump
  Keep the version as it is instead of patch-bumping it (a rebuild of the same number).

.PARAMETER NoBuild
  Bump and synchronise the version, then stop. For repairing a tree whose files disagree.

.PARAMETER Clean
  Remove binaries\ and the workspace's target\ first (a full rebuild).

.PARAMETER NoPluginInstall
  Do not copy the VST3 into Program Files\Common Files\VST3.

.PARAMETER SkipInstall
  Fail instead of installing the nih-plug bundler when it is missing.

.PARAMETER NoInstaller
  Skip the NSIS installer.

.PARAMETER NoApp
  Skip the Tauri desktop app.

.EXAMPLE
  .\buildwin.ps1 -SkipTests -NoPluginInstall
#>
param(
  [switch]$SkipTests, [switch]$Clean, [switch]$NoPluginInstall, [switch]$SkipInstall,
  [switch]$NoInstaller, [switch]$NoBump, [switch]$NoBuild, [switch]$NoApp
)

$ErrorActionPreference = 'Stop'

$root = $PSScriptRoot
$crate = Join-Path $root 'plugin'
$binaries = Join-Path $root 'binaries'
$downloads = Join-Path $root 'website\dist\downloads'

# Every function that reads or writes the version, and the purge that keeps one version
# on disk, is shared with buildmac/buildunix and commit.ps1.
. (Join-Path $root 'scripts\release-artifacts.ps1')

# The commit the plugin's Cargo.toml pins. The bundler must be the same one, or it reads
# the binary's formats with different rules than the ones it was built by.
$rev = 'de421011f41a6d10fc8c7a6084e4f4dee0143683'

function Fail($msg) {
  Write-Host ''
  Write-Host $msg -ForegroundColor Red
  exit 1
}

function Step($msg) {
  Write-Host ''
  Write-Host $msg -ForegroundColor Cyan
}

<#
.SYNOPSIS
  The running copies of the app that this build owns.

.DESCRIPTION
  Only processes whose exe lives under the project. A version installed elsewhere does
  not hold a lock on anything being replaced here, and closing it for a build's
  convenience would be rude - the player may be listening through it.
#>
function Get-OwnedApp {
  # **Both names, because they differ.** Tauri names the exe after `productName`
  # ("Variable MU Compressor"); the cargo package name is only the fallback that
  # `buildwin` looks for when Tauri sanitises it. Filtering on one of them leaves the
  # other running, and the lock surfaces later as "Access is denied" during staging.
  $names = @($script:ProductName, 'variablemu')
  @(Get-Process -Name $names -ErrorAction SilentlyContinue | Where-Object {
    try { $_.Path -and $_.Path.StartsWith($root, [System.StringComparison]::OrdinalIgnoreCase) }
    catch { $false }
  })
}

<#
.SYNOPSIS
  Stop those copies, giving each a moment to close itself first.
#>
function Stop-RunningApp {
  $procs = @(Get-OwnedApp)
  if ($procs.Count -eq 0) { return $true }

  Write-Host ("  closing the running app in the project ({0} window(s))" -f $procs.Count) -ForegroundColor Yellow
  $procs | ForEach-Object { $_.CloseMainWindow() | Out-Null }
  for ($i = 0; $i -lt 24; $i++) {
    if (@(Get-OwnedApp).Count -eq 0) { return $true }
    Start-Sleep -Milliseconds 250
  }

  @(Get-OwnedApp) | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 500
  return (@(Get-OwnedApp).Count -eq 0)
}

# --- cargo, wherever it is ---------------------------------------------------
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
  $cargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
  if (Test-Path (Join-Path $cargoBin 'cargo.exe')) { $env:Path = "$cargoBin;$env:Path" }
}
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
  Fail "Rust (cargo) was not found. Install it and open a NEW window:`n    winget install Rustlang.Rustup"
}
$cargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
if (Test-Path $cargoBin) { $env:Path = "$cargoBin;$env:Path" }

# --- 0. where cargo actually writes -----------------------------------------
#
# **Not `plugin\target`.** The Cargo.toml at the root is a workspace whose members are
# engine, plugin and src-tauri, and cargo puts every artifact of a workspace member in
# one target directory at the *workspace* root. Reading plugin\target\ still holds the
# artifacts of the last build from before the workspace existed - so a build succeeds,
# writes a fresh exe into target\release, and the script stages the old one.
#
# `cargo metadata` is the authority: it answers with the directory cargo will really
# use, including a CARGO_TARGET_DIR or a config file, and it is one call.
$target = Join-Path $root 'target'
Push-Location $root
# **Not `ConvertFrom-Json`, and not with $ErrorActionPreference = 'Stop'.** cargo writes
# its warnings to stderr, and PowerShell 5.1 turns a native command's stderr into an
# ErrorRecord that the script-wide 'Stop' preference then throws on - so the probe would
# fail every time and the fallback would silently take over. The JSON is scanned
# directly instead, with stderr merged in, which cannot throw.
$prevEap = $ErrorActionPreference
$ErrorActionPreference = 'Continue'
try {
  $raw = (& cargo metadata --no-deps --format-version 1 --quiet 2>&1 | Out-String)
  $hit = [regex]::Match($raw, '"target_directory"\s*:\s*"((?:[^"\\]|\\.)*)"')
  if ($hit.Success) {
    $found = [regex]::Unescape($hit.Groups[1].Value)
    if (Test-Path -LiteralPath $found) { $target = $found }
  }
} finally {
  $ErrorActionPreference = $prevEap
  Pop-Location
}

# --- 0b. the version ---------------------------------------------------------
#
# **Before anything is compiled**, because the number goes into the binary, the
# installer's name, the panel's label and the bundle's metadata. Bumping after the build
# is how a release ships files named 0.1.7 that open their About box on 0.1.6.
Step '=== Version'
if ($NoBump) {
  $version = Get-AppVersion $root
  Write-Host "  version $version kept (-NoBump)" -ForegroundColor Yellow
} else {
  $previous = Get-AppVersion $root
  $bump = Invoke-VersionBump $root
  $version = $bump.To
  Write-Host ("  {0} -> {1}" -f $bump.From, $bump.To) -ForegroundColor Green
  Write-Host ("  written to: {0}" -f ($bump.Changed -join ', '))
  if ($bump.Changed.Count -eq 0) {
    Fail ("The version could not be written anywhere; plugin\Cargo.toml said $previous.`n" +
          '    Check that the files in scripts\release-artifacts.ps1 still exist.')
  }
}

# The generated files inherit the label, so they are rebuilt after the bump - and this is
# also the check that no carrier was left at the old number by a failed run.
$label = Assert-VersionConsistent $root
if ($label -ne $version) { Fail "The version reads $version but the tree says $label; run .\buildwin.ps1 -NoBuild." }

# --- 1. the panel ------------------------------------------------------------
Step '=== Building the panel'

$node = Get-Command node -ErrorAction SilentlyContinue
if (-not $node) {
  Fail ("Node.js was not found (it compiles the TypeScript panel).`n" +
        "    winget install OpenJS.NodeJS.LTS    then open a NEW window.")
}
$uiDir = Join-Path $root 'ui'
if (-not (Test-Path (Join-Path $uiDir 'node_modules'))) {
  Write-Host '  npm install (one time)...'
  Push-Location $uiDir
  try { npm install --no-audit --no-fund } finally { Pop-Location }
  if ($LASTEXITCODE -ne 0) { Fail 'npm install failed in ui\.' }
}
Push-Location $uiDir
try {
  # `npm run build` = tsc --noEmit && esbuild && node tools\assemble_ui.mjs
  npm run build
  $code = $LASTEXITCODE
} finally { Pop-Location }
if ($code -ne 0) { Fail 'The panel could not be built (see the TypeScript error above).' }

if ($NoBuild) {
  Step "Done (-NoBuild): the tree is at version $version"
  Get-VersionReport $root | ForEach-Object { Write-Host ("  {0,-40} {1}" -f $_.File, $_.Version) }
  exit 0
}

# --- 1b. assets a compiler reads ---------------------------------------------
#
# **Checked here, because they are otherwise discovered mid-compile.** `cargo test`
# builds src-tauri as well as the engine, and tauri-build's *build script* refuses to
# finish without a Windows resource icon - it looks for a `.ico` among `bundle.icon`
# and then for `icons\icon.ico`, and stops the whole workspace with
# "`icons/icon.ico` not found". Every crate compiled before it has already been paid
# for by then, so the name is worth checking first.
$needed = @(
  @{ Path = 'src-tauri\icons\icon.ico'; Why = 'tauri-build writes the app''s icon resource from it' }
)
foreach ($n in $needed) {
  $p = Join-Path $root $n.Path
  if (-not (Test-Path -LiteralPath $p)) {
    Fail ("{0} is missing - {1}.`n    Make it from the panel icon: npx tauri icon src-tauri\icons\icon.png" -f $n.Path, $n.Why)
  }
}

# **No resource-carrying crate may be a dependency of the app.** Every crate in the
# workspace except `core` emits a Windows VERSION resource from its build script, and
# cargo passes a build script's link instructions into every binary that links the
# crate. The app has a resource of its own (tauri-build, for the icon and version), so
# a second one stops the link at the very end with
# "CVTRES : fatal error CVT1100: duplicate resource. type:VERSION" - after the whole
# workspace has compiled. This is the check that turns that into a two-second failure.
$appManifest = Join-Path $root 'src-tauri\Cargo.toml'
if (Test-Path -LiteralPath $appManifest) {
  $appText = Get-Content -LiteralPath $appManifest -Raw -Encoding UTF8
  foreach ($m in [regex]::Matches($appText, '(?m)^\s*(variablemu-[a-z]+)\s*=')) {
    $dep = $m.Groups[1].Value
    $dir = Join-Path $root ($dep.Substring('variablemu-'.Length))
    if (Test-Path -LiteralPath (Join-Path $dir 'build.rs')) {
      Fail ("src-tauri depends on {0}, which compiles a Windows resource.`n    cargo would link that resource into the app beside tauri-build's own, and the link stops with CVT1100.`n    What the app needs must live in a crate with no build script - see core\." -f $dep)
    }
  }
}

# --- 2. tests ----------------------------------------------------------------
# On by default: a build that skips them ships a broken engine without anyone seeing it.
if (-not $SkipTests) {
  Step '=== Tests (engine, plugin)'
  Push-Location $root
  try { cargo test --release --workspace } finally { Pop-Location }
  if ($LASTEXITCODE -ne 0) { Fail 'The tests failed (see above). -SkipTests builds anyway, for a local loop only.' }
} else {
  Write-Host '  Tests skipped (-SkipTests).' -ForegroundColor Yellow
}

# --- 3. the bundler ----------------------------------------------------------
if (-not (Get-Command cargo-nih-plug -ErrorAction SilentlyContinue)) {
  if ($SkipInstall) {
    Fail "cargo-nih-plug is not installed. Run without -SkipInstall, or install it with:`n    cargo install cargo-nih-plug --git https://github.com/robbert-vdh/nih-plug.git --rev $rev"
  }
  Step 'Installing the nih-plug bundler (one time, a couple of minutes)...'
  cargo install cargo-nih-plug --git https://github.com/robbert-vdh/nih-plug.git --rev $rev
  if ($LASTEXITCODE -ne 0) { Fail 'Could not install cargo-nih-plug (is there network access?).' }
  if (Test-Path $cargoBin) { $env:Path = "$cargoBin;$env:Path" }
  if (-not (Get-Command cargo-nih-plug -ErrorAction SilentlyContinue)) {
    Fail 'cargo-nih-plug installed but is not on the PATH. Open a new window and run the build again.'
  }
}

if ($Clean) {
  if (-not (Stop-RunningApp)) {
    Fail "The app is running and could not be closed, so binaries\ cannot be removed.`n    Close it by hand and run the build again."
  }
  foreach ($d in @($binaries, $target)) {
    if (Test-Path $d) { Remove-Item $d -Recurse -Force }
  }
}

Step '=== Building the VST3 and CLAP plugins (release)'
# **The output directory is emptied first.** The bundler rewrites the module inside an
# existing bundle without touching the bundle *folder*, so the folder keeps the timestamp
# of the build that first made it - and a freshness check against it would read the wrong
# clock. Emptying first means everything that appears afterwards is this build's output.
$bundled = Join-Path $target 'bundled'
if (Test-Path $bundled) {
  try { Remove-Item $bundled -Recurse -Force -ErrorAction Stop } catch {
    Fail ("$bundled could not be cleared, so the plugin cannot be rebuilt: $($_.Exception.Message)`n" +
          '    A DAW probably has the plugin open. Close it and run the build again.')
  }
}
Push-Location $root
try {
  cargo nih-plug bundle variablemu-plugin --release
  $code = $LASTEXITCODE
} finally { Pop-Location }
if ($code -ne 0) {
  Fail ("The plugin build failed (exit $code).`n" +
        "Most common cause: the Visual Studio C++ Build Tools are missing:`n" +
        "    winget install Microsoft.VisualStudio.2022.BuildTools --override `"--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended`"")
}

# The bundler names a bundle after the *product* (bundler.toml's `name`), not after the
# package, so the name is discovered rather than assumed - a hardcoded name silently
# finds the stale bundle left by an older build and ships it. A VST3 bundle is a
# directory and a CLAP is a file, so each is asked for by kind.
function Find-Bundle([string] $dir, [string] $filter, [switch]$File) {
  if (-not (Test-Path -LiteralPath $dir)) { return $null }
  Get-ChildItem -LiteralPath $dir -Filter $filter -ErrorAction SilentlyContinue |
    Where-Object { if ($File) { -not $_.PSIsContainer } else { $_.PSIsContainer } } |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1
}
$vst3 = Find-Bundle $bundled '*.vst3'
$clap = Find-Bundle $bundled '*.clap' -File
if (-not $vst3) { Fail "The bundler produced no .vst3 (looked in $bundled)." }
if (-not $clap) { Fail "The bundler produced no .clap (looked in $bundled)." }

# The module inside the VST3 bundle. Its name follows the bundle's, but it is found the
# same way rather than spelled out.
$vst3Dll = Get-ChildItem -LiteralPath (Join-Path $vst3.FullName 'Contents\x86_64-win') -File -ErrorAction SilentlyContinue |
           Where-Object { $_.Extension -eq '.vst3' } | Select-Object -First 1
if (-not $vst3Dll) { Fail "The VST3 bundle has no module in Contents\x86_64-win ($($vst3.FullName))." }

# **A stale bundle is worse than no bundle here.** `bundled\` was emptied before the
# bundler ran, so anything in it that is older than the panel means cargo decided there
# was nothing to do - the panel is `include_str!`d, so a newer panel must force a compile.
#
# **Both bundles are checked, not just the VST3.** The CLAP is a hard link to the compiled
# DLL, so it carries that DLL's timestamp: if only the CLAP is stale the crate was not
# rebuilt, and checking the module alone would leave the staging gate to reject the pair
# at the very end - with advice to run the build again, which would fail the same way.
$uiPath = Join-Path $crate 'src\ui.html'
$uiTime = (Get-Item -LiteralPath $uiPath).LastWriteTime

function Get-StaleBundles {
  @(
    @{ Name = 'VST3 module'; Time = $vst3Dll.LastWriteTime },
    @{ Name = 'CLAP'; Time = $clap.LastWriteTime }
  ) | Where-Object { $_.Time -lt $uiTime }
}

$stale = @(Get-StaleBundles)
if ($stale.Count -gt 0) {
  Write-Host ''
  Write-Host '  the plugin is older than the panel - cargo skipped the compile' -ForegroundColor Yellow
  foreach ($s in $stale) {
    Write-Host ("  {0,-12} {1}   panel: {2}" -f $s.Name, $s.Time, $uiTime) -ForegroundColor Yellow
  }
  Write-Host '  rebuilding the crate explicitly, then bundling again...' -ForegroundColor Yellow
  Push-Location $root
  try {
    cargo build --release --package variablemu-plugin
    if ($LASTEXITCODE -eq 0) { cargo nih-plug bundle variablemu-plugin --release }
    $code = $LASTEXITCODE
  } finally { Pop-Location }
  if ($code -ne 0) { Fail 'The plugin still did not rebuild (see the cargo output above).' }
  $vst3 = Find-Bundle $bundled '*.vst3'
  $clap = Find-Bundle $bundled '*.clap' -File
  $vst3Dll = Get-ChildItem -LiteralPath (Join-Path $vst3.FullName 'Contents\x86_64-win') -File |
             Where-Object { $_.Extension -eq '.vst3' } | Select-Object -First 1
  $still = @(Get-StaleBundles)
  if ($still.Count -gt 0) {
    Fail ('The plugin is still older than the panel after a rebuild: ' +
          (($still | ForEach-Object { $_.Name }) -join ', ') + '.' + [Environment]::NewLine +
          '    Check that editor.rs still does include_str!("ui.html"), and that the panel it reads is the one just built.')
  }
}

# --- 3b. the desktop app (Tauri) ---------------------------------------------
$hasApp = $false
if (-not $NoApp) {
  Step '=== Building the desktop app (Tauri)'
  Push-Location $root
  try {
    if (-not (Test-Path 'node_modules\@tauri-apps\cli')) {
      Write-Host '  npm install (one time)...'
      npm install --no-audit --no-fund
      if ($LASTEXITCODE -ne 0) { Fail 'npm install failed.' }
    }
    $tauriCli = 'node_modules\@tauri-apps\cli\tauri.js'
    if (Test-Path $tauriCli) {
      node $tauriCli build --bundles nsis
    } else {
      npx tauri build --bundles nsis
    }
    $appCode = $LASTEXITCODE
  } finally { Pop-Location }
  if ($appCode -ne 0) {
    Fail ("The desktop app failed to build.`n" +
          "    If it mentions link.exe, install the C++ Build Tools (see step 3).")
  }
  # Tauri names the exe after productName; it lives in the workspace target directory.
  $appExe = Join-Path $target "release\$($script:ProductName).exe"
  $hasApp = Test-Path -LiteralPath $appExe
  if (-not $hasApp) {
    # Tauri sanitises a product name for the file: fall back to the package name.
    $appExe = Join-Path $target 'release\variablemu.exe'
    $hasApp = Test-Path -LiteralPath $appExe
  }
}

# --- 4. what must be in the binary -------------------------------------------
#
# The panel is embedded with include_str!: if the file were empty the editor would open
# on a blank window, which is worse than not opening at all.
$uiSize = (Get-Item -LiteralPath $uiPath).Length
if ($uiSize -lt 30000) {
  Fail ("src\ui.html is only {0:N0} bytes - the panel did not assemble.`n" +
        "    Run: cd ui; npm run build" -f $uiSize)
}

# A binary of a few hundred kilobytes is a binary with no editor and no engine in it.
foreach ($f in @($vst3Dll.FullName, $clap.FullName)) {
  $kb = (Get-Item -LiteralPath $f).Length / 1KB
  if ($kb -lt 300) {
    Fail ("{0} is only {1:N0} KB - it does not carry the engine.`n" +
          "    Check that plugin\src\lib.rs still implements Plugin for VariableMu." -f (Split-Path $f -Leaf), $kb)
  }
}

# --- 5. stage ----------------------------------------------------------------
#
# **A running copy of the app holds a lock on its own file.** Replacing binaries\ then
# fails with "Access to the path ... is denied", which reads like a broken build when the
# cause is just an open window. So the app is asked to close first, politely.
if (-not (Stop-RunningApp)) {
  Fail "The app is running and could not be closed, so binaries\ cannot be replaced.`n    Close it by hand and run the build again."
}

# Replaced, never merged: a leftover file from an older build would be shipped.
if (Test-Path $binaries) {
  try {
    Remove-Item $binaries -Recurse -Force -ErrorAction Stop
  } catch {
    Write-Host ''
    Write-Host "  binaries\ could not be wiped as a whole: $($_.Exception.Message)" -ForegroundColor Yellow
    Write-Host '  Replacing the files in place instead; anything open is overwritten where it can be.' -ForegroundColor Yellow
    Get-ChildItem -LiteralPath $binaries -File -Filter '*.exe' -ErrorAction SilentlyContinue |
      Where-Object { $_.Name -ne "$($script:ProductName).exe" } |
      ForEach-Object { try { Remove-Item -LiteralPath $_.FullName -Force -ErrorAction Stop } catch { } }
    Get-ChildItem -LiteralPath $binaries -File -Filter '*.zip' -ErrorAction SilentlyContinue |
      ForEach-Object { try { Remove-Item -LiteralPath $_.FullName -Force -ErrorAction Stop } catch { } }
  }
}
New-Item -ItemType Directory -Force -Path $binaries | Out-Null
New-Item -ItemType Directory -Force -Path $downloads | Out-Null

# **One version on disk.**
$gone = Remove-OldBinaries $binaries $version
foreach ($n in @($gone)) { Write-Host "  removed an earlier version from binaries\: $n" -ForegroundColor DarkYellow }
if (Remove-OldHoldingFolder $root) {
  Write-Host '  removed binaries-old\ (the retired holding folder)' -ForegroundColor DarkYellow
}

# **Staged under the product's own name.** The installer, the website and the install
# paths all say "Variable MU Compressor", and the module inside a VST3 bundle is expected
# to be named after its bundle. So the copy is renamed rather than shipping the bundler's
# working title.
$canonVst3 = "$($script:ProductName).vst3"
$canonClap = "$($script:ProductName).clap"
$stagedVst3 = Join-Path $binaries $canonVst3
# The *contents* are copied, not the directory: copying a directory onto an existing
# directory in PowerShell makes a directory inside it, which is how a bundle ends up as
# <name>.vst3\<name>.vst3\ and a host sees nothing.
if (-not (Test-Path $stagedVst3)) { New-Item -ItemType Directory -Force -Path $stagedVst3 | Out-Null }
Copy-Item -Path (Join-Path $vst3.FullName '*') -Destination $stagedVst3 -Recurse -Force
$inner = Join-Path $stagedVst3 'Contents\x86_64-win'
Get-ChildItem -LiteralPath $inner -File |
  Where-Object { $_.Extension -eq '.vst3' -and $_.BaseName -ne $script:ProductName } |
  ForEach-Object { Move-Item -LiteralPath $_.FullName -Destination (Join-Path $inner "$($script:ProductName).vst3") -Force }
Copy-Item -LiteralPath $clap.FullName -Destination (Join-Path $binaries $canonClap) -Force
if ($hasApp) {
  Copy-Item -LiteralPath $appExe -Destination (Join-Path $binaries "$($script:ProductName).exe") -Force
}

# **The last line of defence.** Every staged binary must be newer than the panel it was
# built with. A timestamp is a blunt tool, but the failure it catches - a build that
# silently stages last week's artifacts - is invisible otherwise.
$stagedChecks = @((Join-Path $binaries $canonClap), (Join-Path $inner "$($script:ProductName).vst3"))
if ($hasApp) { $stagedChecks += (Join-Path $binaries "$($script:ProductName).exe") }
foreach ($f in $stagedChecks) {
  if (-not (Test-Path -LiteralPath $f)) { continue }
  if ((Get-Item -LiteralPath $f).LastWriteTime -lt (Get-Item -LiteralPath $uiPath).LastWriteTime) {
    Fail (("{0} is older than the panel - it was not built from this tree.`n" +
           "    panel:  {1}`n" +
           "    staged: {2}`n" +
           "    Run the build again; if it repeats, check `cargo metadata`'s target_directory.") -f
          (Split-Path $f -Leaf), (Get-Item $uiPath).LastWriteTime, (Get-Item $f).LastWriteTime)
  }
}

# One file the website can offer as "the plugins", and one a checksum can cover - a
# directory cannot be hashed.
$slug = $script:ProductSlug
$zip = Join-Path $binaries "$slug-Plugins-Windows.zip"
Compress-Archive -Path (Join-Path $binaries $canonVst3), (Join-Path $binaries $canonClap) -DestinationPath $zip -Force

# --- 5a. build number --------------------------------------------------------
# BUILDNUM, not BUILD: a `BUILD` file would collide with a frontend `build\` output
# directory on case-insensitive Windows.
$buildFile = Join-Path $root 'BUILDNUM'
$build = 1
if (Test-Path $buildFile) {
  $prev = (Get-Content -LiteralPath $buildFile -Raw -Encoding UTF8).Trim()
  if ($prev -match '^\d+$') { $build = [int]$prev + 1 }
}
Set-Content -LiteralPath $buildFile -Value $build -Encoding ascii

# --- 5b. the installer -------------------------------------------------------
#
# NSIS, because that is what Tauri leaves on a machine that has built it. `makensis` is
# hunted for in the places it actually lands: PATH, Tauri's own cache, and a normal NSIS
# install.
$installerExe = $null
if (-not $NoInstaller) {
  Step '=== Building the installer'
  $makensis = $null
  if ($env:VARIABLEMU_MAKENSIS -and (Test-Path $env:VARIABLEMU_MAKENSIS)) {
    $makensis = $env:VARIABLEMU_MAKENSIS
  }
  if (-not $makensis) {
    $cmd = Get-Command makensis -ErrorAction SilentlyContinue
    if ($cmd) { $makensis = $cmd.Source }
  }
  if (-not $makensis) {
    $candidates = @(
      (Join-Path $env:LOCALAPPDATA 'tauri\NSIS\makensis.exe'),
      (Join-Path ${env:ProgramFiles(x86)} 'NSIS\makensis.exe'),
      (Join-Path $env:ProgramFiles 'NSIS\makensis.exe')
    )
    foreach ($c in $candidates) {
      if ($c -and (Test-Path $c)) { $makensis = $c; break }
    }
  }
  $nsi = Join-Path $root 'installer\VariableMUCompressor.nsi'
  if (-not $makensis) {
    Write-Host '  makensis was not found: no installer this build.' -ForegroundColor Yellow
    Write-Host '  Install NSIS (winget install NSIS.NSIS) or point VARIABLEMU_MAKENSIS at makensis.exe.'
  } elseif (-not (Test-Path $nsi)) {
    Write-Host "  no installer script at $nsi - no installer this build." -ForegroundColor Yellow
  } else {
    Push-Location (Join-Path $root 'installer')
    try {
      $defs = @(
        "/DVERSION=$version",
        "/DBUILD=$build",
        "/DAPPVER=$version.$build",
        "/DSTAGE=$binaries",
        "/DOUTFILE=$binaries\$slug-$version-setup.exe"
      )
      if (-not $hasApp) { $defs += '/DNOAPP=1' }
      & $makensis @defs 'VariableMUCompressor.nsi'
      $code = $LASTEXITCODE
    } finally { Pop-Location }
    if ($code -ne 0) {
      Write-Host "  the installer failed to compile (exit $code); the plugins are still staged" -ForegroundColor Yellow
    } else {
      $installerExe = Join-Path $binaries "$slug-$version-setup.exe"
      if (-not (Test-Path $installerExe)) { $installerExe = $null }
    }
  }
}

# **The downloads folder is purged too, not just binaries\.**
# `Remove-OldBinaries` returns `, $removed` - one array - so it is assigned before being
# looped over. Iterating the call itself (`in @(Remove-OldBinaries ...)`) iterates the
# wrapper, once, over an empty array, and printed a "removed:" line with no name.
$goneDownload = @(Remove-OldBinaries $downloads $version)
foreach ($n in $goneDownload) {
  if ($n) { Write-Host "  removed an earlier version from dist\downloads: $n" -ForegroundColor DarkYellow }
}

# --- 5c. the Windows download -------------------------------------------------
Step 'Packing the Windows download'
. (Join-Path $root 'scripts\release-packaging.ps1')
$readme = @(
  "$($script:ProductName) $version",
  '',
  'Windows package. It holds:',
  '  - the VST3 and the CLAP bundle (copy them where your DAW looks)',
  '  - the standalone application, when the build made one',
  '  - the installer, when the build made one',
  '',
  'VST3:  C:\Program Files\Common Files\VST3\',
  'CLAP:  C:\Program Files\Common Files\CLAP\',
  '',
  'The plugin is a stereo vari-mu compressor. It needs a stereo track or bus.',
  'Copyright (C) 2026 Nicolas Choukroun. All rights reserved.',
  'One licence, one person. https://variablemu.nikkoid.com/buy.html'
)
# **The bundles come from `binaries\`, not from the plugins zip.** They are lying there
# loose at this point, and unzipping them out of an archive we wrote a moment earlier only
# adds a way to fail: the entry names Compress-Archive writes are not the ones a reader
# expects, and a miss was reported and then ignored - which is how a download that promised
# the VST3 and the CLAP shipped with neither.
try {
  $winZip = New-SitePackage -Product $slug -Version $version -Platform 'Windows' `
      -Binaries $binaries `
      -Include @(
          @{ Pattern = "$slug-{v}-setup.exe"; As = "$slug-Setup-{v}.exe" },
          @{ Pattern = $canonVst3 },
          @{ Pattern = $canonClap },
          @{ Pattern = "$($script:ProductName).exe" }
      ) `
      -Required @($canonVst3, $canonClap) `
      -Readme $readme
} catch {
  Fail ("The Windows download could not be built: $($_.Exception.Message)`n" +
        '    The staged files are still in binaries\.')
}
if ($winZip) {
  Copy-Artifact $winZip $downloads -AsideDir (Join-Path $root 'target\replaced') | Out-Null
}

$nSums = Write-Checksums $binaries $version
Write-Host "  SHA256SUMS.txt: $nSums file(s)"

# --- 6. changelog ------------------------------------------------------------
# **UTF-8 in, UTF-8 out, no BOM.** `Get-Content` without `-Encoding` decodes with the ANSI
# codepage on Windows PowerShell 5.1, so every em dash came back as three ANSI glyphs.
# `Write-TextFile` is the one writer.
$changelog = Join-Path $root 'CHANGELOG.md'
if (-not (Test-Path $changelog)) {
  Write-TextFile $changelog "# Variable MU Compressor changelog`r`n"
}
$date = Get-Date -Format 'yyyy-MM-dd'
$parts = @('VST3', 'CLAP')
if ($hasApp) { $parts += 'Standalone' }
if ($installerExe) { $parts += 'installer' }
$entry = "- **$version build $build** ($date, Windows): " + ($parts -join ' + ') + " built and staged."
# Prepend the entry under the title, keeping everything that was there **except earlier
# build lines**: one per build piles up identical lines in two days. The range index is
# guarded: `$lines[1..0]` throws, so a one-line changelog must not reach it.
$lines = @(Get-Content -LiteralPath $changelog -Encoding UTF8)
$title = if ($lines.Count -gt 0 -and $lines[0].StartsWith('# ')) { $lines[0] } else { '# Variable MU Compressor changelog' }
$body = if ($lines.Count -gt 1) { $lines[1..($lines.Count - 1)] } else { @() }
$kept = New-Object System.Collections.Generic.List[string]
foreach ($line in $body) {
  if ($line -match '^- \*\*.+ build \d+\*\* \(.+\): .+ built and staged\.$') { continue }
  if ($line -eq '' -and $kept.Count -gt 0 -and $kept[$kept.Count - 1] -eq '') { continue }
  $kept.Add($line)
}
while ($kept.Count -gt 0 -and $kept[0] -eq '') { $kept.RemoveAt(0) }
Write-TextFile $changelog (((@($title, '', $entry, '') + $kept) -join "`r`n") + "`r`n")

# --- 7. install for this machine ---------------------------------------------
# **Automatic, because the point of a build is to be played.** A bundle sitting in
# binaries\ is not a plugin any host can see; the reason to build on this machine is to
# open the DAW and listen. So the copy is part of the build, not an instruction printed
# at the end.
#
# The two folders are under Program Files, and writing there needs administrator rights.
# When the script already has them it copies; when it does not, it asks Windows for them
# **once** - the same elevation prompt the installer shows - and copies from a short
# helper there. Declining the prompt is not a failure: the copies stay in binaries\ and
# the exact command is printed, so nothing depends on the answer.
#
# **The same paths the installer writes.** VST3\<product>\<product>.vst3, not a second
# layout beside it: two copies of one class id is two entries in every host's list. An
# older script copied the bundle flat into the VST3 root, so that copy is removed
# wherever it is found.
if (-not $NoPluginInstall) {
  Step '=== Installing for this machine'

  $commonDir = $env:CommonProgramFiles
  if (-not $commonDir) { $commonDir = 'C:\Program Files\Common Files' }
  $vst3Root = Join-Path $commonDir 'VST3'
  $vst3Dir  = Join-Path $vst3Root $script:ProductName
  $vst3Dst  = Join-Path $vst3Dir $canonVst3
  $clapDir  = Join-Path $commonDir 'CLAP'
  $clapDst  = Join-Path $clapDir $canonClap
  $vst3Src  = Join-Path $binaries $canonVst3
  $clapSrc  = Join-Path $binaries $canonClap
  $legacyVst3 = Join-Path $vst3Root $canonVst3

  # The copy itself, as a script block so the in-process and the elevated paths do the
  # same steps in the same order. Throws on anything that stops the install.
  $copyPlugins = {
    param($vst3Src, $vst3Dst, $clapSrc, $clapDst, $legacy)
    if (Test-Path -LiteralPath $legacy) { Remove-Item -LiteralPath $legacy -Recurse -Force -ErrorAction Stop }
    $parent = Split-Path -Parent $vst3Dst
    New-Item -ItemType Directory -Force -Path $parent | Out-Null
    if (Test-Path -LiteralPath $vst3Dst) { Remove-Item -LiteralPath $vst3Dst -Recurse -Force -ErrorAction Stop }
    Copy-Item -LiteralPath $vst3Src -Destination $vst3Dst -Recurse -Force -ErrorAction Stop
    $clapParent = Split-Path -Parent $clapDst
    New-Item -ItemType Directory -Force -Path $clapParent | Out-Null
    Copy-Item -LiteralPath $clapSrc -Destination $clapDst -Force -ErrorAction Stop
  }

  $isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
  $installed = $false

  # 1. Straight through: an elevated shell, or a machine whose folders are writable.
  try {
    & $copyPlugins $vst3Src $vst3Dst $clapSrc $clapDst $legacyVst3
    $installed = $true
  } catch {
    if ($isAdmin) {
      Write-Host ''
      Write-Host "  The plug-ins could not be installed: $($_.Exception.Message)" -ForegroundColor Yellow
      Write-Host '  A host (DAW) probably has them open. Close the host and run the build again,' -ForegroundColor Yellow
      Write-Host "  or copy binaries\$canonVst3 into $vst3Dir yourself." -ForegroundColor Yellow
    }
  }

  # 2. Not elevated: ask Windows once, through the same prompt the installer shows.
  if (-not $installed -and -not $isAdmin) {
    $helper = Join-Path $env:TEMP 'variablemu-install-plugins.ps1'
    $q = { param($p) "'" + $p.Replace("'", "''") + "'" }
    $lines = @(
      '$ErrorActionPreference = ''Stop''',
      ('$legacy = ' + (& $q $legacyVst3)),
      ('$vst3Dst = ' + (& $q $vst3Dst)),
      ('$vst3Src = ' + (& $q $vst3Src)),
      ('$clapDst = ' + (& $q $clapDst)),
      ('$clapSrc = ' + (& $q $clapSrc)),
      'if (Test-Path -LiteralPath $legacy) { Remove-Item -LiteralPath $legacy -Recurse -Force }',
      '$parent = Split-Path -Parent $vst3Dst',
      'New-Item -ItemType Directory -Force -Path $parent | Out-Null',
      'if (Test-Path -LiteralPath $vst3Dst) { Remove-Item -LiteralPath $vst3Dst -Recurse -Force }',
      'Copy-Item -LiteralPath $vst3Src -Destination $vst3Dst -Recurse -Force',
      'New-Item -ItemType Directory -Force -Path (Split-Path -Parent $clapDst) | Out-Null',
      'Copy-Item -LiteralPath $clapSrc -Destination $clapDst -Force'
    )
    $wroteHelper = $true
    try {
      [IO.File]::WriteAllText($helper, (($lines -join "`r`n") + "`r`n"), (New-Object Text.UTF8Encoding($false)))
    } catch {
      $wroteHelper = $false
    }
    if ($wroteHelper) {
      Write-Host '  Program Files needs administrator rights: asking Windows (one prompt)...' -ForegroundColor DarkYellow
      try {
        $argLine = '-NoProfile -ExecutionPolicy Bypass -File "' + $helper + '"'
        $proc = Start-Process -FilePath 'powershell.exe' -Verb RunAs -Wait -PassThru -ArgumentList $argLine
        $installed = [bool]($proc -and $proc.ExitCode -eq 0)
        if (-not $installed) {
          Write-Host '  The elevated copy did not finish. The bundles are still in binaries\ to place by hand.' -ForegroundColor Yellow
        }
      } catch {
        Write-Host ''
        Write-Host '  Not installed: the administrator prompt was declined or could not be shown.' -ForegroundColor Yellow
        Write-Host "  To install: copy binaries\$canonVst3 into $vst3Dir," -ForegroundColor Yellow
        Write-Host "  and binaries\$canonClap into $clapDir." -ForegroundColor Yellow
      } finally {
        try { Remove-Item -LiteralPath $helper -Force -ErrorAction SilentlyContinue } catch { }
      }
    } else {
      Write-Host '  Not installed: no temporary folder to write the elevated helper to.' -ForegroundColor Yellow
      Write-Host "  To install: copy binaries\$canonVst3 into $vst3Dir," -ForegroundColor Yellow
      Write-Host "  and binaries\$canonClap into $clapDir." -ForegroundColor Yellow
    }
  }

  if ($installed) {
    if (Test-Path -LiteralPath (Join-Path $vst3Dst 'Contents\x86_64-win')) {
      Write-Host "  VST3  $vst3Dst" -ForegroundColor Green
    } else {
      Write-Host "  VST3  $vst3Dst  (copied, but the module was not where expected)" -ForegroundColor Yellow
    }
    Write-Host "  CLAP  $clapDst" -ForegroundColor Green
    Write-Host '  The next time a host scans its plug-in folders it will find this build.' -ForegroundColor Green
  }
}

# --- 7b. keep binaries\ to the downloads --------------------------------------
# **The loose files were only ever ingredients.** The installer, the exe, the bundles and
# the plugins zip are all inside the Windows zip now, and a second copy in binaries\ is
# how an old EXE gets published by mistake.
#
# **Asked of the zip, not of the disk.** "A zip exists" is not "the zip has them": a
# package can be written with a file missing, and deleting the loose copies then leaves the
# only copy inside a download that lies about its contents. So each name is looked for
# *inside* the archive before anything is deleted.
$winZipPath = Join-Path $binaries "$slug-$version-Windows.zip"
if (Test-Path -LiteralPath $winZipPath) {
  $inside = @()
  try {
    Add-Type -AssemblyName System.IO.Compression.FileSystem -ErrorAction SilentlyContinue
    $z = [IO.Compression.ZipFile]::OpenRead($winZipPath)
    try { $inside = @($z.Entries | ForEach-Object { $_.FullName.Replace('/', '\') }) } finally { $z.Dispose() }
  } catch {
    Write-Host "  the Windows zip could not be read back: $($_.Exception.Message)" -ForegroundColor Yellow
  }
  $loose = @($canonVst3, $canonClap, "$($script:ProductName).exe",
             "$slug-Plugins-Windows.zip", "$slug-$version-setup.exe")
  $removedLoose = @()
  $keptLoose = @()
  foreach ($n in $loose) {
    $p = Join-Path $binaries $n
    if (-not (Test-Path -LiteralPath $p)) { continue }
    # A bundle is a directory, so its own name never appears as an entry: one entry under
    # it is enough to say the bundle travelled.
    $inZip = @($inside | Where-Object { $_ -eq $n -or $_.StartsWith($n + '\') }).Count -gt 0
    if (-not $inZip) { $keptLoose += $n; continue }
    try { Remove-Item -LiteralPath $p -Recurse -Force -ErrorAction Stop; $removedLoose += $n }
    catch { Write-Host "  could not delete $n (it is in use): $($_.Exception.Message)" -ForegroundColor Yellow }
  }
  if ($removedLoose.Count) {
    Write-Host ('  deleted the loose copies now inside the zip: ' + ($removedLoose -join ', ')) -ForegroundColor DarkYellow
  }
  if ($keptLoose.Count) {
    Write-Host ('  kept (not in the zip): ' + ($keptLoose -join ', ')) -ForegroundColor Yellow
  }
} else {
  Write-Host '  note: the Windows zip is missing, so the loose files were kept.' -ForegroundColor Yellow
}

# --- summary -----------------------------------------------------------------
Write-Host ''
foreach ($f in @(Get-ChildItem $binaries -File -Filter "$slug-$version-*.zip" -ErrorAction SilentlyContinue |
                 Select-Object -ExpandProperty Name | Sort-Object)) {
  $p = Join-Path $binaries $f
  if (Test-Path $p) {
    $mb = (Get-Item -LiteralPath $p).Length / 1MB
    Write-Host ("  {0,8:N2} MB  {1}" -f $mb, $f) -ForegroundColor Green
  }
}
Write-Host ''
Write-Host "Version $version, build $build. Staged in binaries\ and website\dist\downloads\." -ForegroundColor Green
Write-Host 'Everything into binaries\ is checksummed in SHA256SUMS.txt.'
Write-Host ''
Write-Host "Nothing is published yet. To put $($version) on the site:" -ForegroundColor Yellow
Write-Host '    .\commit.ps1        (commits this build and pushes; it never bumps)' -ForegroundColor Yellow
Write-Host '    .\buildmac.ps1      (refuses to run unless GitHub has this exact version)' -ForegroundColor Yellow
Write-Host '    .\buildunix.ps1' -ForegroundColor Yellow
Write-Host '    .\buildweb.ps1      LAST: rebuilds the site and uploads it, downloads included' -ForegroundColor Yellow
