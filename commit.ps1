#Requires -Version 5.1
<#
.SYNOPSIS
  Variable MU Compressor - commit everything, then push it to GitHub.

.DESCRIPTION
  One command for the end of a work session, so GitHub has exactly what is on this PC:

    1. commits what is not committed yet, with a message written from the files that
       changed when none is given (VariableMUCompressor v0.1.7 - update plugin, ui, ...);
    2. pushes to origin - setting the upstream the first time, and saying "up to date"
       instead of pretending to push when GitHub already has everything;
    3. **a clean tree is not "nothing to do"**: commits already made on this PC are
       still pushed, which is what makes the macOS/Linux GitHub builds see the current
       code;
    4. stops with exit code 1 when anything failed, so a chained build script stops too.

  **It does not touch the version.** buildwin.ps1 owns that: it patch-bumps and writes
  the number into every file before compiling (see scripts\release-artifacts.ps1), so by
  the time this runs the tree is already at the release number and all this has to do is
  publish it. That division is what keeps the Windows artifacts and the GitHub-built
  macOS / Linux ones on one number.

  Build output never reaches the commit: target\, binaries\, ui\node_modules\, ui\dist\
  and the vite timestamp files are unstaged again after they have been picked up (see
  -Force). binaries\ is git-ignored in this repository, so an installer appearing in a
  commit means an ignore rule broke - that is reported, loudly.

.PARAMETER Message
  The commit message. Default: "VariableMUCompressor v<version> - update <folders>".

.PARAMETER NoPush
  Commit locally only.

.PARAMETER Force
  Keep what the script would otherwise unstage (build output and editor droppings).

.EXAMPLE
  .\commit.ps1
  .\commit.ps1 -Message "Engine: give the detector its own high-pass"
  .\commit.ps1 -NoPush

.NOTES
  Windows PowerShell 5.1: no `??`, no ternary, and git is always run through a resolved
  full path (see Invoke-Git). This file is pure ASCII on purpose: 5.1 reads a BOMless
  UTF-8 script as ANSI, so one em dash in one string breaks the whole script.
#>
[CmdletBinding()]
param(
  [string]$Message = '',
  [switch]$NoPush,
  [switch]$Force
)

$ErrorActionPreference = 'Stop'
$Root = $PSScriptRoot
Set-Location -LiteralPath $Root
$RemoteUrl = 'https://github.com/NicolasChoukroun/Variable-mu-compressor.git'

function Step([string]$Text) { Write-Host ''; Write-Host "== $Text" -ForegroundColor Cyan }
function Fail([string]$Text) { Write-Host ''; Write-Host $Text -ForegroundColor Red; exit 1 }

# Console output in UTF-8, or a path with an accent or CJK comes back as '?' and a
# `git reset` built from it matches nothing. Guarded: a host without a console (a build
# runner) has no encoding to set, and that must not stop the commit.
try {
  $utf8 = New-Object System.Text.UTF8Encoding($false)
  [Console]::OutputEncoding = $utf8
  $OutputEncoding = $utf8
} catch { }

# ---------------------------------------------------------------------------
Step 'Finding git'

# A git installed since this terminal was opened is not on this process's PATH, and
# "git is not installed" would be a lie.
if (-not (Get-Command git -ErrorAction SilentlyContinue)) {
  $dirs = @(
    [Environment]::GetEnvironmentVariable('Path', 'Machine'),
    [Environment]::GetEnvironmentVariable('Path', 'User')
  ) -join ';'
  $extra = @()
  if ($env:ProgramFiles) { $extra += Join-Path $env:ProgramFiles 'Git\cmd' }
  if ($env:LOCALAPPDATA) { $extra += Join-Path $env:LOCALAPPDATA 'Programs\Git\cmd' }
  foreach ($dir in (($dirs + ';' + ($extra -join ';')) -split ';' | Where-Object { $_ } | Select-Object -Unique)) {
    try { $candidate = Join-Path $dir 'git.exe' } catch { continue }
    if (Test-Path -LiteralPath $candidate) { $env:PATH = "$dir;$env:PATH"; break }
  }
}
if (-not (Get-Command git -ErrorAction SilentlyContinue)) {
  Fail 'Git was not found. Install it from https://git-scm.com/download/win and open a new terminal.'
}
# The full path, resolved once. Everything below runs this, never the bare word `git`.
$GitExe = (Get-Command git).Source

# **Not named `Git`.** PowerShell looks for a function before an external program and
# ignores case, so a helper called `Git` that runs `& git ...` finds itself and recurses
# until the call stack gives out.
function Invoke-Git([string[]]$GitArgs) {
  # git writes progress to stderr; under 'Stop' that becomes a terminating error, so the
  # call is judged by its exit code instead.
  $prev = $ErrorActionPreference
  $ErrorActionPreference = 'Continue'
  try { $out = & $GitExe @GitArgs 2>&1 } finally { $ErrorActionPreference = $prev }
  if ($LASTEXITCODE -ne 0) {
    throw ("git {0} failed:`n{1}" -f ($GitArgs -join ' '), ($out -join "`n"))
  }
  # Emit nothing when git said nothing: `return $null` puts one $null into the pipeline,
  # and `@(...)` around that is a one-element array - a clean tree would look like one
  # changed path and the script would commit nothing.
  if ($null -ne $out) { $out }
}

# ---------------------------------------------------------------------------
Step 'Checking the repository'

# **A folder that is not a repository yet is set up here, not refused.** A hard stop
# ("Run: git init -b main") is correct for a clone, useless on a fresh copy of the
# sources or a new machine, which is exactly when the first commit is needed. Both steps
# are idempotent, so an existing repository is left exactly as it is. This matters for
# the one-command commit.ps1 at the top of D:\Claude Projects: it runs this script for
# every project, including this folder before it has ever been a repository.
if (-not (Test-Path -LiteralPath (Join-Path $Root '.git'))) {
  Write-Host '   no .git here: creating the repository on branch main' -ForegroundColor Yellow
  $null = Invoke-Git @('init', '-b', 'main')
  # the default branch name, for a git older than 2.28 that ignores `-b`
  $null = Invoke-Git @('symbolic-ref', 'HEAD', 'refs/heads/main')
}

# An operation left half-way must be finished before anything is committed: `git commit`
# would make a commit of its middle state.
foreach ($marker in @('MERGE_HEAD', 'rebase-merge', 'rebase-apply', 'CHERRY_PICK_HEAD', 'REVERT_HEAD')) {
  if (Test-Path -LiteralPath (Join-Path $Root ".git\$marker")) {
    Fail "A merge / rebase / cherry-pick is in progress (.git\$marker). Finish it, then run this again."
  }
}

# A stale index.lock blocks every write, and the message git prints for it ("Another git
# process seems to be running") is wrong once the process is gone. It is removed only
# when no git process is actually running, so a real commit is never disturbed.
$lock = Join-Path $Root '.git\index.lock'
if (Test-Path -LiteralPath $lock) {
  if (Get-Process git -ErrorAction SilentlyContinue) {
    Fail '.git\index.lock exists and a git process is running: close it and run this again.'
  }
  Remove-Item -LiteralPath $lock -Force
  Write-Host '   removed a stale .git\index.lock' -ForegroundColor Yellow
}

$null = @(Invoke-Git @('remote'))
# **`$OriginUrl`, not `$remoteUrl`.** PowerShell variable names are case-insensitive, so
# naming this one `$remoteUrl` wipes the `$RemoteUrl` constant above: a folder with no
# remote then ran `git remote add origin ""` and the placeholder check compared against
# nothing. (This is how the first run on a fresh folder failed on 2026-11-22.)
$OriginUrl = ''
try { $OriginUrl = [string](Invoke-Git @('config', '--get', 'remote.origin.url')) } catch { $OriginUrl = '' }
if (-not $OriginUrl) {
  Write-Host "   no origin remote: adding $RemoteUrl" -ForegroundColor Yellow
  $null = Invoke-Git @('remote', 'add', 'origin', $RemoteUrl)
  $OriginUrl = $RemoteUrl
}
if ($OriginUrl -match '<[A-Za-z]+>') {
  Fail ("origin is still the placeholder {0} - run: git remote set-url origin {1}" -f $OriginUrl, $RemoteUrl)
}

# An identity of this repository's own, if neither it nor the global config has one:
# `git commit` would stop with "Author identity unknown" after everything was staged.
$identName = ''
try { $identName = [string](& $GitExe config user.name 2>$null) } catch { }
if (-not $identName) {
  $null = & $GitExe config user.name 'NicolasChoukroun'
  Write-Host '   set a local user.name for this repository' -ForegroundColor Yellow
}
$identMail = ''
try { $identMail = [string](& $GitExe config user.email 2>$null) } catch { }
if (-not $identMail) {
  $null = & $GitExe config user.email '40539492+NicolasChoukroun@users.noreply.github.com'
  Write-Host '   set a local user.email for this repository' -ForegroundColor Yellow
}

# **`symbolic-ref`, not `rev-parse --abbrev-ref HEAD`.** The latter needs a commit to
# name: on a repository that was just created it fails with "ambiguous argument 'HEAD'",
# which is exactly the first run a fresh folder needs above. `symbolic-ref --short`
# reads the branch HEAD points at and answers `main` whether or not anything is committed.
$branch = ''
try { $branch = ([string](Invoke-Git @('symbolic-ref', '--short', 'HEAD'))).Trim() } catch { $branch = '' }
if (-not $branch) { Fail 'Detached HEAD: check out a branch (git checkout main) before committing.' }
Write-Host "   branch $branch  ->  $OriginUrl"

# ---------------------------------------------------------------------------
Step 'Looking at the changes'

# A clean tree is not the end: commits made earlier on this PC may not be on GitHub yet,
# and those are exactly what the macOS / Linux build needs to see.
$status = @(Invoke-Git @('status', '--porcelain'))
$hasChanges = ($status.Count -gt 0)
if ($hasChanges) {
  Write-Host ("   {0} path(s) changed" -f $status.Count)
} else {
  Write-Host '   working tree is clean' -ForegroundColor DarkGray
}

$committed = $false
# **Empty when nothing is committed yet.** `rev-parse --short HEAD` is a fatal error on a
# repository whose first commit is the one below ("Needed a single revision"), so the first
# run on a fresh folder would stop right here - which is exactly what happened on
# 2026-11-22. An unborn branch simply has no HEAD to name.
$head = ''
try { $head = ([string](Invoke-Git @('rev-parse', '--short', 'HEAD'))).Trim() } catch { $head = '' }
if ($hasChanges) {
  $null = Invoke-Git @('add', '-A')

  $staged = @(Invoke-Git @('diff', '--cached', '--name-only'))

  # Build output and editor droppings are picked up by `git add -A` when an ignore rule
  # is missing; committing them is how a repository grows without bound. They are taken
  # out of the commit again (the files stay on disk, nothing is deleted).
  #
  # **The cargo workspace writes to the ROOT target\** (engine, plugin and src-tauri are
  # members), the app's frontend is generated into ui\dist\, and node_modules is npm's.
  # `.github\workflows\build.yml` IS tracked - it is the macOS/Linux build.
  $junkPatterns = @(
    # binaries\ is the deliverables folder and is git-ignored, except its .gitkeep.
    '^target/', '^binaries/(?!\.gitkeep$)', '^binaries-old/', '^node_modules/',
    '^ui/node_modules/', '^ui/dist/', '^ui/\.vite/',
    '^engine/target/', '^plugin/target/', '^src-tauri/target/',
    '^src-tauri/gen/', '^preview/', '^\.ftp-state\.json$',
    '^vite\.config\.ts\.timestamp-', '^website/dist/'
  )
  $junkStaged = @($staged | Where-Object {
    $p = $_; $hit = $false
    foreach ($re in $junkPatterns) { if ($p -match $re) { $hit = $true; break } }
    $hit
  })
  if ($junkStaged.Count -and -not $Force) {
    # **`git reset HEAD` needs a HEAD.** On the very first commit of a new repository the
    # branch has no commit yet, and `reset` stops with "Failed to resolve 'HEAD'" - one
    # stray build file would have made the first commit impossible. `rm --cached` takes the
    # paths out of the index whether or not anything has been committed.
    $hasHead = $false
    try { $null = Invoke-Git @('rev-parse', '--verify', '-q', 'HEAD'); $hasHead = $true } catch { }
    $reset = @('reset', '-q', 'HEAD', '--') + $junkStaged
    if (-not $hasHead) { $reset = @('rm', '-q', '--cached', '--ignore-unmatch', '--') + $junkStaged }
    $null = Invoke-Git $reset
    Write-Host ("   left out {0} build / editor file(s):" -f $junkStaged.Count) -ForegroundColor Yellow
    $junkStaged | Select-Object -First 6 | ForEach-Object { Write-Host "      $_" -ForegroundColor DarkGray }
    if ($junkStaged.Count -gt 6) { Write-Host ("      ... and {0} more" -f ($junkStaged.Count - 6)) -ForegroundColor DarkGray }
    Write-Host '   (they stay on disk; add them to .gitignore, or run with -Force to commit them)' -ForegroundColor DarkGray
    $staged = @(Invoke-Git @('diff', '--cached', '--name-only'))
  }

  # **Build output that is already tracked is taken out of the repository.** .gitignore
  # only covers UNTRACKED files: an installer committed before the rule existed stays
  # tracked, keeps being committed, and stays in the repository for good. `git rm
  # --cached` untracks it: the file stays on disk, and this commit removes it from the
  # tree. Done on every run, so the state cannot drift back.
  $binaryDirs = @('binaries', 'binaries-old', 'website/dist/downloads')
  $stillTracked = @()
  foreach ($d in $binaryDirs) {
    if (@(Invoke-Git @('ls-files', '--', $d)).Count) { $stillTracked += $d }
  }
  if ($stillTracked.Count) {
    $null = Invoke-Git (@('rm', '-r', '-q', '--cached', '--') + $stillTracked)
    Write-Host ("   untracked build output already in git: {0}" -f ($stillTracked -join ', ')) -ForegroundColor Yellow
    Write-Host '   (the files stay on disk; this commit takes them out of the repository)' -ForegroundColor DarkGray
    $staged = @(Invoke-Git @('diff', '--cached', '--name-only'))
  }

  # **Nothing near GitHub's limit may leave this PC.** GitHub warns from 50 MB and
  # refuses the whole push above 100 MB per file (GH001) - and it refuses it *after* the
  # commit exists, so the only way out is to rewrite the commit. Cheaper to stop here.
  #
  # **Only what is being ADDED or MODIFIED counts.** `git rm --cached` stages a
  # *deletion*: the index drops the file but it is still on disk, so its size is real.
  # --diff-filter=AMR leaves deletions out; a rename puts the new path last, which is
  # the one that will be stored.
  $tooBig = @()
  foreach ($line in @(Invoke-Git @('diff', '--cached', '--name-status', '--diff-filter=AMR'))) {
    $parts = @($line -split "`t")
    if ($parts.Count -lt 2) { continue }
    $p = $parts[$parts.Count - 1]
    try { $size = (Get-Item -LiteralPath (Join-Path $Root $p) -ErrorAction Stop).Length } catch { continue }
    if ($size -gt 45MB) { $tooBig += [pscustomobject]@{ Path = $p; MB = ($size / 1MB) } }
  }
  if ($tooBig.Count) {
    foreach ($b in $tooBig) { Write-Host ("      {0}  {1:N1} MB" -f $b.Path, $b.MB) -ForegroundColor Red }
    Fail @"
   These file(s) are too large for GitHub: it refuses a push holding anything over 100 MB
   per file (and warns from 50 MB). Build output does not belong in the repository at all.

       git rm -r --cached binaries
       .\commit.ps1

   binaries\ then stays on disk and out of git (.gitignore lists it). Nothing was committed.
"@
  }

  # binaries\ is git-ignored, so a staged binary should be impossible. If one is here, an
  # ignore rule broke - worth a line before it is pushed, never silently shipped.
  $notable = @($staged | Where-Object {
    $p = $_
    ($p -match '^(binaries|binaries-old)/') -or
    ($p -match '\.(exe|dll|dylib|so|pdb|zip|dmg|pkg|deb|rpm|AppImage|vst3|clap)$')
  })
  if ($notable.Count) {
    $bytes = 0
    foreach ($p in $notable) {
      try { $bytes += (Get-Item -LiteralPath (Join-Path $Root $p)).Length } catch { }
    }
    Write-Host ("   WARNING: {0} file(s) of build output are staged ({1:n1} MB)" -f $notable.Count, ($bytes / 1MB)) -ForegroundColor Yellow
    $notable | Select-Object -First 5 | ForEach-Object { Write-Host "      $_" -ForegroundColor DarkGray }
    Write-Host '   binaries\ is git-ignored, so an ignore rule has broken.' -ForegroundColor Yellow
  }

  if (-not $staged.Count) {
    Write-Host '   nothing to commit after leaving the build output out' -ForegroundColor DarkGray
  } else {
    if (-not $Message) {
      $groups = @($staged | ForEach-Object { ($_ -split '/')[0] } | Select-Object -Unique | Sort-Object)
      # The reference is plugin\Cargo.toml - the number buildwin.ps1 bumps. Read through
      # the shared helper so this cannot disagree with the build scripts; a missing
      # helper must not stop a commit, so it falls back to no version in the message.
      $version = ''
      try {
        . (Join-Path $Root 'scripts\release-artifacts.ps1')
        $version = Get-AppVersion $Root
      } catch { $version = '' }
      $tail = ($groups | Select-Object -First 6) -join ', '
      if ($groups.Count -gt 6) { $tail = $tail + ', ...' }
      if ($version) { $Message = "VariableMUCompressor v$version - update $tail" }
      else { $Message = "VariableMUCompressor - update $tail" }
    }
    Write-Host ("   {0} file(s) staged" -f $staged.Count)
    Write-Host "   message: $Message"
    $null = Invoke-Git @('commit', '-m', $Message)
    $head = ([string](Invoke-Git @('rev-parse', '--short', 'HEAD'))).Trim()
    $committed = $true
    Write-Host "   commit $head" -ForegroundColor Green
  }
}

if ($NoPush) {
  Step 'Done (not pushed: -NoPush)'
  if ($committed) { Write-Host "   commit $head on $branch" }
  Write-Host "   push later with: git push origin $branch"
  exit 0
}

# ---------------------------------------------------------------------------
Step 'Pushing'

# git push, retried when GitHub fails on its side (500, a dropped connection), with the
# reason spelled out for the failures that have one - "git push failed" alone sends you
# looking for a login problem that is not there.
function Invoke-GitPush([string[]]$PushArgs = @()) {
  $prev = $ErrorActionPreference
  $ErrorActionPreference = 'Continue'   # git writes progress to stderr: not an error
  try {
    for ($try = 1; $try -le 3; $try++) {
      $out = @(& $GitExe push @PushArgs 2>&1 | ForEach-Object { "$_" })
      $code = $LASTEXITCODE
      foreach ($line in $out) { if ($line.Trim()) { Write-Host ("   " + $line) -ForegroundColor DarkGray } }
      if ($code -eq 0) { return }
      $text = $out -join "`n"
      if ($text -match 'Authentication failed|could not read Username|Invalid username or password|Permission to .* denied|returned error: 403') {
        throw 'git push failed: GitHub refused the login (run: gh auth login, or check Windows Credential Manager)'
      }
      # **"Repository not found" is permanent, not a server hiccup.** GitHub answers 404
      # when the repository does not exist, or when the login cannot see it (a private
      # repository, or a token scoped to other repositories). Retrying for 60 s and then
      # blaming githubstatus.com sends you looking for an outage that is not there.
      if ($text -match 'Repository not found|does not appear to be a git repository|repository .* not found') {
        throw 'git push failed: GitHub does not know this repository - it does not exist there, or this login cannot see it. Create it on GitHub (or fix the origin URL), then run this again.'
      }
      if ($text -match 'GH013|push protection|secret scanning') {
        throw 'git push failed: GitHub push protection found a secret in a commit (see the message above)'
      }
      # **A refused push is not retried.** GitHub rejects a commit holding a file over
      # 100 MB with a pre-receive hook, which looks like a server failure but is
      # permanent: three attempts cannot change it. Reported once, with the way out.
      if ($text -match 'pre-receive hook declined|exceeds GitHub.s file size limit|GH001|Large files detected') {
        throw @"
git push failed: GitHub refused the push because a commit holds a file too large for it
     (over 100 MB per file; it warns from 50 MB). Nothing was uploaded.
     Those are build artifacts - keep them out of git:
         git rm -r --cached binaries
         .\commit.ps1
"@
      }
      if ($text -match 'non-fast-forward|fetch first|\[(?:remote )?rejected\]') {
        throw 'git push failed: GitHub has commits this computer does not have - run git pull first'
      }
      if ($try -lt 3) {
        $wait = 10 * $try
        Write-Host ("   GitHub failed on its side, trying again in {0} s ({1}/3)..." -f $wait, $try) -ForegroundColor Yellow
        Start-Sleep -Seconds $wait
      }
    }
    throw "git push failed 3 times on GitHub's side (server error or network) - see https://www.githubstatus.com and run this again later"
  } finally { $ErrorActionPreference = $prev }
}

try {
  $upstream = ''
  try { $upstream = ([string](Invoke-Git @('rev-parse', '--abbrev-ref', '--symbolic-full-name', '@{u}'))).Trim() } catch { $upstream = '' }
  $hasUpstream = ($upstream -and $upstream -ne '@{u}')

  if (-not $hasUpstream) {
    # First push of this branch (also the first push of a repository that exists on
    # GitHub with no commits yet): -u records the upstream so the next run needs
    # nothing typed.
    Write-Host "   first push of ${branch}: setting its upstream" -ForegroundColor Yellow
    Invoke-GitPush @('-u', 'origin', $branch)
    Write-Host "   pushed $branch to origin, upstream set" -ForegroundColor Green
  } else {
    # Learn what GitHub has, so a push that would be refused is not attempted.
    $null = Invoke-Git @('fetch', '--quiet', 'origin')
    $ahead = [int]([string](Invoke-Git @('rev-list', '--count', '@{u}..HEAD'))).Trim()
    $behind = [int]([string](Invoke-Git @('rev-list', '--count', 'HEAD..@{u}'))).Trim()

    if ($behind -gt 0) {
      Write-Host ("   GitHub has {0} commit(s) this computer does not have - run: git pull" -f $behind) -ForegroundColor Yellow
      if ($ahead -gt 0) { Write-Host ("   ({0} local commit(s) still waiting to be pushed)" -f $ahead) -ForegroundColor Yellow }
      Write-Host '   nothing was lost: the commit above is safe on this PC' -ForegroundColor DarkGray
      exit 1
    }
    if ($ahead -eq 0) {
      Write-Host '   up to date with GitHub: nothing to push' -ForegroundColor Green
    } else {
      Invoke-GitPush
      Write-Host ("   pushed {0} commit(s) to origin" -f $ahead) -ForegroundColor Green
    }
  }
} catch {
  Write-Host ''
  Write-Host ("   ERROR: {0}" -f $_.Exception.Message) -ForegroundColor Red
  exit 1
}

Step 'Done'
Write-Host ("   Variable MU Compressor, commit {0}, branch {1}" -f $head, $branch)
Write-Host '   GitHub Actions builds macOS / Linux from what is now on origin:'
Write-Host '   .\buildmac.ps1  /  .\buildunix.ps1   then  .\buildweb.ps1  (last: it uploads)'
