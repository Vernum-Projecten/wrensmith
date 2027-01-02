# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0

# Installs the app, opens a new project in it, trusts it, plays it, opens its scene and removes the app, all as a person
# can. The engine has to take our compiler for DirectX 12 for that (ADR 0040). Whether the scene is right, a person sees in the picture.
#   play.ps1 <the .msi> <folder with the project "played"> <new folder for the pictures>
# crates/wrensmith_project/examples/new_project.rs makes the project, and gives "Run the game" the key F5.
# It needs what a game of Bevy needs to build, and a computer that is thrown away.
param([Parameter(Mandatory)] [string] $Package, [Parameter(Mandatory)] [string] $Projects, [Parameter(Mandatory)] [string] $Pictures)
$ErrorActionPreference = 'Stop'
$app = Join-Path $env:LOCALAPPDATA 'Programs\Wrensmith\wrensmith.exe'
$project = Join-Path (Resolve-Path $Projects).Path 'played'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms, UIAutomationClient, UIAutomationTypes
Add-Type -Name Window -Namespace Play -MemberDefinition @'
[StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Rect rect);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint what, uint x, uint y, uint data, UIntPtr extra);
'@
$Pictures = (New-Item -ItemType Directory $Pictures).FullName
$keys = New-Object -ComObject WScript.Shell

# Saves a part of the screen, and returns how many colours it has.
function Save-Part([string] $Name, [Drawing.Rectangle] $Part) {
  $picture = [Drawing.Bitmap]::new($Part.Width, $Part.Height)
  $paint = [Drawing.Graphics]::FromImage($picture)
  $paint.CopyFromScreen($Part.Location, [Drawing.Point]::Empty, $Part.Size)
  $picture.Save((Join-Path $Pictures "play-$Name.png"), [Drawing.Imaging.ImageFormat]::Png)
  $seen = [Collections.Generic.HashSet[int]]::new()
  for ($x = 0; $x -lt $Part.Width; $x += 4) {
    for ($y = 0; $y -lt $Part.Height; $y += 4) { $null = $seen.Add($picture.GetPixel($x, $y).ToArgb()) }
  }
  $paint.Dispose()
  $picture.Dispose()
  $seen.Count
}
# Only a person looks at these, so one that fails says nothing about the app.
function Save-Screen([string] $Name) {
  try { $null = Save-Part $Name ([Windows.Forms.Screen]::PrimaryScreen.Bounds) } catch { Write-Host "there is no picture `"$Name`": $_" }
}
function Stop-Here([string] $Why) { Save-Screen failed; throw $Why }
function Send-Keys([string[]] $Each) {
  if (-not $keys.AppActivate($running.Id)) { Write-Host 'the app did not come to the front' }
  foreach ($key in $Each) { Start-Sleep 1; $keys.SendKeys($key) }
}
# Clicks on what a screen reader calls by a name that begins so. What stands behind it can change, such as
# "The game starts here". An app tells the names only after the first question.
# https://learn.microsoft.com/en-us/dotnet/api/system.windows.automation.automationelement.findall
function Open-Named([string] $Name) {
  $all = [Windows.Automation.Condition]::TrueCondition
  for ($i = 0; $i -lt 30; $i++) {
    $running.Refresh()
    $window = [Windows.Automation.AutomationElement]::FromHandle($running.MainWindowHandle)
    $found = $window.FindAll([Windows.Automation.TreeScope]::Descendants, $all) |
      Where-Object { $_.Current.Name.StartsWith($Name) } | Select-Object -First 1
    if ($found) {
      $null = $keys.AppActivate($running.Id)
      Start-Sleep 1
      $place = $found.Current.BoundingRectangle
      $null = [Play.Window]::SetCursorPos($place.X + $place.Width / 2, $place.Y + $place.Height / 2)
      # The left button goes down and up.
      foreach ($what in 2, 4) { [Play.Window]::mouse_event($what, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 100 }
      return
    }
    Start-Sleep 1
  }
  Stop-Here "no name in the window begins with `"$Name`""
}
# Returns the last line in which the engine says what it draws with.
function Get-Drawing {
  Get-ChildItem (Join-Path $env:LOCALAPPDATA 'Wrensmith\logs\*.log') | Get-Content |
    Where-Object { $_ -like '*engine: *the engine draws with this*' } | Select-Object -Last 1
}
function Get-Files {
  Get-ChildItem $project -Recurse -File -Force | ForEach-Object { $_.FullName.Substring($project.Length + 1) } |
    Where-Object { $_ -notlike 'target\*' } | Sort-Object
}

$before = @(Get-Files)
$installer = Start-Process msiexec -Wait -PassThru -ArgumentList "/i `"$((Resolve-Path $Package).Path)`" /qn /norestart"
if ($installer.ExitCode -ne 0) { throw "msiexec ended with $($installer.ExitCode)" }
$running = Start-Process $app -PassThru -ArgumentList "`"$project`""
for ($i = 0; $i -lt 60 -and -not $running.MainWindowHandle; $i++) { Start-Sleep 1; $running.Refresh() }
if (-not $running.MainWindowHandle) { Stop-Here 'the app has no window after a minute' }
# It looks at the project first, and a key counts only when a person could read the question.
Start-Sleep 15
Save-Screen question
# The focus stands on "Cancel". Behind it come "Open without trust" and "Trust and build".
Send-Keys '{TAB}', '{TAB}', '{ENTER}'
Start-Sleep 15
Save-Screen trusted
$game = $null
for ($minute = 1; $minute -le 55 -and -not $game; $minute++) {
  # The key does nothing until the first build is done.
  Send-Keys '{F5}'
  for ($i = 0; $i -lt 30 -and -not $game; $i++) {
    if ($running.HasExited) { Stop-Here 'the app ended while it built the game' }
    Start-Sleep 2
    $game = Get-Process played -ErrorAction Ignore | Where-Object MainWindowHandle | Select-Object -First 1
  }
  if (-not $game) { Write-Host "no game yet, minute $minute"; Save-Screen building }
}
if (-not $game) { Stop-Here 'the game has no window after 55 minutes' }
# Without this, .NET does not know the exit code later.
$null = $game.Handle
Start-Sleep 20
Save-Screen game
$game.Refresh()
if ($game.HasExited) { Stop-Here 'the game ended by itself' }
$null = $keys.AppActivate($game.Id)
Start-Sleep 2
$found = [Play.Window+Rect]::new()
if (-not [Play.Window]::GetWindowRect($game.MainWindowHandle, [ref] $found)) { Stop-Here 'the game has no place' }
$part = [Drawing.Rectangle]::FromLTRB($found.Left, $found.Top, $found.Right, $found.Bottom)
$part.Intersect([Windows.Forms.Screen]::PrimaryScreen.Bounds)
# The frame of a window has some colours too.
$colours = Save-Part 'game-alone' $part
if ($colours -lt 100) { Stop-Here "the game shows nothing, only $colours colours" }
# As a click on the cross. The processor draws, so an answer can take a while.
Write-Host "the game was asked to close: $($game.CloseMainWindow())"
if (-not $game.WaitForExit(60000)) { Stop-Here 'the game does not end' }
Write-Host "the game ended with $($game.ExitCode)"
# A game that Bevy closes gives 0. A panic and a crash give another number.
if ($game.ExitCode -ne 0) { Stop-Here "the game went wrong when it was closed: $($game.ExitCode)" }
Start-Sleep 5
if ($running.HasExited) { Stop-Here 'the app ended with the game' }
Save-Screen after
Open-Named 'first.bsn, scenes'
$drawing = $null
for ($i = 0; $i -lt 60 -and -not $drawing; $i++) { Start-Sleep 2; $drawing = Get-Drawing }
if (-not $drawing) { Stop-Here 'the engine does not say what it draws with' }
Write-Host $drawing
Start-Sleep 20
Save-Screen scene
# Without our file, or when it cannot be loaded, the engine takes the slow one of Windows and says so.
if ((Get-Drawing) -notlike '*compiler="dxcompiler.dll"*') { throw 'the installed engine does not use our compiler' }
# The first one closes the project, and the app shows all projects then.
for ($i = 0; $i -lt 2 -and -not $running.HasExited; $i++) {
  $running.Refresh()
  $null = $running.CloseMainWindow()
  $null = $running.WaitForExit(15000)
}
if (-not $running.HasExited) { Stop-Here 'the app does not end' }
$after = @(Get-Files)
Write-Host "new files in the project: $($after | Where-Object { $_ -notin $before })"
$gone = @($before | Where-Object { $_ -notin $after })
if ($gone) { throw "a file of the project is gone: $gone" }
# The app goes, and the project stays as it is.
function Get-Hashes { foreach ($file in Get-Files) { "$file $((Get-FileHash -LiteralPath (Join-Path $project $file)).Hash)" } }
$whole = (Get-Hashes) -join "`n"
$installer = Start-Process msiexec -Wait -PassThru -ArgumentList "/x `"$((Resolve-Path $Package).Path)`" /qn /norestart"
if ($installer.ExitCode -ne 0) { throw "removing the app ended with $($installer.ExitCode)" }
if (Test-Path $app) { throw 'the app is still there' }
if (((Get-Hashes) -join "`n") -ne $whole) { throw 'removing the app changed the project' }
Write-Host "the app is gone, and all $($after.Count) files of the project are as they were"
Write-Host 'the installed app opened, trusted and played a project, and its engine uses our compiler'
