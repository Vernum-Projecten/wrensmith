# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0

# Makes the .msi from the two programs, dxcompiler.dll and the folder with licences (ADR 0047), and prints its path.
#   package.ps1 <folder with the programs> <folder for the result> <folder of tools.ps1> <version>
param(
  [Parameter(Mandatory)] [string] $Programs,
  [Parameter(Mandatory)] [string] $Out,
  [Parameter(Mandatory)] [string] $Tools,
  [Parameter(Mandatory)] [string] $Version
)
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$icon = Join-Path $here '..\..\docs\design\brand\icon.ico'
# The owner accepted the terms for Wrensmith on 31 December 2026 (ADR 0047):
# https://docs.firegiant.com/wix/osmf/
$terms = '-acceptEula', 'wix7'

# Returns what one column of a table in a package holds for a key.
function Get-Cell([string] $Package, [string] $Table, [string] $Column, [string] $Key, [string] $Value) {
  $base = (New-Object -ComObject WindowsInstaller.Installer).OpenDatabase($Package, 0)
  $view = $base.OpenView("SELECT ``$Column`` FROM ``$Table`` WHERE ``$Key``='$Value'")
  $null = $view.Execute()
  $row = $view.Fetch()
  $null = $view.Close()
  if ($row) { $row.StringData(1) }
}

function Invoke-Wix {
  & (Join-Path $Tools 'wix.exe') @args | Out-Host
  if ($LASTEXITCODE -ne 0) { throw "wix $($args[0]) failed" }
}

# Paints the picture beside the text, in twice the size, for screens with small dots.
function New-Picture([string] $File, [int] $Width, [int] $Height, [int] $Logo, [int] $Left, [string] $From, [string] $To) {
  $picture = [Drawing.Bitmap]::new($Width, $Height, [Drawing.Imaging.PixelFormat]::Format24bppRgb)
  $paint = [Drawing.Graphics]::FromImage($picture)
  $paint.InterpolationMode = 'HighQualityBicubic'
  $all = [Drawing.Rectangle]::new(0, 0, $Width, $Height)
  $top = [Drawing.ColorTranslator]::FromHtml($From)
  $bottom = [Drawing.ColorTranslator]::FromHtml($To)
  $colours = [Drawing.Drawing2D.LinearGradientBrush]::new($all, $top, $bottom, 90)
  $paint.FillRectangle($colours, $all)
  $mark = [Drawing.Icon]::new((Resolve-Path $icon).Path, 256, 256).ToBitmap()
  $paint.DrawImage($mark, $Left, [int](($Height - $Logo) / 2), $Logo, $Logo)
  $picture.Save($File, [Drawing.Imaging.ImageFormat]::Bmp)
  $paint.Dispose(); $picture.Dispose()
}

# The page of the installer shows the same file that lies beside the programs. Windows shows no other text than RTF there:
# https://learn.microsoft.com/en-us/windows/win32/msi/scrollabletext-control
function New-Terms([string] $From, [string] $File) {
  $lines = @(Get-Content $From -Encoding utf8)
  if ("$lines" -match '[^\x20-\x7e]') { throw "$From has a letter that is no ASCII, and RTF would need another way to write it" }
  $lines = $lines -replace '([\\{}])', '\$1'
  $lines[0] = "{\b $($lines[0])}"
  # Without a colour it has the one of Windows, also with high contrast.
  '{\rtf1\ansi\deff0{\fonttbl{\f0 Segoe UI;}}\f0\fs18 ' + ($lines -join "\par`r`n") + '}' | Set-Content $File -Encoding ascii -NoNewline
}

foreach ($name in 'wrensmith.exe', 'wrensmith_engine.exe', 'dxcompiler.dll', 'licences\microsoft-runtime.txt') {
  if (-not (Test-Path (Join-Path $Programs $name))) { throw "$name is missing in $Programs" }
}
# During an update, Windows Installer replaces a program by the version inside it.
# The one of a test version such as 0.3.0-beta.1 comes from crates/wrensmith/build/number.rs, and the package has the same.
$number = (Get-Item (Join-Path $Programs 'wrensmith.exe')).VersionInfo.FileVersionRaw.ToString(3)
if ($Version -notlike '*-*') { $number = $Version }
foreach ($name in 'wrensmith.exe', 'wrensmith_engine.exe') {
  $told = (Get-Item (Join-Path $Programs $name)).VersionInfo
  $seen = "$($told.ProductName) $($told.ProductVersion), $($told.FileVersionRaw)"
  if ($seen -ne "Wrensmith $Version, $number.0") { throw "$name says '$seen' in its properties, and this is $Version" }
}
# The list of apps shows the number beside the name, and the number of a test version says nothing to a person.
$called = if ($number -eq $Version) { 'Wrensmith' } else { "Wrensmith $Version" }
# The page has no room for more than that.
$title = if ($number -eq $Version) { "Install Wrensmith $Version" } else { $called }
Add-Type -AssemblyName System.Drawing
$Programs = (Resolve-Path $Programs).Path
$Out = (New-Item -ItemType Directory -Force $Out).FullName
$work = Join-Path $Out "work-$Version"
New-Item -ItemType Directory $work | Out-Null
New-Picture (Join-Path $work 'side.bmp') 302 634 190 56 '#2a6175' '#0c2832'
New-Picture (Join-Path $work 'banner.bmp') 986 116 84 880 '#f0f0f0' '#f0f0f0'
New-Terms (Join-Path $Programs 'licences\microsoft-runtime.txt') (Join-Path $work 'terms.rtf')
$size = [Math]::Ceiling((Get-ChildItem $Programs -Recurse -File | Measure-Object Length -Sum).Sum / 1MB)

$made = Join-Path $Out "Wrensmith-$Version-windows-x86_64.msi"
Invoke-Wix build @terms -arch x64 -pdbtype none -intermediatefolder $work -out $made `
  -ext (Join-Path $Tools 'ui\wixext7\WixToolset.UI.wixext.dll') `
  -d "Version=$Version" -d "Number=$number" -d "Name=$called" -d "Title=$title" -d "Programs=$Programs" -d "Icon=$icon" -d "Pictures=$work" -d "Terms=$work\terms.rtf" -d "Size=$size" `
  (Join-Path $here 'wrensmith.wxs') (Join-Path $here 'pages.wxs')
# These three ask for a value in the registry for each file, for users who take their profile to another
# computer. This package is for one user, and its files stay in the part that never travels:
# https://learn.microsoft.com/en-us/windows/win32/msi/ice-reference
Invoke-Wix msi validate @terms -sice ICE38 -sice ICE64 -sice ICE91 $made
Remove-Item -Recurse $work
# Every version has to know the programs by the ids of version 0.1.0. With another one, an update removes the new file
# together with the old version. WiX makes the one of the app from its path, and wrensmith.wxs names the other.
$ids = @{
  App = '{61C966D7-068F-56DE-8EC6-83EC0459A035}'
  Engine = '{CE2FBC38-A180-4087-9352-E25C875B9877}'
  Compiler = '{CE2FBC38-A180-4087-9352-E25C875B9877}'
}
foreach ($file in $ids.Keys) {
  $component = Get-Cell $made File Component_ File $file
  $id = Get-Cell $made Component ComponentId Component $component
  if ($id -ne $ids[$file]) { throw "$file is in the component $id, and not in $($ids[$file])" }
}
# The package is open until every object of it is gone.
[GC]::Collect()
[GC]::WaitForPendingFinalizers()
$made
