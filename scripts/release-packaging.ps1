<#
.SYNOPSIS
  Variable MU Compressor - pack one platform's release into the zip the site offers.

.DESCRIPTION
  One download per platform: `VariableMUCompressor-<version>-Windows.zip` (and `-macOS`
  and `-Linux` from the other legs), each holding that platform's installer, its
  plug-in bundles, the manual and a README. The loose files stay in binaries\; the
  package is what a person downloads.

  Dot-sourced by buildwin.ps1, buildmac.ps1, buildunix.ps1 and buildweb.ps1.

  **Why not Compress-Archive.** On Windows PowerShell it writes entry names with
  backslashes: `Variable MU Compressor.vst3\Contents\...`. The ZIP specification says
  the separator is `/`, and only Explorer is forgiving about it - on macOS, on Linux
  and in Python's `zipfile` the backslash is an ordinary character in a file name, so a
  Windows-made archive extracts as one long file and a Linux user gets no plug-in at
  all. Every entry is written here by hand, with a forward slash.

  NOTE: pure ASCII on purpose. Windows PowerShell 5.1 reads a BOMless UTF-8 script as
  ANSI, so one non-ASCII character breaks the whole file at parse time.
#>

function Initialize-ZipAssembly {
  # Load the zip types once. PowerShell 5.1 does not have them until they are asked for,
  # and a second Add-Type of the same assembly is harmless but slow.
  if (-not ('System.IO.Compression.ZipFile' -as [type])) {
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
  }
}

function Get-SitePackageName([string]$Product, [string]$Version, [string]$Platform) {
  # The version sits in the name, so the one-version-on-disk purge recognises it.
  return ("{0}-{1}-{2}.zip" -f $Product, $Version, $Platform)
}

function Resolve-SitePackagePatterns {
  # Every file a Pattern means, newest first. `{v}` is the version.
  param([string]$Dir, [string]$Pattern, [string]$Version)

  if (-not $Pattern) { return @() }
  $p = $Pattern.Replace('{v}', $Version)
  if (-not (Test-Path -LiteralPath $Dir)) { return @() }
  return @(Get-ChildItem -LiteralPath $Dir -Filter $p -ErrorAction SilentlyContinue |
           Sort-Object LastWriteTime -Descending)
}

function Resolve-SitePackagePattern {
  # The one file a Pattern means, or $null. A wildcard matches the newest, so leftovers
  # of an earlier build cannot be picked by accident.
  param([string]$Dir, [string]$Pattern, [string]$Version)

  $hits = @(Resolve-SitePackagePatterns -Dir $Dir -Pattern $Pattern -Version $Version)
  if (-not $hits.Count) { return $null }
  return $hits[0]
}

function Add-SitePackageItem {
  # Copy one file (or one bundle folder) into the stage under `Leaf`.
  param([string]$Stage, [string]$Source, [string]$Leaf)

  if (-not (Test-Path -LiteralPath $Source)) { return $false }
  $dst = Join-Path $Stage $Leaf
  try {
    $item = Get-Item -LiteralPath $Source -Force
    if ($item.PSIsContainer) {
      # A VST3 is a directory. Copy its *contents* into a new directory of the right
      # name; copying the directory onto an existing one nests it.
      New-Item -ItemType Directory -Force -Path $dst | Out-Null
      Copy-Item -Path (Join-Path $Source '*') -Destination $dst -Recurse -Force
    } else {
      Copy-Item -LiteralPath $Source -Destination $dst -Force
    }
    return $true
  } catch {
    Write-Host "   could not stage $Leaf : $($_.Exception.Message)" -ForegroundColor Yellow
    return $false
  }
}

function Expand-SitePackageEntry {
  # Pull one path out of an archive (a plugins zip) into the stage, so a package can be
  # built from another package without unpacking it by hand.
  param([string]$Archive, [string]$RelPath, [string]$Stage, [string]$Leaf, [string]$Scratch)

  if (-not (Test-Path -LiteralPath $Archive)) { return $false }
  $wanted = $RelPath.Replace('\', '/').TrimEnd('/')
  $unpack = Join-Path $Scratch ("_unpack-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
  try {
    Initialize-ZipAssembly
    $zip = [IO.Compression.ZipFile]::OpenRead($Archive)
    try {
      foreach ($entry in $zip.Entries) {
        # **A directory entry, by either separator.** `Compress-Archive` writes `\`, so an
        # `EndsWith('/')` test misses every folder `Compress-Archive` wrote: each one then
        # looked like a file, and the extraction failed on a path that is a folder.
        if ($entry.Name -eq '') { continue }

        $name = $entry.FullName.Replace('\', '/')
        if ($name -ne $wanted -and -not $name.StartsWith($wanted + '/')) { continue }
        $rel = $name.Substring($wanted.Length).TrimStart('/')

        # **When the wanted path is the entry itself.** A CLAP is a single file, so it has
        # no `$rel` at all - the old `if (-not $rel) { continue }` skipped it silently, and
        # the package was built without the plugin it asked for.
        if ($rel) {
          $dst = Join-Path (Join-Path $unpack $Leaf) ($rel.Replace('/', '\'))
        } else {
          $dst = Join-Path $unpack $Leaf
        }
        $dir = Split-Path -Parent $dst
        if ($dir) { New-Item -ItemType Directory -Force -Path $dir | Out-Null }
        [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $dst, $true)
      }
    } finally { $zip.Dispose() }
    $root = Join-Path $unpack $Leaf
    if (-not (Test-Path -LiteralPath $root)) { return $false }
    Add-SitePackageItem -Stage $Stage -Source $root -Leaf $Leaf | Out-Null
    return $true
  } catch {
    Write-Host "   could not unpack $RelPath from $Archive : $($_.Exception.Message)" -ForegroundColor Yellow
    return $false
  } finally {
    if (Test-Path -LiteralPath $unpack) {
      Remove-Item -LiteralPath $unpack -Recurse -Force -ErrorAction SilentlyContinue
    }
  }
}

function Write-SitePackageZip {
<#
  Write the staging folder as a zip, with **forward slashes in every entry name**.

  See the header: Compress-Archive writes `\`, which only Explorer reads as a folder.
  Written entry by entry, which also lets the compression level be set once.
#>
  param([Parameter(Mandatory)][string]$Stage, [Parameter(Mandatory)][string]$Path)

  Initialize-ZipAssembly
  $stageFull = (Resolve-Path -LiteralPath $Stage).Path
  $root = $stageFull.TrimEnd('\', '/') + [IO.Path]::DirectorySeparatorChar

  $zip = [IO.Compression.ZipFile]::Open($Path, 'Create')
  try {
    foreach ($file in @(Get-ChildItem -LiteralPath $stageFull -Recurse -File -Force | Sort-Object FullName)) {
      $rel = $file.FullName.Substring($root.Length).Replace([IO.Path]::DirectorySeparatorChar, '/')
      if ($rel.StartsWith('/')) { $rel = $rel.Substring(1) }
      $entry = $zip.CreateEntry($rel, 'Optimal')
      $stream = $entry.Open()
      try {
        $src = [IO.File]::OpenRead($file.FullName)
        try { $src.CopyTo($stream) } finally { $src.Dispose() }
      } finally { $stream.Dispose() }
    }
  } finally { $zip.Dispose() }
}

function New-SitePackage {
<#
  Build <Product>-<Version>-<Platform>.zip and return its path, or $null when the
  platform has nothing to pack.

  -Binaries   the folder the build stages into
  -Include    @{ Pattern = '<file or wildcard>'; As = '<name in the zip>'; All = $true }
              `All = $true` packs every file the pattern matches, each under its own name.
              Without it a wildcard means the newest match only.
  -FromArchive @{ Archive = '<archive in -Binaries>'; Path = '<path inside>'; As = '<name>' }
  -Required   paths or patterns that MUST end up in the package. A build that cannot
              produce one of them is a build that must stop, not a download that ships
              without it: the readme inside claims the file is there.
  -Documentation  folder holding the manual or the manual's pages
  -Readme     the lines of README.txt
#>
  param(
    [Parameter(Mandatory)][string]$Product,
    [Parameter(Mandatory)][string]$Version,
    [Parameter(Mandatory)][string]$Platform,
    [Parameter(Mandatory)][string]$Binaries,
    [hashtable[]]$Include = @(),
    [hashtable[]]$FromArchive = @(),
    [string[]]$Required = @(),
    [string]$Documentation = '',
    [string]$OutDir = '',
    [string]$Scratch = '',
    [string[]]$Readme = @(),
    [switch]$Quiet
  )

  if (-not $OutDir) { $OutDir = $Binaries }
  if (-not $Scratch) {
    # **Never inside -OutDir.** A staging folder under binaries\ is a folder that gets
    # copied, checksummed and uploaded. Beside it, under the project's own target\.
    $Scratch = Join-Path (Split-Path -Parent $OutDir) 'target\packages'
  }
  # Both, not just the scratch: -OutDir may be a folder that does not exist yet, and
  # ZipFile.Open does not create one.
  New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
  New-Item -ItemType Directory -Force -Path $Scratch | Out-Null

  # Refuse the mistake outright, in case a caller passes one by hand. Case-insensitive,
  # which is how Windows treats these paths.
  $outFull = [IO.Path]::GetFullPath($OutDir).TrimEnd('\', '/')
  $scrFull = [IO.Path]::GetFullPath($Scratch).TrimEnd('\', '/')
  if ($scrFull -eq $outFull -or
      $scrFull.StartsWith($outFull + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
    throw "The staging folder ($Scratch) is inside the folder being published ($OutDir). Build it under target\ instead: anything left behind there would be uploaded."
  }

  # **A stage folder no other run has ever used.** A fixed name that fails to be emptied
  # (a scanner reading a freshly built .exe, Explorer holding one) inherits the previous
  # build's files, which are then packed under names this build never produced.
  $stage = Join-Path $Scratch ("stage-{0}-{1}-{2}" -f $Product, $Platform,
                               [guid]::NewGuid().ToString('N').Substring(0, 8))
  New-Item -ItemType Directory -Force -Path $stage | Out-Null

  $got = @()
  $missing = @()
  foreach ($item in $Include) {
    $hits = @(Resolve-SitePackagePatterns -Dir $Binaries -Pattern $item.Pattern -Version $Version)
    if (-not $hits.Count) { $missing += $item.Pattern; continue }
    $take = $hits
    if (-not $item.All) { $take = @($hits[0]) }
    foreach ($src in $take) {
      $leaf = $src.Name
      if ($item.As -and $take.Count -eq 1) { $leaf = $item.As.Replace('{v}', $Version) }
      if (Add-SitePackageItem -Stage $stage -Source $src.FullName -Leaf $leaf) { $got += $leaf }
    }
  }

  # **A package missing a file is worse than no package.** If the Linux leg produced the
  # binary but not the .deb, the zip would ship whatever happened to be on disk and look
  # complete. Say it here, in the build log, naming the patterns that found nothing.
  if ($missing.Count) {
    Write-Host ("   warning: {0} of {1} expected file(s) for {2} were not found in {3}:" -f
                $missing.Count, $Include.Count, $Platform, $Binaries) -ForegroundColor Yellow
    foreach ($m in $missing) { Write-Host "     $m" -ForegroundColor Yellow }
    Write-Host ("   the $Platform download will be incomplete - build that platform first") -ForegroundColor Yellow
  }
  foreach ($a in $FromArchive) {
    $arch = Resolve-SitePackagePattern -Dir $Binaries -Pattern $a.Archive -Version $Version
    if (-not $arch) {
      Write-Host ("   {0}: no {1} to unpack" -f $a.Path, $a.Archive) -ForegroundColor DarkYellow
      continue
    }
    $leaf = Split-Path -Path $a.Path -Leaf
    if ($a.As) { $leaf = $a.As }
    if (Expand-SitePackageEntry -Archive $arch.FullName -RelPath ($a.Path.Replace('{v}', $Version)) -Stage $stage -Leaf $leaf -Scratch $Scratch) {
      $got += $leaf
    } else {
      Write-Host ("   {0}: not found in {1}" -f $a.Path, $arch.Name) -ForegroundColor DarkYellow
    }
  }

  # **A package missing something it promises is not a package.** This is checked before
  # anything is written: downstream, the loose files in `binaries\` are deleted once "the
  # zip exists", so a quietly incomplete zip takes the only copy of the plugin with it.
  $absent = @($Required | Where-Object { $got -notcontains $_ })
  if ($absent.Count) {
    Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
    throw ("The $Platform package would be missing: " + ($absent -join ', ') +
           ". Nothing was packed, and binaries\ was left alone.")
  }

  if ($got.Count -eq 0) {
    if (-not $Quiet) { Write-Host "   nothing to pack for $Platform" -ForegroundColor DarkYellow }
    Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
    return $null
  }

  # Documentation travels with the software: a download without it is the one people ask
  # support questions about.
  if ($Documentation -and (Test-Path -LiteralPath $Documentation)) {
    $docs = Join-Path $stage 'Documentation'
    $n = 0
    foreach ($f in @(Get-ChildItem -LiteralPath $Documentation -File -ErrorAction SilentlyContinue |
                     Where-Object { $_.Extension -eq '.pdf' -or $_.Extension -eq '.docx' })) {
      New-Item -ItemType Directory -Force -Path $docs | Out-Null
      Copy-Item -LiteralPath $f.FullName -Destination (Join-Path $docs $f.Name) -Force
      $n++
    }
    if ($n -eq 0) {
      $pages = @(Get-ChildItem -LiteralPath $Documentation -File -Filter '*.html' -ErrorAction SilentlyContinue)
      if ($pages.Count) {
        New-Item -ItemType Directory -Force -Path $docs | Out-Null
        foreach ($f in $pages) { Copy-Item -LiteralPath $f.FullName -Destination (Join-Path $docs $f.Name) -Force }
        $n = $pages.Count
      }
    }
    if ($n) { $got += 'Documentation' }
  }

  if ($Readme.Count) {
    [IO.File]::WriteAllText((Join-Path $stage 'README.txt'), (($Readme -join "`r`n") + "`r`n"),
                            (New-Object Text.UTF8Encoding $false))
    $got += 'README.txt'
  }

  $name = Get-SitePackageName $Product $Version $Platform
  $zipPath = Join-Path $OutDir $name

  # **Written to a .part name and renamed at the end.** A build that is interrupted, or a
  # full disk, would otherwise leave a truncated zip under the real name - published as
  # the download, and failing only in the user's hands.
  $part = "$zipPath.part"
  if (Test-Path -LiteralPath $part) { Remove-Item -LiteralPath $part -Force -ErrorAction SilentlyContinue }
  Write-SitePackageZip -Stage $stage -Path $part

  # A quick integrity check: a truncated zip cannot be opened.
  try {
    Initialize-ZipAssembly
    $check = [IO.Compression.ZipFile]::OpenRead($part)
    $entries = $check.Entries.Count
    $check.Dispose()
    if ($entries -lt 1) { throw 'the archive is empty' }
  } catch {
    Remove-Item -LiteralPath $part -Force -ErrorAction SilentlyContinue
    throw "The $Platform download could not be written completely ($($_.Exception.Message)). Is the disk full?"
  }

  if (Test-Path -LiteralPath $zipPath) {
    # A running program, or Explorer, can hold the old zip; renaming it out of the way is
    # enough, and beats failing a build that has already done all its work.
    try { Remove-Item -LiteralPath $zipPath -Force -ErrorAction Stop }
    catch {
      try { Move-Item -LiteralPath $zipPath -Destination "$zipPath.old-" -Force -ErrorAction Stop }
      catch { throw "Cannot write $name - it is open in another program." }
    }
  }
  Move-Item -LiteralPath $part -Destination $zipPath -Force

  Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
  Get-ChildItem -LiteralPath $Scratch -Directory -Filter '_unpack-*' -ErrorAction SilentlyContinue |
    ForEach-Object { Remove-Item -LiteralPath $_.FullName -Recurse -Force -ErrorAction SilentlyContinue }
  Get-ChildItem -LiteralPath $Scratch -Directory -Filter ("stage-{0}-{1}*" -f $Product, $Platform) -ErrorAction SilentlyContinue |
    Where-Object { $_.FullName -ne $stage } |
    ForEach-Object { Remove-Item -LiteralPath $_.FullName -Recurse -Force -ErrorAction SilentlyContinue }
  Get-ChildItem -LiteralPath $OutDir -File -Filter '*.zip.old-*' -ErrorAction SilentlyContinue |
    ForEach-Object { Remove-Item -LiteralPath $_.FullName -Force -ErrorAction SilentlyContinue }

  if (-not $Quiet) {
    $mb = (Get-Item -LiteralPath $zipPath).Length / 1MB
    Write-Host ("   {0}  {1:N1} MB  ({2})" -f $name, $mb, ($got -join ', '))
  }
  return $zipPath
}
