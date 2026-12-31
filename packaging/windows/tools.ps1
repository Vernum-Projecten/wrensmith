# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0

# Puts WiX 7 and its windows in a folder, by their hash. NuGet can fetch nothing else.
#   tools.ps1 <new folder>
# https://learn.microsoft.com/en-us/dotnet/core/tools/dotnet-tool-install
param([Parameter(Mandatory)] [string] $Folder)
$ErrorActionPreference = 'Stop'
$version = '7.0.1'
$packages = @{
  'wix' = '25209a1f73b20106621f11abe5e1a4e87c1d9f5c596795d246de7bb64446df17'
  'wixtoolset.ui.wixext' = '4bcb634063d9db9f085f80dae9766083b0f6251aa951c8084ea6b7c3e0399293'
}
$Folder = (New-Item -ItemType Directory $Folder).FullName
foreach ($name in $packages.Keys) {
  $file = Join-Path $Folder "$name.$version.nupkg"
  Invoke-WebRequest "https://api.nuget.org/v3-flatcontainer/$name/$version/$name.$version.nupkg" -OutFile $file -MaximumRetryCount 3 -RetryIntervalSec 10
  if ((Get-FileHash $file -Algorithm SHA256).Hash -ne $packages[$name]) { throw "$name is another file than the one that we looked at" }
}
$config = Join-Path $Folder 'nuget.config'
"<configuration><packageSources><clear /><add key=`"here`" value=`"$Folder`" /></packageSources></configuration>" | Set-Content $config
dotnet tool install wix --version $version --tool-path $Folder --configfile $config
if ($LASTEXITCODE -ne 0) { throw 'WiX could not be installed' }
Expand-Archive (Join-Path $Folder "wixtoolset.ui.wixext.$version.nupkg") (Join-Path $Folder 'ui')
