# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0

# Builds dxcompiler.dll from the source of its makers (ADR 0040). It leaves out what we do not use: SPIR-V, the
# tests and the converter for old shaders. Two builds with the same tools give the same file, bit by bit.
# https://github.com/microsoft/DirectXShaderCompiler/blob/v1.10.2611/docs/BuildingAndTestingDXC.rst
#   build.ps1 <source> <new folder for the result>
param([Parameter(Mandatory)] [string] $Source, [Parameter(Mandatory)] [string] $Out)
$ErrorActionPreference = 'Stop'

$finder = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$studio = & $finder -latest -products * -property installationPath
cmd /c "call `"$studio\VC\Auxiliary\Build\vcvarsall.bat`" x64 && set" | ForEach-Object {
  if ($_ -match '^([^=]+)=(.*)$') { Set-Item "env:$($Matches[1])" $Matches[2] }
}
if (-not $env:VCToolsVersion) { throw 'the C++ compiler is not on this computer' }

$work = Join-Path (Split-Path $Source) 'build'
$options = @(
  '-DCMAKE_BUILD_TYPE=Release', '-DCMAKE_C_COMPILER=cl', '-DCMAKE_CXX_COMPILER=cl'
  '-DDXC_OPTIMIZE_FOR_SIZE=ON'
  # Like our programs, so that it asks for no DLL that Windows does not bring.
  '-DLLVM_USE_CRT_RELEASE=MT'
  '-DENABLE_SPIRV_CODEGEN=OFF', '-DSPIRV_BUILD_TESTS=OFF', '-DHLSL_BUILD_DXILCONV=OFF'
  '-DHLSL_INCLUDE_TESTS=OFF', '-DLLVM_INCLUDE_TESTS=OFF', '-DCLANG_INCLUDE_TESTS=OFF'
  '-DLLVM_ENABLE_ASSERTIONS=OFF'
  # Our name and version, and no time.
  '-DHLSL_ENABLE_FIXED_VER=ON', "-DHLSL_FIXED_VERSION_LOCATION=$PSScriptRoot"
  '-DLLVM_ENABLE_TIMESTAMPS=OFF', '-DCMAKE_SHARED_LINKER_FLAGS=/Brepro'
)
# The options come first, because the file of the makers changes nothing that is already said.
cmake -S $Source -B $work -G Ninja @options -C "$Source\cmake\caches\PredefinedParams.cmake"
if ($LASTEXITCODE -ne 0) { throw 'cmake failed' }
ninja -C $work dxcompiler
if ($LASTEXITCODE -ne 0) { throw 'ninja failed' }

New-Item -ItemType Directory $Out | Out-Null
$made = Copy-Item "$work\bin\dxcompiler.dll" $Out -PassThru
$said = $made.VersionInfo
$wanted = [regex]::Match((Get-Content "$PSScriptRoot\version.inc" -Raw), 'RC_FILE_VERSION "([^"]+)"').Groups[1].Value
if ($said.FileVersion -ne $wanted -or $said.CompanyName -match 'Microsoft') {
  throw "the file says $($said.FileVersion) by $($said.CompanyName)"
}
"$($made.Length) bytes, $($said.FileVersion), $((Get-FileHash $made).Hash)"
