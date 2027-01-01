// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Uses the menus and the jump list on Windows with the mouse and the keys of the system.
//!
//! A test of GPUI gives its events to the window itself. Here they go the way of a person's: Windows decides
//! which window gets them, and shows its own menu for a right click.

use std::process::Command;

use crate::home::Home;
use crate::{App, Checked, demand};

/// Opens the list of the app in the taskbar, clicks on the project with the right button, and goes to the menu bar with Alt.
/// NOTE: Microsoft, "About Window Classes": `#32768` is the class for a menu. `MN_GETHMENU` is 0x1E1 in `WinUser.h`.
const HANDS: &str = r##"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class Hands {
    [StructLayout(LayoutKind.Sequential)] struct Mouse { public int x, y; public uint data, flags, time; public IntPtr more; }
    [StructLayout(LayoutKind.Sequential)] struct Key { public ushort key, scan; public uint flags, time; public IntPtr more; }
    [StructLayout(LayoutKind.Explicit)] struct Either { [FieldOffset(0)] public Mouse mouse; [FieldOffset(0)] public Key key; }
    [StructLayout(LayoutKind.Sequential)] struct Input { public uint kind; public Either what; }
    [DllImport("user32.dll", SetLastError = true)] static extern uint SendInput(uint count, Input[] inputs, int size);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string kind, string title);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint id);
    [DllImport("user32.dll")] static extern IntPtr SendMessageW(IntPtr window, uint message, IntPtr first, IntPtr second);
    [DllImport("user32.dll")] static extern int GetMenuItemCount(IntPtr menu);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern int GetMenuStringW(IntPtr menu, uint item, StringBuilder text, int room, uint flags);
    static void Send(params Input[] inputs) {
        if (SendInput((uint)inputs.Length, inputs, Marshal.SizeOf(typeof(Input))) != inputs.Length)
            throw new Exception("Windows took no input: " + Marshal.GetLastWin32Error());
    }
    public static void Press(ushort key) {
        var down = new Input { kind = 1 };
        down.what.key.key = key;
        var up = down;
        up.what.key.flags = 2;
        Send(down);
        System.Threading.Thread.Sleep(50);
        Send(up);
    }
    public static void RightClick(int x, int y) {
        SetCursorPos(x, y);
        System.Threading.Thread.Sleep(200);
        var down = new Input();
        down.what.mouse.flags = 8;
        var up = new Input();
        up.what.mouse.flags = 16;
        Send(down);
        System.Threading.Thread.Sleep(50);
        Send(up);
    }
    public static string MenuOf(uint process) {
        var window = IntPtr.Zero;
        while ((window = FindWindowExW(IntPtr.Zero, window, "#32768", null)) != IntPtr.Zero) {
            uint id;
            GetWindowThreadProcessId(window, out id);
            if (id != process || !IsWindowVisible(window)) continue;
            var menu = SendMessageW(window, 0x1E1, IntPtr.Zero, IntPtr.Zero);
            var names = new List<string>();
            for (uint item = 0; item < GetMenuItemCount(menu); item++) {
                var text = new StringBuilder(200);
                GetMenuStringW(menu, item, text, text.Capacity, 0x400);
                names.Add(text.ToString());
            }
            return string.Join("|", names);
        }
        return null;
    }
}
'@
[void][Hands]::SetProcessDPIAware()
$id = [uint32]$env:WRENSMITH_CHECK_ID
$tree = [System.Windows.Automation.TreeScope]
$element = [System.Windows.Automation.AutomationElement]
function Until($what, $ask) {
    $end = (Get-Date).AddSeconds(30)
    while ($true) {
        $found = & $ask
        if ($found) { return $found }
        if ((Get-Date) -gt $end) { throw "$what never came, and the keyboard is on: $(Keyboard)" }
        Start-Sleep -Milliseconds 100
    }
}
function Keyboard {
    $at = $element::FocusedElement
    if ($at) { "$($at.Current.ProcessId) $($at.Current.ControlType.ProgrammaticName) $($at.Current.Name)" }
}
$row = Until 'the project in the list' {
    $ours = New-Object System.Windows.Automation.PropertyCondition $element::ProcessIdProperty, ([int]$id)
    $window = $element::RootElement.FindFirst($tree::Children, $ours)
    if ($window) {
        $all = $window.FindAll($tree::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
        $all | Where-Object { $_.Current.Name -like "$env:WRENSMITH_CHECK_PROJECT, *" } | Select-Object -First 1
    }
}
function RightClick($on) {
    $place = $on.Current.BoundingRectangle
    [Hands]::RightClick($place.X + $place.Width / 2, $place.Y + $place.Height / 2)
}
$everything = [System.Windows.Automation.Condition]::TrueCondition
# The list has the keyboard while it is open, and no window of its own under the desktop.
function JumpList {
    $at = $element::FocusedElement
    while ($at -and $at.Current.ProcessId -ne $id -and $at -ne $element::RootElement) {
        $names = @($at.FindAll($tree::Descendants, $everything) | ForEach-Object { $_.Current.Name } | Where-Object { $_ })
        if ($names -like 'New project*') { return $names }
        $at = [System.Windows.Automation.TreeWalker]::ControlViewWalker.GetParent($at)
    }
}
$taskbar = New-Object System.Windows.Automation.PropertyCondition $element::ClassNameProperty, 'Shell_TrayWnd'
$button = Until 'our button in the taskbar' {
    $all = $element::RootElement.FindFirst($tree::Children, $taskbar).FindAll($tree::Descendants, $everything)
    $all | Where-Object { $_.Current.AutomationId -like '*eu.wrensmith.*' } | Select-Object -First 1
}
# Windows reads the list when it opens, and the app writes it a moment after its start.
$list = Until 'the project in the jump list' {
    RightClick $button
    Start-Sleep -Seconds 2
    $names = @(JumpList)
    Write-Host "the jump list now: $($names -join '|'), with the keyboard on: $(Keyboard)"
    [Hands]::Press(0x1B)
    Start-Sleep -Milliseconds 500
    if ($names -contains $env:WRENSMITH_CHECK_PROJECT) { , $names }
}
"jump list: $($list -join '|')"
foreach ($command in 'New project', 'Open project') {
    if (-not ($list -like "$command*")) { throw "the jump list has no '$command'" }
}
RightClick $row
$menu = Until 'the menu of Windows' { [Hands]::MenuOf($id) }
"right click: $menu"
[Hands]::Press(0x1B)
[void](Until 'the end of the menu' { -not [Hands]::MenuOf($id) })
[Hands]::Press(0x12)
$bar = Until 'the keyboard on the menu bar' { Keyboard | Where-Object { $_ -like "$id ControlType.Menu*" } }
"Alt: $bar"
[Hands]::Press(0x28)
$open = Until 'the keyboard in the first menu' { Keyboard | Where-Object { $_ -like "$id ControlType.Menu *" } }
[Hands]::Press(0x28)
$item = Until 'the first item' { Keyboard | Where-Object { $_ -like "$id ControlType.MenuItem *" -and $_ -ne $bar } }
"Down twice: $open, $item"
[Hands]::Press(0x1B)
[void](Until 'the end of the menu bar' { Keyboard | Where-Object { $_ -notlike "* ControlType.Menu*" } })
"##;

/// Needs the project in the list of the start screen.
pub(crate) fn use_the_menus(home: &Home, project: &str) -> Checked {
    let mut program = home.app();
    // Windows keeps the jump list in the folder of the person, and finds it with this. The files of the app stay
    // in the temporary folder.
    if let Some(folder) = std::env::var_os("USERPROFILE") {
        program.env("USERPROFILE", folder);
    }
    let mut app = App::start_with(program, home, "the start before the menus")?;
    let done = Command::new("powershell")
        .args(["-NoProfile", "-Command", HANDS])
        .env("WRENSMITH_CHECK_ID", app.0.id().to_string())
        .env("WRENSMITH_CHECK_PROJECT", project)
        .status()?;
    demand(
        done.success(),
        "a person could not use the menus or the jump list",
    )?;
    app.end()
}
