# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0

# Lets the real app update itself, with the keys as a person can, and looks whether the settings and the project stay.
#   update.ps1 <folder for the pictures> <folder with the projects> <older .msi> <version it becomes> <log of the server>
# crates/wrensmith_project/examples/new_project.rs makes the projects and the settings, and gives "Check for updates" F6
# and "Go to the next part" F7.
# It needs a computer that is thrown away.
param([Parameter(Mandatory)] [string] $Pictures, [Parameter(Mandatory)] [string] $Projects, [Parameter(Mandatory)] [string] $Package,
  [Parameter(Mandatory)] [string] $Version, [Parameter(Mandatory)] [string] $Log)
$ErrorActionPreference = 'Stop'
$app = Join-Path $env:LOCALAPPDATA 'Programs\Wrensmith\wrensmith.exe'
$project = Join-Path (Resolve-Path $Projects).Path 'played'
$second = Join-Path (Resolve-Path $Projects).Path 'second'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
$Pictures = (New-Item -ItemType Directory -Force $Pictures).FullName
Add-Type -Namespace Trial -Name Front -MemberDefinition @'
[DllImport("user32.dll")] static extern System.IntPtr GetForegroundWindow();
[DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(System.IntPtr window, System.Text.StringBuilder text, int size);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern System.IntPtr FindWindow(System.IntPtr kind, string title);
[DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(System.IntPtr window, out uint process);
public static bool IsOf(uint process) { uint own; GetWindowThreadProcessId(GetForegroundWindow(), out own); return own == process; }
public static bool Exists(string title) { return FindWindow(System.IntPtr.Zero, title) != System.IntPtr.Zero; }
public static string Title() {
  var text = new System.Text.StringBuilder(256);
  GetWindowText(GetForegroundWindow(), text, text.Capacity);
  return text.ToString();
}
'@
$keys = New-Object -ComObject WScript.Shell
function Save-Screen([string] $Name) {
  try {
    $all = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $picture = [Drawing.Bitmap]::new($all.Width, $all.Height)
    [Drawing.Graphics]::FromImage($picture).CopyFromScreen($all.Location, [Drawing.Point]::Empty, $all.Size)
    $picture.Save((Join-Path $Pictures "update-$Name.png"), [Drawing.Imaging.ImageFormat]::Png)
  } catch { Write-Host "there is no picture `"$Name`": $_" }
}
function Stop-Here([string] $Why) { Save-Screen failed; throw $Why }
function Wait-App {
  for ($i = 0; $i -lt 90; $i++) {
    $found = Get-Process wrensmith -ErrorAction Ignore | Where-Object MainWindowHandle | Select-Object -First 1
    if ($found) { return $found }
    Start-Sleep 1
  }
  Stop-Here 'the app has no window after 90 seconds'
}
function Send-Keys([string[]] $Each) {
  # With two windows it could take the other one, so it only helps when another app is in front.
  if (-not [Trial.Front]::IsOf($running.Id) -and -not $keys.AppActivate($running.Id)) { Write-Host 'the app did not come to the front' }
  foreach ($key in $Each) { Start-Sleep 1; $keys.SendKeys($key) }
}
function Get-Files { Get-ChildItem $project -Recurse -File -Force | Get-FileHash | ForEach-Object { "$($_.Hash) $($_.Path)" } | Sort-Object }
# PowerShell does not wait for the answer of a program with windows when it is started with "&".
function Get-Version {
  if (-not (Test-Path $app)) { return '' }
  $said = Join-Path $Pictures 'version.txt'
  try { Start-Process $app -ArgumentList '--version' -Wait -NoNewWindow -RedirectStandardOutput $said } catch { return '' }
  "$(Get-Content $said -Raw)".Trim()
}

$settings = Join-Path $env:APPDATA 'Wrensmith\settings.toml'
$had = Get-FileHash $settings
$before = @(Get-Files)
# The version of Bevy stands in these, and an update of the app never moves a project to another one (ADR 0032).
foreach ($one in 'Cargo.toml', 'Cargo.lock', 'wrensmith.toml') {
  if (-not (Test-Path (Join-Path $project $one))) { throw "the project has no $one" }
}
$installer = Start-Process msiexec -Wait -PassThru -ArgumentList "/i `"$((Resolve-Path $Package).Path)`" /qn /norestart"
if ($installer.ExitCode -ne 0) { throw "msiexec ended with $($installer.ExitCode)" }
$old = Get-Version
Write-Host "before: $old"
if ($old -eq "wrensmith $Version") { throw 'the app has the new version already' }
foreach ($one in $second, $project) {
  $null = Start-Process $app -ArgumentList "`"$one`""
  $running = Wait-App
  Start-Sleep 15
  # The focus stands on "Cancel". Behind it comes "Open without trust".
  Send-Keys '{TAB}', '{ENTER}'
  Start-Sleep 10
}
$running = Wait-App
# The bar at the left, the list of scenes, its search, and then the only scene.
Send-Keys '{F7}', '{F7}', '{TAB}', '{DOWN}', '{ENTER}'
Start-Sleep 5
$recent = Join-Path $env:LOCALAPPDATA 'Wrensmith\data\recent.toml'
function Test-Listed { (Test-Path $recent) -and (Select-String -Path $recent -Pattern 'played' -SimpleMatch -Quiet) }
if (-not (Test-Listed)) { Stop-Here 'the app does not remember the project' }
Save-Screen opened
Send-Keys '{F6}'
Start-Sleep 10
Save-Screen offered
# The focus stands on the button that changes nothing. Behind it comes "Install update".
Send-Keys '{TAB}', '{ENTER}'
$file = "GET /Wrensmith-$Version-windows-x86_64.msi"
for ($i = 0; $i -lt 60 -and -not (Select-String -Path $Log -Pattern $file -SimpleMatch -Quiet); $i++) { Start-Sleep 1 }
if (-not (Select-String -Path $Log -Pattern $file -SimpleMatch -Quiet)) { Stop-Here 'the app downloads nothing' }
Start-Sleep 60
Save-Screen ready
# Again from the start, because the button for the download is gone. Behind "Close" comes "Restart".
Send-Keys '{ESC}', '{F6}'
Start-Sleep 5
Send-Keys '{TAB}'
Save-Screen restart
Send-Keys '{ENTER}'
for ($i = 0; $i -lt 60 -and (Get-Version) -ne "wrensmith $Version"; $i++) { Start-Sleep 2 }
$now = Get-Version
Write-Host "after: $now"
if ($now -ne "wrensmith $Version") { Stop-Here "the app is still $now" }
# Nobody helps it to the front.
for ($i = 0; $i -lt 90 -and [Trial.Front]::Title() -notlike 'Played*'; $i++) { Start-Sleep 1 }
Save-Screen after
$front = [Trial.Front]::Title()
if ($front -notlike 'Played*') { throw "in front is `"$front`", and not the project of before" }
if (-not [Trial.Front]::Exists('Second - Wrensmith')) { Stop-Here 'the second project is not open again' }
# This closes a scene in the middle, and the whole project when none is there.
$running = Wait-App
Send-Keys '{F7}', '{F7}', '{F7}', '^w'
Start-Sleep 5
Save-Screen scene
if ([Trial.Front]::Title() -notlike 'Played*') { Stop-Here 'the scene is not open again' }
Send-Keys '^w'
Start-Sleep 5
if ([Trial.Front]::Title() -like 'Played*') { Stop-Here 'nothing tells whether the scene was open' }
if ((Get-FileHash $settings).Hash -ne $had.Hash) { throw 'the settings are others' }
if (-not (Test-Listed)) { throw 'the project is not in the list any more' }
if (Compare-Object $before @(Get-Files)) { throw 'a file of the project changed' }
Write-Host "the real app became $Version, with its settings, and both projects and the scene are open again"
