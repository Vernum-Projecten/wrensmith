# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0

# Signs programs and packages for Windows with the certificate at Certum (ADR 0008).
#   sign.ps1 -Fetch <file>               gets jsign by its hash, before a secret is there
#   sign.ps1 -Tool <file> <files>        signs the files, and then checks them
#   sign.ps1 -Check <files>              has each file the signature of our publisher, and the time of it?
# It reads CERTUM_EMAIL and CERTUM_OTP.
# https://ebourg.github.io/jsign/#example-certumcloud
# Without this the first file would be taken for the one of -Fetch.
[CmdletBinding(PositionalBinding = $false)]
param([string] $Fetch, [string] $Tool, [switch] $Check, [Parameter(ValueFromRemainingArguments)] [string[]] $Files)
$ErrorActionPreference = 'Stop'

if ($Fetch) {
  Invoke-WebRequest 'https://github.com/ebourg/jsign/releases/download/7.7/jsign-7.7.jar' -OutFile $Fetch -MaximumRetryCount 3 -RetryIntervalSec 10
  if ((Get-FileHash $Fetch).Hash -ne '61045bff112a523422fc0a8aa90b45c3606666608ad07b180809adc25dea4db1') { throw 'jsign is another file than the one that we looked at' }
  exit
}
if (-not $Files) { throw 'no file was named' }
if ($Tool) {
  if (-not $env:CERTUM_EMAIL -or -not $env:CERTUM_OTP) { throw 'the email address or the secret for Certum is missing' }
  # As a variable, because every program of this computer can read the words that another one was started with.
  $env:CERTUM_LOGIN = "$env:CERTUM_EMAIL|$env:CERTUM_OTP"
  # The time lets a signature count after the certificate has ended.
  # It keeps its sign-in for the next time, in a folder that goes away here.
  $kept = (New-Item -ItemType Directory (Join-Path ([IO.Path]::GetTempPath()) "signing-$([guid]::NewGuid())")).FullName
  java "-Djsign.cachedir=$kept" -jar $Tool --storetype CERTUMCLOUD --storepass env:CERTUM_LOGIN --alg SHA-256 --name Wrensmith --url https://wrensmith.eu `
    --tsaurl http://time.certum.pl --tsmode RFC3161 @Files
  $ended = $LASTEXITCODE
  Remove-Item -Recurse $kept
  if ($ended -ne 0) { throw 'jsign did not sign' }
  # Certum takes each code once, and a code is the same for 30 seconds. The next time needs another one.
  Start-Sleep 30
}
# Microsoft's own tool looks at it, and not the one that signed.
# https://learn.microsoft.com/en-us/windows/win32/seccrypto/signtool
$kit = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows Kits\Installed Roots').KitsRoot10
$signtool = Get-Item (Join-Path $kit 'bin\10.*\x64\signtool.exe') | Select-Object -Last 1
foreach ($file in $Files) {
  & $signtool verify /pa /all /tw $file
  if ($LASTEXITCODE -ne 0) { throw "$file has no right signature, or not the time of it" }
  $signature = Get-AuthenticodeSignature $file
  # The certificate that we use names a person behind these words.
  if ($signature.SignerCertificate.Subject -notmatch 'CN="?Open Source Developer') { throw "somebody else signed $file" }
  Write-Host "$file is signed"
}
