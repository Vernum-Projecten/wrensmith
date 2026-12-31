# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0

# Fails when a program asks for a DLL that Windows does not bring, such as VCRUNTIME140.dll. A computer
# of a developer often has that one, so the file alone proves nothing. Its product name does.
#   check-dlls.ps1 <program>... | check-dlls.ps1 -SelfTest
# https://learn.microsoft.com/en-us/cpp/build/reference/dependents
param([switch] $SelfTest, [Parameter(ValueFromRemainingArguments)] [string[]] $Programs)
$ErrorActionPreference = 'Stop'

function Find-Dumpbin {
  $finder = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
  $found = & $finder -latest -products * -find 'VC\Tools\MSVC\*\bin\Hostx64\x64\dumpbin.exe' | Select-Object -Last 1
  if (-not $found) { throw 'dumpbin is not on this computer' }
  $found
}

# Returns the DLLs of a program that do not belong to Windows.
function Get-Stranger([string] $Program) {
  $said = & $script:dumpbin /nologo /dependents $Program
  if ($LASTEXITCODE -ne 0) { throw "dumpbin cannot read $Program" }
  # Two spaces more than the headings, for normal and for delayed ones.
  $names = $said | Where-Object { $_ -match '^\s{4}(\S+\.dll)\s*$' } | ForEach-Object { $Matches[1] }
  if (-not $names) { throw "$Program names no DLL, which cannot be true" }
  foreach ($name in $names) {
    # A set of names that Windows resolves itself:
    # https://learn.microsoft.com/en-us/windows/win32/apiindex/windows-apisets
    if ($name -match '^(api|ext)-ms-') { continue }
    # Windows brings the library for Unicode since 2017, with the name of its makers:
    # https://learn.microsoft.com/en-us/windows/win32/intl/international-components-for-unicode--icu-
    if ($name -in 'icu.dll', 'icuuc.dll', 'icuin.dll') { continue }
    $file = Join-Path $env:SystemRoot "System32\$name"
    $product = if (Test-Path $file) { (Get-Item $file).VersionInfo.ProductName }
    if ($product -notlike '*Windows*Operating System*') { $name }
  }
}

$script:dumpbin = Find-Dumpbin
if ($SelfTest) {
  $folder = New-Item -ItemType Directory (Join-Path $env:TEMP "dlls-$([guid]::NewGuid())")
  'fn main() { println!("{:?}", std::env::args().collect::<Vec<_>>()); }' | Set-Content "$folder\try.rs"
  rustc "$folder\try.rs" -C target-feature=-crt-static -o "$folder\with.exe"
  rustc "$folder\try.rs" -C target-feature=+crt-static -o "$folder\without.exe"
  if ((Get-Stranger "$folder\with.exe") -notcontains 'VCRUNTIME140.dll') { throw 'VCRUNTIME140.dll was not found' }
  $strangers = Get-Stranger "$folder\without.exe"
  if ($strangers) { throw "a normal program was refused: $strangers" }
  'check-dlls.ps1: self-test passed'
  exit 0
}
if (-not $Programs) { throw 'usage: check-dlls.ps1 <program>...' }
$bad = $false
foreach ($program in $Programs) {
  $strangers = Get-Stranger $program
  if ($strangers) {
    $bad = $true
    "$program needs what Windows does not bring: $($strangers -join ', ')"
  } else {
    "${program}: Windows brings everything"
  }
}
if ($bad) { exit 1 }
