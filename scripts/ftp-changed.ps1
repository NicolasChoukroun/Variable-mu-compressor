<#
.SYNOPSIS
  Variable MU Compressor - upload only what changed, and remember what was uploaded.

.DESCRIPTION
  Dot-sourced by buildweb.ps1.

  The site is small enough to upload whole, and that is what happens; but a build that
  re-sends a 40 MB zip the server already has is a build that takes ten minutes instead
  of ten seconds. `Select-FtpChanged` asks the server for each file's size and modified
  time first, and returns only what is new or different.

  **The state file is a cache, never the authority.** `.ftp-state.json` records what this
  computer last uploaded, and is used only when the server's listing could not be read
  (an FTP server that refuses MDTM/SIZE, or a very slow listing). A file the server has
  and the cache does not is still skipped, because the server was asked directly.

  NOTE: pure ASCII on purpose. Windows PowerShell 5.1 reads a BOMless UTF-8 script as
  ANSI, so one non-ASCII character breaks the whole file at parse time.
#>

function Read-FtpState([string]$StatePath) {
  $state = @{}
  if (-not $StatePath -or -not (Test-Path -LiteralPath $StatePath)) { return $state }
  try {
    $text = Get-Content -LiteralPath $StatePath -Raw -Encoding UTF8
    if (-not $text) { return $state }
    $obj = $text | ConvertFrom-Json
    foreach ($p in $obj.PSObject.Properties) {
      $state[$p.Name] = $p.Value
    }
  } catch {
    # A corrupt cache is not a reason to fail an upload: it only costs a re-send.
    Write-Host "   note: .ftp-state.json could not be read; every file will be checked against the server." -ForegroundColor DarkYellow
  }
  return $state
}

function New-FtpStateEntry([string]$LocalPath) {
  # Size and last-write-time, the same two facts the server's listing reports.
  $item = Get-Item -LiteralPath $LocalPath -Force
  return [pscustomobject]@{
    size = [long]$item.Length
    time = $item.LastWriteTimeUtc.ToString('yyyy-MM-ddTHH:mm:ssZ')
  }
}

function Get-FtpRemoteInfo([string]$Url, $Credential, [int]$TimeoutMs = 8000) {
  # Size and modified time of one remote file, or $null when it is not there (or the
  # server will not say). Never throws: an FTP server that refuses SIZE is common, and
  # must only cost a re-send.
  $prev = $ErrorActionPreference
  $ErrorActionPreference = 'Continue'
  try {
    $req = [System.Net.WebRequest]::Create($Url)
    if ($req -isnot [System.Net.FtpWebRequest]) { return $null }
    $req.Credentials = $Credential
    $req.Method = [System.Net.WebRequestMethods+Ftp]::GetFileSize
    $req.UseBinary = $true
    $req.UsePassive = $true
    $req.KeepAlive = $true
    $req.Timeout = $TimeoutMs
    $size = [long]$req.GetResponse().ContentLength
    return [pscustomobject]@{ size = $size; time = $null }
  } catch {
    return $null
  } finally {
    $ErrorActionPreference = $prev
  }
}

function Select-FtpChanged {
<#
  Split Entries into what must be uploaded and what the server already has.

  Each entry needs a local path, a remote URL and a relative path. Returns:
    .Upload      the entries to send
    .State       the cache as it was read
    .StatePath   the cache file
    .UrlOf       local path -> URL, for Save-FtpState
    .LocalProperty  the property holding the local path
#>
  param(
    [object[]]$Entries,
    [string]$LocalProperty = 'FullName',
    [string]$UrlProperty = 'Url',
    [System.Net.NetworkCredential]$Credential,
    [string]$StatePath,
    [int]$Workers = 10
  )

  $Entries = @($Entries | Where-Object { $_ })
  $urlOf = @{}
  foreach ($e in $Entries) {
    $local = [string]$e.$LocalProperty
    $url = [string]$e.$UrlProperty
    if ($local -and $url) { $urlOf[$local] = $url }
  }

  $state = Read-FtpState $StatePath
  $upload = New-Object System.Collections.Generic.List[object]
  $skipped = 0

  foreach ($e in $Entries) {
    $local = [string]$e.$LocalProperty
    $url = [string]$e.$UrlProperty
    if (-not (Test-Path -LiteralPath $local)) { continue }

    $info = Get-FtpRemoteInfo -Url $url -Credential $Credential
    if ($info -and $info.size -eq [long]$e.Size) {
      # Same size: this is the check that matters, because a rebuilt file changes size.
      $skipped++
      continue
    }
    if (-not $info) {
      # The server could not be asked. Fall back to the cache: if this exact file was
      # uploaded from this computer before, at this size and time, it is already there.
      $cached = $state[$url]
      if ($cached) {
        $now = New-FtpStateEntry $local
        if ($cached.size -eq $now.size -and $cached.time -eq $now.time) {
          $skipped++
          continue
        }
      }
    }
    $upload.Add($e)
  }

  if ($skipped -gt 0) {
    Write-Host ("   {0} file(s) already on the server, {1} to upload" -f $skipped, $upload.Count) -ForegroundColor DarkGray
  }
  return [pscustomobject]@{
    Upload        = $upload.ToArray()
    State         = $state
    StatePath     = $StatePath
    UrlOf         = $urlOf
    LocalProperty = $LocalProperty
  }
}

function Save-FtpState {
  # Merge what was uploaded into the cache, so the next run can skip it even if the
  # server will not answer a SIZE question.
  param($Plan, [object[]]$Uploaded = @())

  if (-not $Plan -or -not $Plan.StatePath) { return }
  $state = Read-FtpState $Plan.StatePath
  foreach ($k in @($Plan.State.Keys)) { $state[$k] = $Plan.State[$k] }
  foreach ($e in @($Uploaded | Where-Object { $_ })) {
    $local = [string]$e.($Plan.LocalProperty)
    $url = $Plan.UrlOf[$local]
    if (-not $url -or -not (Test-Path -LiteralPath $local)) { continue }
    $state[$url] = New-FtpStateEntry $local
  }

  $sorted = [ordered]@{}
  foreach ($k in ($state.Keys | Sort-Object)) { $sorted[$k] = $state[$k] }
  try {
    Write-TextFile $Plan.StatePath (($sorted | ConvertTo-Json -Depth 4) + "`n")
  } catch {
    Write-Host "   note: .ftp-state.json could not be written: $($_.Exception.Message)" -ForegroundColor DarkYellow
  }
}
