# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0

# Installs, updates, breaks and removes packages of package.ps1, on a computer that is thrown away.
#   try.ps1 <folder of tools.ps1> <new folder> <the tests of wrensmith_update> [<the real .msi>]
# Small programs stand for the app and the engine, in two versions. Each case is a new user who is no
# administrator, because a failure can leave something behind. It needs an administrator itself.
param([Parameter(Mandatory)] [string] $Tools, [Parameter(Mandatory)] [string] $Work, [Parameter(Mandatory)] [string] $Updater, [string] $Real, [string] $Case)
$ErrorActionPreference = 'Stop'
$old = '1.0.0'
$new = '1.1.0'
$newest = '1.2.0'
$broken = '1.1.9'
$hanging = '1.1.8'
$place = Join-Path $env:LOCALAPPDATA 'Programs\Wrensmith'
$app = Join-Path $place 'wrensmith.exe'
$engine = Join-Path $place 'wrensmith_engine.exe'
$verb = 'HKCU:\Software\Classes\Directory\shell\eu.wrensmith.Wrensmith'
$log = Join-Path $env:TEMP 'last.log'
$script:wrong = 0

function Msi([string] $Version, [string] $Kind = '') { Join-Path $Work "made\Wrensmith-$Version-windows-x86_64$Kind.msi" }
function Install([string] $What) {
  $done = Start-Process msiexec -Wait -PassThru -ArgumentList "$What /qn /norestart /l*v `"$log`""
  Write-Host "   msiexec $What ended with $($done.ExitCode)"
  $done.ExitCode
}
function Check([string] $What, $Wanted, $Seen) {
  $good = "$Wanted" -eq "$Seen"
  Write-Host "$(if ($good) { 'ok  ' } else { 'FAIL' }) ${What}: $Seen$(if (-not $good) { ", and not $Wanted" })"
  if ($good) { return }
  $script:wrong++
  if (Test-Path $log) {
    Get-Content $log | Select-String 'Return value 3|SECUREREPAIR|: Error \d|returning' | Select-Object -Last 8 | Out-Host
  }
}
# Returns the versions of both programs.
function Get-Programs {
  $said = foreach ($program in $app, $engine) { if (Test-Path $program) { & $program } else { 'none' } }
  $said -join ' and '
}
# Returns the versions that Windows knows as installed for this user:
# https://learn.microsoft.com/en-us/windows/win32/msi/installer-relatedproducts
function Get-Entry {
  $windows = New-Object -ComObject WindowsInstaller.Installer
  $known = foreach ($product in $windows.RelatedProducts('{E3694B75-FAD1-42E7-87F0-5C23A0C76B97}')) {
    $windows.ProductInfo($product, 'VersionString')
  }
  $known -join ' and '
}
# Starts the updater from a folder, and returns what it says when it does not see this keeper.
function Test-Keeper([string] $Folder, [string] $Keeper) {
  $copy = Join-Path $Folder "keeper-$env:USERNAME.exe"
  Copy-Item (Join-Path $Work 'updater.exe') $copy
  $env:WRENSMITH_KEEPER = $Keeper
  $said = & $copy --ignored --exact keeping::who_looks_after_this_copy --nocapture 2>&1
  $good = $LASTEXITCODE -eq 0 -and "$said" -match '1 passed'
  Remove-Item $copy
  if (-not $good) { "$said" }
}
function Test-Icon([string] $Where) { Test-Path (Join-Path ([Environment]::GetFolderPath($Where)) 'Wrensmith.lnk') }
function Check-Version([string] $When, [string] $Version) {
  Check "$When, the programs" "$Version and $Version" (Get-Programs)
  Check "$When, the list of apps" $Version (Get-Entry)
}
function Check-Removed([string] $Package) {
  Check 'removing it' 0 (Install "/x `"$Package`"")
  $left = @($place, $verb, 'HKCU:\Software\Wrensmith' | Where-Object { Test-Path $_ })
  $left += @('Programs', 'Desktop' | Where-Object { Test-Icon $_ })
  Check 'what is left' '' "$left$(Get-Entry)"
}

# Lets our updater install a package as the app does, and returns what started after it. $script:ended is the
# code of msiexec, which the app does not see.
function Update-Itself([string] $Package, [string] $Next, [string] $Offers) {
  $env:WRENSMITH_OFFERS = $Offers
  $env:WRENSMITH_PACKAGE = $Package
  $env:WRENSMITH_NEXT = $Next
  $env:STAND_IN_TRACE = Join-Path $env:TEMP "started-$([guid]::NewGuid()).txt"
  $said = & (Join-Path $Work 'updater.exe') --ignored --exact installing::the_app_installs_a_real_package --nocapture 2>&1
  $trace = $env:STAND_IN_TRACE
  $env:STAND_IN_TRACE = $null
  if ($LASTEXITCODE -ne 0) {
    if ("$said" -match '(DoesNotStart|DiskFull|AnotherInstallation|TooSlow)\(') { return $Matches[1] }
    $said | Out-Host
    return 'an error'
  }
  $script:ended = "$said" -replace '(?s).*msiexec ended with (\d+).*', '$1'
  if (Test-Path $trace) { (Get-Content $trace) -join ' and ' } else { 'nothing' }
}

function Invoke-Case {
  $package = Msi $new
  Check 'installing the old one' 0 (Install "/i $(Msi $old)$(if ($Case -eq 'plain') { ' WRENSMITH_DESKTOP=0' })")
  Check-Version 'installed' $old
  switch ($Case) {
    'update' {
      Check 'icon in the Start menu' True (Test-Icon Programs)
      Check 'icon on the desktop' True (Test-Icon Desktop)
      Check 'Explorer starts' "`"$app`" `"%1`"" (Get-ItemProperty "$verb\command").'(default)'
      Check 'who looks after the installed app' '' (Test-Keeper $place App)
      Check 'who looks after a copy of it' '' (Test-Keeper $Work Elsewhere)
      Check 'the licences' True (Test-Path (Join-Path $place 'licences\deep\two.txt'))
      Check 'the update' 0 (Install "/i $(Msi $new)")
      Check 'icon on the desktop after it' True (Test-Icon Desktop)
      Check 'a licence that is gone' False (Test-Path (Join-Path $place "licences\$old.txt"))
      Check-Version 'updated' $new
      Check 'who looks after the new app' '' (Test-Keeper $place App)
      Check 'an older version is refused' 1603 (Install "/i $(Msi $old)")
    }
    'plain' {
      Check 'icon on the desktop' False (Test-Icon Desktop)
      Check 'the update' 0 (Install "/i $(Msi $new)")
      Check 'icon on the desktop after it' False (Test-Icon Desktop)
    }
    'running' {
      $runs = Start-Process $engine -PassThru -ArgumentList 40 -WindowStyle Hidden
      Check 'the update while the engine runs' True ((Install "/i $(Msi $new)") -in 0, 3010)
      if (-not $runs.HasExited) { $runs.WaitForExit() }
    }
    { $_ -in 'early', 'late' } {
      # It fails once. A person tries the same file again.
      Check 'an update that fails' 1603 (Install "/i $(Msi $new "-$Case")")
      Check 'after it, the programs' "$old and $old" (Get-Programs)
      Write-Host "   Windows knows: $(Get-Entry)"
      $package = Msi $new "-$Case"
    }
    # Known, and we cannot change it: a normal user cannot undo what Windows wrote down at the very end. So
    # nothing of ours runs there. The app works, also the next version, and an old entry stays in the list.
    'last' {
      Check 'an update that fails at the very end' 1603 (Install "/i $(Msi $new '-last')")
      Check 'after it, the programs' "$old and $old" (Get-Programs)
      # It ends with 1603, because that entry cannot be removed, and the app has to start all the same.
      Check 'what starts after the version after that' "wrensmith $newest" (Update-Itself (Msi $newest) again $newest)
      Check 'the version after that, the programs' "$newest and $newest" (Get-Programs)
      Check 'removing it' 0 (Install "/x $(Msi $newest)")
      Check 'its folder is gone' False (Test-Path $place)
      Write-Host "   Windows still knows: $(Get-Entry)"
      return
    }
    'itself' {
      $once = Msi $new '-early'
      Check 'a version that does not start' DoesNotStart (Update-Itself (Msi $broken) again $broken)
      Check 'a version that says another number' DoesNotStart (Update-Itself (Msi $new) again $newest)
      $env:WRENSMITH_TRIAL = 30
      $begin = Get-Date
      Check 'a version that hangs' DoesNotStart (Update-Itself (Msi $hanging) again $hanging)
      Check 'it is stopped in time' True (((Get-Date) - $begin).TotalSeconds -lt 90)
      Check 'nothing of it runs' '' (Get-Process wrensmith -ErrorAction Ignore)
      $env:WRENSMITH_TRIAL = $null
      Check-Version 'after all three' $old
      Check 'after an update that fails' "wrensmith $old" (Update-Itself $once again $new)
      Check 'what msiexec says then' 1603 $script:ended
      Check-Version 'after it' $old
      Check 'after an update that works' "wrensmith $new" (Update-Itself $once again $new)
      Check-Version 'after it' $new
      Check 'who looks after it then' '' (Test-Keeper $place App)
      Check 'after an update at the end of the app' 'nothing' (Update-Itself (Msi $newest) end $newest)
      Check-Version 'after it' $newest
      Check-Removed (Msi $newest)
      return
    }
    'busy' {
      $slow = Start-Process msiexec -PassThru -ArgumentList "/i $(Msi $new '-slow') /qn"
      for ($i = 0; $i -lt 30 -and -not (Get-Process ping -ErrorAction Ignore); $i++) { Start-Sleep 1 }
      Check 'an update while Windows installs something' AnotherInstallation (Update-Itself (Msi $newest) again $newest)
      $slow.WaitForExit()
      Check-Version 'after it' $new
      Check-Removed (Msi $new '-slow')
      return
    }
    # There is room for the download, and not for the unpacked app.
    'little' {
      $file = [IO.File]::Create((Join-Path $Work "$env:USERNAME\full.bin"))
      $file.SetLength([IO.DriveInfo]::new('C').AvailableFreeSpace - 52MB)
      Check 'an update without room' DiskFull (Update-Itself (Msi $newest) again $newest)
      $file.Close()
      Remove-Item $file.Name
      Check-Version 'after it' $old
      Check-Removed (Msi $old)
      return
    }
    'cut' {
      $said = Install "/i $(Msi $new "-$Case")"
      # Windows does not see a few wrong bytes inside a package. The signature of our updates does.
      Check 'half a package is refused' True ($said -ne 0)
      Check-Version 'after it' $old
    }
    { $_ -like 'full*' } {
      # Both places of an installation are on this disk: the programs, and the copy that Windows keeps.
      $file = [IO.File]::Create((Join-Path $Work "$env:USERNAME\full.bin"))
      $file.SetLength([IO.DriveInfo]::new('C').AvailableFreeSpace - [int]$Case.Substring(4) * 1MB)
      Write-Host "   free: $([Math]::Round([IO.DriveInfo]::new('C').AvailableFreeSpace / 1MB)) MB"
      $said = Install "/i $(Msi $new)"
      $file.Close()
      Remove-Item $file.Name
      Check 'a full disk is an error' True ($said -ne 0)
      Check-Version 'after it' $old
    }
  }
  if ($Case -notin 'update', 'plain') { Check 'the next try' 0 (Install "/i $package") }
  Check-Version 'at the end' $new
  Check-Removed $package
}

if ($Case) {
  Invoke-Case
  exit $script:wrong
}

# ---- From here an administrator prepares it.

# Copies a package, and lets it run a command after its files or as the last step.
function New-Failing([string] $Kind, [string] $After, [string] $Command) {
  $copy = Msi $new "-$Kind"
  Copy-Item (Msi $new) $copy
  $base = (New-Object -ComObject WindowsInstaller.Installer).OpenDatabase($copy, 1)
  $view = $base.OpenView("SELECT ``Sequence`` FROM ``InstallExecuteSequence`` WHERE ``Action``='$After'")
  $view.Execute()
  $number = $view.Fetch().IntegerData(1) + $(if ($After -eq 'InstallFiles') { 1 } else { -1 })
  $view.Close()
  # 34 is a program that starts in a folder, and 1024 lets it run while the files are placed:
  # https://learn.microsoft.com/en-us/windows/win32/msi/custom-action-type-34
  foreach ($line in "INSERT INTO ``CustomAction`` (``Action``, ``Type``, ``Source``, ``Target``) VALUES ('Trouble', 1058, 'INSTALLFOLDER', '$Command')",
    "INSERT INTO ``InstallExecuteSequence`` (``Action``, ``Condition``, ``Sequence``) VALUES ('Trouble', 'NOT REMOVE', $number)") {
    $view = $base.OpenView($line)
    $view.Execute()
    $view.Close()
  }
  $base.Commit()
  # The file stays open until every object of it is gone.
  $view = $base = $null
  [GC]::Collect()
  [GC]::WaitForPendingFinalizers()
}

function New-Packages {
  foreach ($version in $old, $new, $newest, $broken, $hanging) {
    $programs = Join-Path $Work "programs-$version"
    New-Item -ItemType Directory "$programs\licences\deep" | Out-Null
    $env:STAND_IN = $version
    foreach ($name in 'wrensmith', 'wrensmith_engine') {
      rustc -O --edition 2024 -o "$programs\$name.exe" (Join-Path $PSScriptRoot 'stand-in.rs')
      if ($LASTEXITCODE -ne 0) { throw 'no program to try' }
      # So large that a full disk matters.
      $bytes = [byte[]]::new(8MB)
      [Random]::new().NextBytes($bytes)
      $file = [IO.File]::Open("$programs\$name.exe", 'Append')
      $file.Write($bytes, 0, $bytes.Length)
      $file.Close()
    }
    Remove-Item "$programs\*.pdb" -ErrorAction Ignore
    'one' | Set-Content "$programs\licences\$version.txt"
    'two' | Set-Content "$programs\licences\deep\two.txt"
    & (Join-Path $PSScriptRoot 'package.ps1') $programs "$Work\made" $Tools $version
  }
  $once = 'cmd.exe /c if not exist "%TEMP%\once" (echo once> "%TEMP%\once" & exit 1)'
  New-Failing early InstallFiles $once
  # Behind this only Windows itself works, and writes down what is installed.
  New-Failing late RegisterUser $once
  New-Failing last InstallFinalize 'cmd.exe /c exit 1'
  New-Failing slow InstallFinalize 'ping.exe -n 60 127.0.0.1'
  $bytes = [IO.File]::ReadAllBytes((Msi $new))
  $half = [int]($bytes.Length / 2)
  $cut = [byte[]]::new($half)
  [Array]::Copy($bytes, $cut, $half)
  [IO.File]::WriteAllBytes((Msi $new '-cut'), $cut)
}

# Runs one case as a new user.
function Start-Case([string] $Name) {
  $word = 'Aa1!' + [guid]::NewGuid().ToString('N')
  Write-Host "::add-mask::$word"
  $secret = ConvertTo-SecureString $word -AsPlainText -Force
  # Many people have a space or a letter outside ASCII in their name, and so in every path.
  $user = if ($Name -eq 'itself') { "J$([char]0xfc)rgen Try" } else { "try-$Name" }
  New-LocalUser -Name $user -Password $secret | Out-Null
  Add-LocalGroupMember -Group Users -Member $user
  $folder = (New-Item -ItemType Directory (Join-Path $Work $user)).FullName
  icacls $folder /grant "${user}:(OI)(CI)M" /Q | Out-Null
  # The new process gets the variables of the administrator, so it sets its own.
  @"
@echo off
set USERPROFILE=C:\Users\$user
set LOCALAPPDATA=C:\Users\$user\AppData\Local
set APPDATA=C:\Users\$user\AppData\Roaming
set TEMP=C:\Users\$user\AppData\Local\Temp
set TMP=C:\Users\$user\AppData\Local\Temp
set USERNAME=$user
whoami /groups | findstr "S-1-5-32-544" && exit 99
pwsh -NoProfile -File "$Work\try.ps1" "$Tools" "$Work" "$Work\updater.exe" -Case $Name
"@ | Set-Content -Encoding oem "$folder\run.cmd" # as cmd reads it
  $run = Start-Process cmd.exe -ArgumentList "/c `"$folder\run.cmd`"" -Credential ([pscredential]::new($user, $secret)) `
    -LoadUserProfile -WorkingDirectory $folder -PassThru `
    -RedirectStandardOutput "$folder\out.txt" -RedirectStandardError "$folder\err.txt"
  $null = $run.Handle
  $ended = $run.WaitForExit(240000)
  Write-Host "== $Name"
  Get-Content "$folder\out.txt", "$folder\err.txt" | Out-Host
  if (-not $ended -or $run.ExitCode -ne 0) {
    Write-Host "::error::The case $Name went wrong ($(if ($ended) { $run.ExitCode } else { 'too long' }))"
    $script:wrong++
  }
}

# The Windows Installer itself is killed after the new files are there, as when the power goes.
function Test-Kill {
  Write-Host '== kill'
  Check 'installing the old one' 0 (Install "/i $(Msi $old)")
  $slow = Start-Process msiexec -PassThru -ArgumentList "/i $(Msi $new '-slow') /qn /l*v `"$log`""
  for ($i = 0; $i -lt 30 -and -not (Get-Process ping -ErrorAction Ignore); $i++) { Start-Sleep 1 }
  Write-Host "   the installer still works: $(-not $slow.HasExited)"
  Check 'in the middle, the programs' "$new and $new" (Get-Programs)
  Get-CimInstance Win32_Process -Filter "Name='msiexec.exe' OR Name='PING.EXE'" |
    ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction Ignore }
  Start-Sleep 3
  Write-Host "   after the kill: $(Get-Programs)"
  # The next installer of anybody first brings back what stood there.
  $null = Install "/i $(Msi $old)"
  Check-Version 'after the next start of an installer' $old
  Check 'the next try' 0 (Install "/i $(Msi $new)")
  Check-Version 'at the end' $new
  Check-Removed (Msi $new)
}

# Saves what the screen shows, and returns how many colours it has.
function Save-Screen([string] $Name) {
  $all = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  $picture = [Drawing.Bitmap]::new($all.Width, $all.Height)
  $paint = [Drawing.Graphics]::FromImage($picture)
  $paint.CopyFromScreen($all.Location, [Drawing.Point]::Empty, $all.Size)
  $picture.Save((Join-Path $Work "pictures\$Name.png"), [Drawing.Imaging.ImageFormat]::Png)
  $seen = [Collections.Generic.HashSet[int]]::new()
  for ($x = 0; $x -lt $all.Width; $x += 4) {
    for ($y = 0; $y -lt $all.Height; $y += 4) { $null = $seen.Add($picture.GetPixel($x, $y).ToArgb()) }
  }
  $paint.Dispose()
  $picture.Dispose()
  $seen.Count
}

# Waits until so many starts without a window are written down.
function Test-Count([int] $Wanted) {
  for ($i = 0; $i -lt 1200; $i++) {
    $file = Join-Path $env:LOCALAPPDATA 'Wrensmith\data\starts.json'
    if ((Test-Path $file) -and (Get-Content $file -Raw | ConvertFrom-Json).without_a_window -eq $Wanted) { return $true }
    Start-Sleep -Milliseconds 50
  }
  $false
}

# After two starts without a window the third one asks the person. "No" lets the app go on.
function Test-Starts {
  Write-Host '== third start'
  foreach ($start in 1, 2) {
    $run = Start-Process $app -PassThru
    Check "start $start is counted" True (Test-Count $start)
    # As a crash before the window.
    Stop-Process -Id $run.Id -Force
    $run.WaitForExit()
    Check "start $start stays counted" True (Test-Count $start)
  }
  $run = Start-Process $app -PassThru
  Start-Sleep 12
  $keys = New-Object -ComObject WScript.Shell
  Check 'the message is in front' True ($keys.AppActivate($run.Id))
  $null = Save-Screen third-start
  $keys.SendKeys('%n')
  Check 'a start with a window sets the count back' True (Test-Count 0)
  $run.Refresh()
  Check 'the app goes on' True (-not $run.HasExited)
  $null = Save-Screen third-start-after
  Stop-Process -Id $run.Id -Force
  Start-Sleep 3
}

# Started from the Start menu, the app has to find tools that somebody installed since Windows started. Explorer does not
# hear of this change, because only the registry has it.
function Test-Tools {
  Write-Host '== tools'
  $mine = (New-Item -ItemType Directory (Join-Path $Work 'tools of mine')).FullName
  'fn main() { println!("{}", env!("SAYS")); }' | Set-Content "$Work\says.rs"
  # Nothing else has these versions.
  foreach ($tool in @{ git = 'git version 2.77.7'; cargo = 'cargo 1.987.0'; rustc = "release: 1.987.0`nhost: x86_64-pc-windows-msvc" }.GetEnumerator()) {
    $env:SAYS = $tool.Value
    rustc -C target-feature=+crt-static -o "$mine\$($tool.Key).exe" "$Work\says.rs"
    if ($LASTEXITCODE -ne 0) { throw 'no tool to find' }
  }
  $computer = 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Environment'
  $old = (Get-Item $computer).GetValue('Path', '', 'DoNotExpandEnvironmentNames')
  $user = (Get-Item HKCU:\Environment).GetValue('Path', '', 'DoNotExpandEnvironmentNames')
  # The folders of the computer come first, so the real tools may not be in them.
  $without = $old -split ';' | Where-Object {
    $folder = [Environment]::ExpandEnvironmentVariables($_)
    $folder -and -not ('git.exe', 'rustc.exe', 'cargo.exe' | Where-Object { Test-Path (Join-Path $folder $_) })
  }
  Set-ItemProperty $computer Path ($without -join ';') -Type ExpandString
  Set-ItemProperty HKCU:\Environment Path "$mine;$user" -Type ExpandString
  $begin = Get-Date
  try {
    explorer.exe (Join-Path ([Environment]::GetFolderPath('Programs')) 'Wrensmith.lnk')
    for ($i = 0; $i -lt 60; $i++) {
      Start-Sleep 1
      $logs = Get-ChildItem (Join-Path $env:LOCALAPPDATA 'Wrensmith\logs\*.log') -ErrorAction Ignore | Where-Object LastWriteTime -ge $begin
      $found = @($logs | Get-Content | Where-Object { $_ -like '*a tool was found*' })
      if ($found.Count -ge 3) { break }
    }
    $found | Out-Host
    foreach ($wanted in 'part=Git version="2.77.7"', 'part=Rust version="1.987.0"', 'part=VisualStudio') {
      Check "the app found $wanted" 1 @($found | Where-Object { $_.Contains($wanted) }).Count
    }
    $running = Get-Process wrensmith -ErrorAction Ignore
    Check 'it came from the Start menu' $app $running.Path
    $null = Save-Screen tools
    if ($running) { Stop-Process -Id $running.Id -Force; Start-Sleep 3 }
  } finally {
    Set-ItemProperty $computer Path $old -Type ExpandString
    Set-ItemProperty HKCU:\Environment Path $user -Type ExpandString
  }
}

# Goes through the page with the keyboard. The app starts from it.
function Test-Page([string] $Package) {
  Write-Host '== page'
  $installer = Start-Process msiexec -PassThru -ArgumentList "/i `"$Package`" /l*v `"$log`""
  $null = $installer.Handle
  $keys = New-Object -ComObject WScript.Shell
  for ($i = 0; $i -lt 60 -and -not $keys.AppActivate('Install Wrensmith'); $i++) { Start-Sleep 1 }
  Start-Sleep 2
  Check 'the page shows something' True ((Save-Screen page) -gt 100)
  $null = $keys.AppActivate('Install Wrensmith')
  $keys.SendKeys('{ENTER}')
  $null = $installer.WaitForExit(180000)
  Check 'the installer' 0 $installer.ExitCode
  Check 'the program is there' True (Test-Path $app)
  if ($Real) {
    Start-Sleep 15
    $started = Get-Process wrensmith -ErrorAction Ignore
    Check 'the app starts from the page, and stays' $app $started.Path
    Check 'its window has a name' True ([bool]$started.MainWindowTitle)
    Check 'its window shows something' True ((Save-Screen app) -gt 100)
    if ($started) { Stop-Process -Id $started.Id; Start-Sleep 3 }
    Test-Starts
    Test-Tools
  }
  Check-Removed $Package
}

Add-Type -AssemblyName System.Drawing, System.Windows.Forms
$Work = (New-Item -ItemType Directory $Work).FullName
$Tools = (Resolve-Path $Tools).Path
New-Item -ItemType Directory "$Work\pictures" | Out-Null
Copy-Item $PSCommandPath $Work
Copy-Item $Updater (Join-Path $Work 'updater.exe')
# Windows Server refuses packages for one user from a normal user, and Windows 11 does not:
# https://learn.microsoft.com/en-us/windows/win32/msi/disablemsi
$policy = 'HKLM:\Software\Policies\Microsoft\Windows\Installer'
New-Item $policy -Force | Out-Null
New-ItemProperty $policy -Name DisableMSI -Value 0 -PropertyType DWord -Force | Out-Null
New-Packages
icacls $Work /grant 'Users:(OI)(CI)RX' /Q | Out-Null
foreach ($name in 'update', 'plain', 'running', 'itself', 'early', 'late', 'last', 'busy', 'little', 'cut', 'full6', 'full30') { Start-Case $name }
Test-Kill
Test-Page $(if ($Real) { (Resolve-Path $Real).Path } else { Msi $new })
if ($script:wrong) { throw "$script:wrong went wrong" }
