<#
.SYNOPSIS
  Variable MU Compressor - the version, the artifacts, and the one-version-on-disk rule.

.DESCRIPTION
  Dot-sourced by commit.ps1, buildwin.ps1, buildmac.ps1, buildunix.ps1 and
  buildweb.ps1. Nothing here runs on its own.

  Three responsibilities, in the order a build uses them:

    1. **The version.** `plugin\Cargo.toml` is the reference; every other file that
       carries the number is checked against it and written from it. A release that
       mixes two numbers ships an exe whose About box disagrees with its own filename.
    2. **Which files belong to which version.** `VariableMUCompressor-0.1.4-Windows.zip`
       is recognisable as 0.1.4; `Variable MU Compressor.vst3` is not versioned at all
       and is always the current build.
    3. **Copying without losing anything.** A running binary cannot be deleted but can be
       renamed, so a file that must be replaced whole is moved aside rather than removed.

  **One version on disk.** buildwin.ps1 bumps on every run, and every build deletes the
  artifacts of any other version - in binaries\ and in the site's download folder. A
  second version on disk is how a stale installer gets uploaded.

  NOTE: this file is deliberately pure ASCII, and so is every script that dot-sources
  it. Windows PowerShell 5.1 reads a BOMless UTF-8 script as ANSI, so one em dash in
  one string breaks the whole file at parse time - before any of it can report why.
#>

# --- text files, written the one safe way ------------------------------------

function Get-RelPath([string]$ProjectRoot, [string]$Path) {
  # `plugin\Cargo.toml`, not `Cargo.toml`: a bump report that lists the same leaf three
  # times does not say which crate took the number.
  $rel = $Path
  if ($rel.StartsWith($ProjectRoot, [StringComparison]::OrdinalIgnoreCase)) {
    $rel = $rel.Substring($ProjectRoot.Length)
  }
  return $rel.TrimStart([char]'\', [char]'/')
}

function Write-TextFile([string]$Path, [string]$Text) {
  # UTF-8 **without a BOM**. `Set-Content -Encoding UTF8` on PowerShell 5.1 writes one,
  # and a BOM in front of `[package]` or a JSON file's first brace is the kind of thing
  # that only shows up later, in someone else's diff.
  [System.IO.File]::WriteAllText($Path, $Text, (New-Object System.Text.UTF8Encoding($false)))
}

# --- the product version, and every file that carries it ---------------------

function Get-AppVersion([string]$ProjectRoot) {
  # plugin\Cargo.toml is the reference: the bundles, the exe and the installers are all
  # named with it. Every other carrier is checked against **this one**, not against each
  # other, so a disagreement has one obvious right answer.
  $manifest = Join-Path $ProjectRoot 'plugin\Cargo.toml'
  if (-not (Test-Path -LiteralPath $manifest)) { throw "Cannot find $manifest." }
  $text = Get-Content -LiteralPath $manifest -Raw -Encoding UTF8
  $m = [regex]::Match($text, '(?m)^version\s*=\s*"([^"]+)"')
  if (-not $m.Success) { throw "Cannot read the version from $manifest." }
  return $m.Groups[1].Value
}

function Get-VersionCarriers([string]$ProjectRoot) {
  # Files whose *own* version line is the product version.
  $rel = @(
    'plugin\Cargo.toml',              # the reference
    'engine\Cargo.toml',
    'core\Cargo.toml',
    'src-tauri\Cargo.toml',
    'src-tauri\tauri.conf.json',      # stamped into the app and its bundle name
    'ui\package.json',                # npm's copy, read by the site
    'ui\index.html',                  # the panel's version label (id="brand-ver")
    'installer\VariableMUCompressor.nsi'  # the fallback when makensis is run by hand
  )
  return @($rel | ForEach-Object { Join-Path $ProjectRoot $_ } | Where-Object { Test-Path -LiteralPath $_ })
}

function Get-ExtraVersionFiles([string]$ProjectRoot) {
  # Also part of the product's version, but each holds other version numbers too: both
  # lock files name every dependency. Checked by pattern, not by a bare version line.
  $rel = @('Cargo.lock', 'ui\package-lock.json')
  return @($rel | ForEach-Object { Join-Path $ProjectRoot $_ } | Where-Object { Test-Path -LiteralPath $_ })
}

function Get-VersionAt([string]$Path) {
  # The product version inside one file, or $null when it cannot be found.
  $leaf = Split-Path -Path $Path -Leaf
  $text = Get-Content -LiteralPath $Path -Raw -Encoding UTF8
  switch -Regex ($leaf) {
    '^Cargo\.lock$' {
      # The root package's own block - not the `version = "0.1"` ranges of its
      # dependencies elsewhere in the file.
      $m = [regex]::Match($text, '(?m)^name = "variablemu-plugin"\r?\nversion = "([^"]+)"')
      if ($m.Success) { return $m.Groups[1].Value }
      return $null
    }
    '\.json$' {
      # The first one is the package's own version; the rest are dependencies.
      $m = [regex]::Match($text, '"version"\s*:\s*"([^"]+)"')
      if ($m.Success) { return $m.Groups[1].Value }
      return $null
    }
    '\.nsi$' {
      $m = [regex]::Match($text, '(?m)^\s*!define\s+VERSION\s+"([^"]+)"')
      if ($m.Success) { return $m.Groups[1].Value }
      return $null
    }
    '\.toml$' {
      $m = [regex]::Match($text, '(?m)^version\s*=\s*"([^"]+)"')
      if ($m.Success) { return $m.Groups[1].Value }
      return $null
    }
    '\.html$' {
      $m = [regex]::Match($text, 'id="brand-ver">v([^<]+)<')
      if ($m.Success) { return $m.Groups[1].Value }
      return $null
    }
  }
  return $null
}

function Get-VersionReport([string]$ProjectRoot) {
  # One row per carrier: the path relative to the project and what it currently says.
  $paths = @(Get-VersionCarriers $ProjectRoot) + @(Get-ExtraVersionFiles $ProjectRoot)
  $rows = New-Object System.Collections.Generic.List[object]
  foreach ($p in $paths) {
    $rows.Add([pscustomobject]@{ File = (Get-RelPath $ProjectRoot $p); Version = (Get-VersionAt $p) })
  }
  return $rows.ToArray()
}

function Assert-VersionConsistent([string]$ProjectRoot) {
  # **The gate.** Every build calls this before it compiles and every remote build calls
  # it before it dispatches, so a release cannot mix two numbers.
  $want = Get-AppVersion $ProjectRoot
  $bad = @(Get-VersionReport $ProjectRoot | Where-Object { $_.Version -ne $want })
  if ($bad.Count -gt 0) {
    $msg = "Not every file carries the same version. plugin\Cargo.toml says $want, but:`n"
    foreach ($row in $bad) {
      $found = $row.Version
      if (-not $found) { $found = '(no version line)' }
      $msg += ("    {0,-40} {1}`n" -f $row.File, $found)
    }
    $msg += "`n    Write the reference version into them with:  .\buildwin.ps1 -NoBuild`n"
    $msg += "    A build must not mix two versions: the exe, the installer and the`n"
    $msg += "    plugins would each announce a different release."
    throw $msg
  }
  return $want
}

function Set-AppVersion([string]$ProjectRoot, [string]$New) {
  # Writes `$New` into every carrier. Returns the relative paths it changed, so the
  # caller can say what it touched instead of claiming a silent success.
  $touched = New-Object System.Collections.Generic.List[string]

  foreach ($path in (Get-VersionCarriers $ProjectRoot)) {
    $leaf = Split-Path -Path $path -Leaf
    $text = Get-Content -LiteralPath $path -Raw -Encoding UTF8
    $next = $text

    if ($leaf -like '*.nsi') {
      # The defaults, used when makensis is run by hand; buildwin passes /DVERSION.
      $next = [regex]::Replace($next, '(?m)^(\s*!define\s+VERSION\s+")[^"]+(")', ('${1}' + $New + '$2'))
      $next = [regex]::Replace($next, '(?m)^(\s*!define\s+APPVER\s+")[^"]+(")', ('${1}' + $New + '.0$2'))
    } elseif ($leaf -like '*.json') {
      # Only the FIRST: [regex]::Replace rewrites every match, and a JSON file can hold
      # dependency versions of its own.
      $re = New-Object System.Text.RegularExpressions.Regex '("version"\s*:\s*")[^"]+(")'
      $next = $re.Replace($next, ('${1}' + $New + '$2'), 1)
    } elseif ($leaf -like '*.html') {
      # The panel's own label, which the generated ui.html and index.html inherit when
      # they are rebuilt - which is why this must happen BEFORE the panel is assembled.
      $next = [regex]::Replace($next, '(id="brand-ver">v)[^<]+(<)', ('${1}' + $New + '$2'))
    } else {
      # A Cargo manifest: the first `^version`, which is `[package]`'s.
      $next = [regex]::Replace($next, '(?m)^(version\s*=\s*")[^"]+(")', ('${1}' + $New + '$2'))
    }

    if ($next -ne $text) {
      Write-TextFile $path $next
      $touched.Add((Get-RelPath $ProjectRoot $path))
    }
  }

  # Cargo.lock names all three crates; leaving it stale makes every build rewrite it.
  $lock = Join-Path $ProjectRoot 'Cargo.lock'
  if (Test-Path -LiteralPath $lock) {
    $text = Get-Content -LiteralPath $lock -Raw -Encoding UTF8
    $next = $text
    foreach ($crate in @('variablemu-plugin', 'variablemu-engine', 'variablemu')) {
      # The closing quote is part of the pattern, so `variablemu` cannot match inside
      # `variablemu-plugin`.
      $next = [regex]::Replace($next, '(?ms)(name = "' + [regex]::Escape($crate) + '"\r?\nversion = ")[^"]+"', ('${1}' + $New + '"'))
    }
    if ($next -ne $text) {
      Write-TextFile $lock $next
      $touched.Add((Get-RelPath $ProjectRoot $lock))
    }
  }

  # package-lock.json carries the version twice - the root package, and the "" entry
  # under "packages" - then once per dependency. Only those two are ours; a blanket
  # replace would rename every dependency to the product's version.
  $plock = Join-Path $ProjectRoot 'ui\package-lock.json'
  if (Test-Path -LiteralPath $plock) {
    $text = Get-Content -LiteralPath $plock -Raw -Encoding UTF8
    $next = [regex]::Replace($text,
      '(?s)^(\{\s*"name"\s*:\s*"[^"]*"\s*,\s*"version"\s*:\s*")[^"]+(")',
      ('${1}' + $New + '$2'))
    $next = [regex]::Replace($next,
      '(?s)("packages"\s*:\s*\{\s*""\s*:\s*\{\s*"name"\s*:\s*"[^"]*"\s*,\s*"version"\s*:\s*")[^"]+(")',
      ('${1}' + $New + '$2'))
    if ($next -ne $text) {
      Write-TextFile $plock $next
      $touched.Add((Get-RelPath $ProjectRoot $plock))
    }
  }

  return , $touched.ToArray()
}

function Invoke-VersionBump([string]$ProjectRoot) {
  # **A patch bump on every build.** 0.1.7 -> 0.1.8. The number changes whether or not
  # anything else did, so two builds can never share a name, and an artifact from an
  # earlier build is always recognisable - and therefore removable.
  $current = Get-AppVersion $ProjectRoot
  $parts = $current.Split('.')
  if ($parts.Count -ne 3) { throw "The version '$current' is not x.y.z; bump it by hand." }
  $next = "{0}.{1}.{2}" -f $parts[0], $parts[1], ([int]$parts[2] + 1)
  $changed = Set-AppVersion $ProjectRoot $next
  return [pscustomobject]@{
    From    = $current
    To      = $next
    Changed = @($changed)
  }
}

function Get-CommittedVersion([string]$ProjectRoot) {
  # The version at HEAD - what GitHub has, and therefore what buildmac.ps1 and
  # buildunix.ps1 would build. $null when there is no git or no commit yet.
  $git = Get-Command git -ErrorAction SilentlyContinue
  if (-not $git) { return $null }
  $raw = ''
  Push-Location -LiteralPath $ProjectRoot
  try {
    $prev = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try { $raw = (& $git.Source show 'HEAD:plugin/Cargo.toml' 2>$null | Out-String) }
    finally { $ErrorActionPreference = $prev }
  } finally { Pop-Location }
  $m = [regex]::Match($raw, '(?m)^version\s*=\s*"([^"]+)"')
  if ($m.Success) { return $m.Groups[1].Value }
  return $null
}

# --- which files belong to which version -------------------------------------
#
# **The slug, not the product name.** The bundles and the app are named "Variable MU
# Compressor" because that is what a host shows; a *download* is
# "VariableMUCompressor-0.1.4-Windows.zip", because a file name with spaces in it
# breaks a URL, a shell command and every "save as" dialog at once. The product keeps
# its name; only the file that carries it is spelled without spaces.

$script:ProductName = 'Variable MU Compressor'
$script:ProductSlug = 'VariableMUCompressor'

function Get-ProductName() { return $script:ProductName }
function Get-ProductSlug() { return $script:ProductSlug }

function Get-FileVersion([string]$Name) {
  # **`<slug>*<x.y.z>*`, not `^<slug>-(x.y.z)`.** An anchored pattern cannot see
  # `VariableMUCompressor-Plugins-Linux-0.1.6.tar.gz`, because the version is not the
  # first thing after the dash - so those archives were never recognised as an older
  # version, and never purged.
  $slug = $script:ProductSlug
  if ($Name -like "$slug*") {
    $m = [regex]::Match($Name, '(?:^|[-_])(\d+\.\d+\.\d+)(?=[-_.]|$)')
    if ($m.Success) { return $m.Groups[1].Value }
  }
  $m = [regex]::Match($Name, '^build-report-(\d+\.\d+\.\d+)\.txt$')
  if ($m.Success) { return $m.Groups[1].Value }
  return $null
}

function Test-ReleaseFile([string]$Name) {
  # Files this project produces for a release. Everything else in binaries\ (a build
  # report, SHA256SUMS.txt, a stray note) is left alone by the purge.
  if ($Name -like 'SHA256SUMS.txt') { return $false }
  if ($Name -like 'build-report-*') { return $false }
  if ($Name -like "$($script:ProductSlug)*") { return $true }
  $leaf = $Name
  if ($leaf -eq 'Variable MU Compressor.vst3') { return $true }
  if ($leaf -eq 'Variable MU Compressor.clap') { return $true }
  if ($leaf -eq 'Variable MU Compressor.exe') { return $true }
  if ($leaf -eq 'Variable MU Compressor') { return $true }        # the Linux binary
  if ($leaf -eq 'Variable MU Compressor.app') { return $true }
  return $false
}

function Test-CanonicalBundle([string]$Name) {
  # The unversioned working names stay in binaries\ (the installer, the zip and the dev
  # install all expect them); what the site offers is the platform-named package.
  return ($Name -eq 'Variable MU Compressor.vst3' -or $Name -eq 'Variable MU Compressor.clap')
}

function Get-ReleaseItems([string]$Binaries) {
  if (-not (Test-Path -LiteralPath $Binaries)) { return @() }
  return @(Get-ChildItem -LiteralPath $Binaries | Where-Object { Test-ReleaseFile $_.Name })
}

function Get-CurrentArtifacts([string]$Binaries, [string]$Version) {
  # Every release file of this version (all platforms) plus the unversioned current
  # builds. Build reports and SHA256SUMS.txt are not artifacts.
  if (-not (Test-Path -LiteralPath $Binaries)) { return @() }
  return @(Get-ChildItem -LiteralPath $Binaries -File |
    Where-Object {
      (Test-ReleaseFile $_.Name) -and (
        ($null -eq (Get-FileVersion $_.Name)) -or ((Get-FileVersion $_.Name) -eq $Version))
    } |
    Sort-Object Name)
}

function Remove-OldBinaries([string]$Binaries, [string]$Version) {
  # **Deleted, not moved.** Moving an old version aside keeps it on disk for ever: every
  # build adds a version and nothing removes one, so "the latest" depends on nobody
  # looking in the wrong folder. The rule is one version on disk - the one just built.
  $removed = @()
  if (-not (Test-Path -LiteralPath $Binaries)) { return , $removed }
  foreach ($item in (Get-ChildItem -LiteralPath $Binaries)) {
    if (-not (Test-ReleaseFile $item.Name)) { continue }
    $v = Get-FileVersion $item.Name
    if (-not $v) { continue }                 # unversioned: always the current build
    if ($v -eq $Version) { continue }
    try {
      Remove-Item -LiteralPath $item.FullName -Recurse -Force -ErrorAction Stop
      $removed += $item.Name
    } catch {
      Write-Host "   could not remove $($item.Name): $($_.Exception.Message)" -ForegroundColor Yellow
    }
  }
  return , $removed
}

function Remove-OldHoldingFolder([string]$ProjectRoot) {
  # binaries-old\ is the folder the previous scheme filled. Nothing reads it any more,
  # so it is deleted rather than left to grow on every machine that ran an old build.
  $old = Join-Path $ProjectRoot 'binaries-old'
  if (-not (Test-Path -LiteralPath $old)) { return $false }
  try {
    Remove-Item -LiteralPath $old -Recurse -Force -ErrorAction Stop
    return $true
  } catch {
    Write-Host "   note: $old could not be removed (a file in it may be open)." -ForegroundColor Yellow
    return $false
  }
}

function Stop-RunningBinaries([string]$Binaries) {
  # A copy of the app started from binaries\ locks its exe, so a copy over it fails.
  $stopped = @()
  if (-not (Test-Path -LiteralPath $Binaries)) { return , $stopped }
  $root = (Resolve-Path -LiteralPath $Binaries).Path.TrimEnd('\') + '\'
  # The exe is named after `productName` ("Variable MU Compressor"); the package name is
  # the fallback Tauri uses when it sanitises it. Both, or one copy stays locked.
  Get-Process -Name @($script:ProductName, 'variablemu') -ErrorAction SilentlyContinue | ForEach-Object {
    $p = $_
    $path = $null
    try { $path = $p.Path } catch { }
    if ($path -and $path.StartsWith($root, [StringComparison]::OrdinalIgnoreCase)) {
      Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
      try { [void]$p.WaitForExit(5000) } catch { }
      $stopped += "$([IO.Path]::GetFileName($path)) (PID $($p.Id))"
    }
  }
  return , $stopped
}

# --- copying without losing anything -----------------------------------------

function Test-SameArtifact([string]$A, [string]$B) {
  # **Already there, as far as metadata can tell.** Size + last-write-time is what every
  # build tool uses, and Copy-Item preserves the timestamp, so a file copied before still
  # matches its source. Hashing 40 MB on every mirror would be honest but slow; the size
  # check catches every real change, because a rebuilt binary is never byte-for-byte the
  # same length by accident.
  #
  # **Two seconds, not equality.** Not every filesystem keeps sub-second times: FAT
  # rounds to 2 s, and a Windows share stores whole seconds, so a copy's timestamp comes
  # back with its fractions zeroed and tick-exact equality would never fire.
  #
  # A directory is never "the same": a bundle's own mtime says nothing reliable about
  # what is inside it, and a VST3 must be replaced whole, not merged.
  $fa = Get-Item -LiteralPath $A -Force -ErrorAction SilentlyContinue
  $fb = Get-Item -LiteralPath $B -Force -ErrorAction SilentlyContinue
  if (-not $fa -or -not $fb) { return $false }
  if ($fa.PSIsContainer -or $fb.PSIsContainer) { return $false }
  if ($fa.Length -ne $fb.Length) { return $false }
  $delta = [Math]::Abs(($fa.LastWriteTimeUtc - $fb.LastWriteTimeUtc).TotalSeconds)
  return ($delta -le 2)
}

function Move-Aside([string]$Path, [string]$AsideDir) {
  # **Never delete; move out of the way.** A running .exe on Windows cannot be deleted or
  # overwritten, but it CAN be renamed on the same volume. Putting it in target\replaced -
  # outside website\dist, which is what gets uploaded - lets the new file take its name
  # while the old one keeps running until it exits. Returns the new path, or $null.
  $dir = $AsideDir
  if (-not $dir) { $dir = Join-Path ([IO.Path]::GetTempPath()) 'variablemu-replaced' }
  try { New-Item -ItemType Directory -Force -Path $dir -ErrorAction Stop | Out-Null } catch { return $null }
  $leaf = Split-Path -Path $Path -Leaf
  $aside = Join-Path $dir ("{0}.{1}" -f $leaf, (Get-Date -Format 'yyyyMMdd-HHmmss'))
  try { Move-Item -LiteralPath $Path -Destination $aside -ErrorAction Stop; return $aside }
  catch { return $null }
}

function Copy-Artifact([string]$Src, [string]$DstDir, [string]$AsideDir = '', [string]$Name = '') {
  # **A VST3 bundle is a DIRECTORY.** Copying one onto an existing directory of the same
  # name puts it *inside* rather than replacing it - which is how a bundle ends up as
  # downloads\Variable MU Compressor.vst3\Variable MU Compressor.vst3\ and a host sees
  # nothing. It has to be replaced whole.
  #
  # The rules, in order of importance:
  #   1. Nothing is DELETED to make room. A file is overwritten in place, and anything
  #      that must be replaced whole is moved aside. A failure leaves the old file where
  #      it was, never nothing at all.
  #   2. An identical file is not touched at all - not rewritten, not re-timestamped.
  #   3. It never throws. A file that cannot be written is reported and the build
  #      continues; one locked file must not cost another fifteen-minute compile.
  #
  # Returns $true when the file is in place, $false when it could not be written.
  # Failures collect in $script:CopyFailed.
  if (-not $script:CopyFailed) { $script:CopyFailed = @() }
  $leaf = $Name
  if (-not $leaf) { $leaf = Split-Path -Path $Src -Leaf }
  $dst = Join-Path $DstDir $leaf
  New-Item -ItemType Directory -Force -Path $DstDir | Out-Null

  $srcItem = Get-Item -LiteralPath $Src -Force -ErrorAction SilentlyContinue
  if (-not $srcItem) { return $false }

  if (-not $srcItem.PSIsContainer -and (Test-SameArtifact $Src $dst)) { return $true }

  if ($srcItem.PSIsContainer) {
    # Replaced whole: move the old bundle out of the way, then copy the new one in.
    if (Test-Path -LiteralPath $dst) {
      $asideDir = $AsideDir
      if (-not $asideDir) { $asideDir = Join-Path ([IO.Path]::GetTempPath()) 'variablemu-replaced' }
      if (-not (Move-Aside $dst $asideDir)) {
        $script:CopyFailed += $leaf
        return $false
      }
    }
    for ($i = 1; $i -le 5; $i++) {
      try { Copy-Item -LiteralPath $Src -Destination $dst -Recurse -Force -ErrorAction Stop; return $true }
      catch {
        if ($i -eq 5) { $script:CopyFailed += $leaf; return $false }
        Start-Sleep -Milliseconds 800
      }
    }
    return $false
  }

  for ($i = 1; $i -le 5; $i++) {
    try { Copy-Item -LiteralPath $Src -Destination $dst -Force -ErrorAction Stop; return $true }
    catch {
      if ($i -eq 5) {
        # A locked file can be renamed but not overwritten; move it aside and retry once.
        if (Move-Aside $dst $AsideDir) {
          try { Copy-Item -LiteralPath $Src -Destination $dst -Force -ErrorAction Stop; return $true }
          catch { }
        }
        $script:CopyFailed += $leaf
        return $false
      }
      Start-Sleep -Milliseconds 800
    }
  }
  $script:CopyFailed += $leaf
  return $false
}

function Write-Checksums([string]$Binaries, [string]$Version) {
  # One SHA256SUMS.txt for every platform's files, so a macOS or Linux build added later
  # is checksummed too (the site's download page reads this file).
  $files = Get-CurrentArtifacts $Binaries $Version
  $lines = foreach ($f in $files) {
    $h = (Get-FileHash -Algorithm SHA256 -LiteralPath $f.FullName).Hash.ToLower()
    "$h  $($f.Name)"
  }
  Set-Content -LiteralPath (Join-Path $Binaries 'SHA256SUMS.txt') -Value $lines -Encoding ascii
  return @($files).Count
}

function Sync-Downloads([string]$Binaries, [string]$Downloads, [string]$Version, [string[]]$Only = @()) {
  # Mirror this version's artifacts (and SHA256SUMS.txt) into the site's download folder,
  # after **deleting** the files of any other version - so the site can never offer a
  # build that is not the one on disk.
  #
  # **`-Only` is how a platform leg stays on its own platform.** Without it this copies
  # every artifact of the version, so a Linux build would re-copy the Windows zip into
  # the site folder - a file it has no business rewriting, and one that fails a whole
  # Linux build when that file merely has an open handle.
  if (-not (Test-Path -LiteralPath $Binaries)) { return 0 }
  New-Item -ItemType Directory -Force -Path $Downloads | Out-Null

  foreach ($item in (Get-ChildItem -LiteralPath $Downloads)) {
    $v = Get-FileVersion $item.Name
    if ($v -and $v -ne $Version) {
      Write-Host "   removing old download: $($item.Name)" -ForegroundColor DarkYellow
      Remove-Item -LiteralPath $item.FullName -Recurse -Force -ErrorAction SilentlyContinue
    }
  }

  $names = @()
  if ($Only.Count) {
    $names = @($Only)
  } else {
    foreach ($f in @(Get-CurrentArtifacts $Binaries $Version)) { $names += $f.Name }
  }
  $names += 'SHA256SUMS.txt'

  $aside = Join-Path (Split-Path -Path $Binaries -Parent) 'target\replaced'
  $n = 0
  $seen = @{}
  foreach ($name in ($names | Select-Object -Unique)) {
    if (Test-CanonicalBundle $name) { continue }
    $src = Join-Path $Binaries $name
    if (-not (Test-Path -LiteralPath $src)) { continue }
    if (Copy-Artifact $src $Downloads -AsideDir $aside) { $n++ }
    $seen[$name] = $true
  }

  # Get-CurrentArtifacts is files only, so the VST3 bundle - a directory on every
  # platform - is mirrored here.
  foreach ($dir in @(Get-ChildItem -LiteralPath $Binaries -Directory -ErrorAction SilentlyContinue |
                     Where-Object { (Test-ReleaseFile $_.Name) -and ($_.Name -notlike '*.app') })) {
    if ($seen.ContainsKey($dir.Name)) { continue }
    if (Test-CanonicalBundle $dir.Name) { continue }
    $v = Get-FileVersion $dir.Name
    if ($v -and $v -ne $Version) { continue }
    if ($Only.Count -and ($Only -notcontains $dir.Name)) { continue }
    if (Copy-Artifact $dir.FullName $Downloads -AsideDir $aside) { $n++ }
  }
  return $n
}

# --- elevation ---------------------------------------------------------------

function Assert-Elevated([string]$ScriptPath, [hashtable]$BoundParameters) {
  # Re-launch the calling script elevated when it was started without elevation. The
  # elevated window stays open (-NoExit) so the summary can be read. Returns $true when
  # the caller must exit (a new elevated window took over).
  $isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
  if ($isAdmin) { return $false }
  Write-Host 'Restarting elevated (admin)...' -ForegroundColor Yellow
  $argList = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-NoExit', '-File', "`"$ScriptPath`"")
  foreach ($k in $BoundParameters.Keys) {
    $v = $BoundParameters[$k]
    if ($v -is [System.Management.Automation.SwitchParameter]) {
      if ($v.IsPresent) { $argList += "-$k" }
    } elseif ($v -is [array]) {
      $argList += "-$k"; $argList += "`"$($v -join ',')`""
    } else {
      $argList += "-$k"; $argList += "`"$v`""
    }
  }
  $ps = (Get-Process -Id $PID).Path
  Start-Process -FilePath $ps -Verb RunAs -ArgumentList $argList
  return $true
}
