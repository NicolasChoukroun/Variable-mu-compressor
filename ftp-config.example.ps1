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
# index.html after an upload. It is the folder named after the domain, at the top of
# the account:
#     /variablemu.nikkoid.com
#     /NikVerb.nikkoid.com
# **Not** /http/<domain>/: that older folder sits on the same account and is not served,
# so an upload there succeeds and the site stays empty.
$FtpBasePath = '/variablemu.nikkoid.com'
