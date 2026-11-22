<#
  Copy this file to ftp-config.ps1 and fill in the four values.
  ftp-config.ps1 is git-ignored: the password must never reach the repository.
#>

# The FTP host, without the scheme.
$FtpHost = 'ftp.example.com'

# The account that may write to the site. The Nikkoid sites share one server account;
# only the folder differs.
$FtpUser = 'user'
$FtpPass = 'password'

# The web root of THIS product, relative to the host's root - the folder that holds
# index.html after an upload. The server lays the sites out as /http/<domain>:
#     /http/nikkoid.com
#     /http/variablemu.nikkoid.com
$FtpBasePath = '/http/variablemu.nikkoid.com'
