// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Somebody clicks in another program on Windows, and that program starts Wrensmith, as Explorer does.

use std::error::Error;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Instant;

use crate::home::Home;
use crate::{App, Checked, HANDED_OVER, LIMIT, STEP, demand};

/// Shows a window with one large button, and clicks it with the mouse. Only a program with the last
/// click may come to the front, and only that one can pass this right on.
/// NOTE: Microsoft, `SetForegroundWindow` and `AllowSetForegroundWindow`.
const OTHER: &str = r#"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Namespace Win -Name User -MemberDefinition @'
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint what, uint x, uint y, uint data, UIntPtr more);
'@
$form = New-Object System.Windows.Forms.Form
$form.Text = 'Another program'
$form.StartPosition = 'Manual'
$form.Bounds = New-Object System.Drawing.Rectangle 200, 200, 400, 300
$form.TopMost = $true
$button = New-Object System.Windows.Forms.Button
$button.Text = 'Start it'
$button.Dock = 'Fill'
$form.Controls.Add($button)
$button.Add_Click({
    # No window is in front while the last one still lets go.
    $end = (Get-Date).AddSeconds(20)
    while ([Win.User]::GetForegroundWindow() -ne $form.Handle) {
        if ((Get-Date) -gt $end) {
            [Console]::Error.WriteLine('the click did not bring the other program to the front')
            [Environment]::Exit(1)
        }
        [System.Windows.Forms.Application]::DoEvents()
        Start-Sleep -Milliseconds 20
    }
    $start = New-Object System.Diagnostics.ProcessStartInfo $env:WRENSMITH_CHECK_APP
    $start.Arguments = '"' + $env:WRENSMITH_CHECK_PROJECT + '"'
    $start.UseShellExecute = $false
    [void][System.Diagnostics.Process]::Start($start)
})
$timer = New-Object System.Windows.Forms.Timer
$timer.Interval = 500
$timer.Add_Tick({
    $timer.Stop()
    $middle = $button.PointToScreen((New-Object System.Drawing.Point ($button.Width / 2), ($button.Height / 2)))
    [void][Win.User]::SetCursorPos($middle.X, $middle.Y)
    [Win.User]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero)
    [Win.User]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
})
$form.Add_Shown({ $timer.Start() })
[System.Windows.Forms.Application]::Run($form)
"#;

/// Prints the number of the process whose window is in front, and what has the keyboard.
/// NOTE: Microsoft, `GetForegroundWindow` and `AutomationElement.FocusedElement`.
const LOOK: &str = r#"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type -Namespace Win -Name User -MemberDefinition @'
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr window, out uint id);
'@
$id = [uint32]0
[void][Win.User]::GetWindowThreadProcessId([Win.User]::GetForegroundWindow(), [ref]$id)
$keyboard = [System.Windows.Automation.AutomationElement]::FocusedElement.Current
"$id $($keyboard.ControlType.ProgrammaticName) $($keyboard.Name)"
"#;

/// The other program, which closes with this value.
struct Other(Child);

impl Drop for Other {
    fn drop(&mut self) {
        // It can be gone already.
        drop(self.0.kill());
        drop(self.0.wait());
    }
}

/// What a person sees and where they type.
struct Seen {
    process: u32,
    keyboard: String,
}

fn powershell(mut shell: Command, text: &str) -> Command {
    shell.args(["-NoProfile", "-STA", "-Command", text]);
    shell
}

fn look() -> Result<Seen, Box<dyn Error>> {
    let output = powershell(Command::new("powershell"), LOOK).output()?;
    let said = String::from_utf8_lossy(&output.stdout);
    let (process, keyboard) = said
        .trim()
        .split_once(' ')
        .ok_or("nobody says what is in front")?;
    Ok(Seen {
        process: process.parse()?,
        keyboard: keyboard.to_owned(),
    })
}

fn wait_until(
    is_so: impl Fn(&Seen) -> bool,
    otherwise: &'static str,
) -> Result<Seen, Box<dyn Error>> {
    let start = Instant::now();
    loop {
        let seen = look()?;
        if is_so(&seen) {
            return Ok(seen);
        }
        if start.elapsed() >= LIMIT {
            eprintln!("in front: {}, keyboard: {}", seen.process, seen.keyboard);
            return Err(otherwise.into());
        }
        thread::sleep(STEP);
    }
}

/// Clicks in another program, which starts the app a second time, and waits until the first one is in front.
pub(super) fn start_from_another_program(home: &Home, first: &App, project: &Path) -> Checked {
    let app = home.app();
    let mut shell = Command::new("powershell");
    for (name, value) in app.get_envs() {
        match value {
            Some(value) => shell.env(name, value),
            None => shell.env_remove(name),
        };
    }
    shell
        .env("WRENSMITH_CHECK_APP", app.get_program())
        .env("WRENSMITH_CHECK_PROJECT", project)
        .stdin(Stdio::null());
    let before = home.logged(HANDED_OVER);
    let other = Other(powershell(shell, OTHER).spawn()?);
    // The app was in front all the time until the click.
    home.until_logged(HANDED_OVER, before.saturating_add(1))?;
    let seen = wait_until(
        |seen| seen.process == first.id(),
        "the app did not come to the front",
    )?;
    eprintln!("in front, with the keyboard on: {}", seen.keyboard);
    drop(other);
    // GPUI presses Alt to come to the front, and a lone Alt goes to the menu bar.
    demand(
        !seen.keyboard.contains("ControlType.Menu"),
        "the menu bar has the keyboard after the app came to the front",
    )
}

/// The app asks about a project that nobody trusted, and the keyboard is on the button that changes nothing.
pub(super) fn a_stranger_gets_a_question(home: &Home, first: &App, project: &Path) -> Checked {
    start_from_another_program(home, first, project)?;
    let seen = wait_until(
        |seen| seen.process == first.id() && seen.keyboard == "ControlType.Button Cancel",
        "the keyboard is not on the button that changes nothing",
    )?;
    eprintln!(
        "a stranger gets a question, with the keyboard on: {}",
        seen.keyboard
    );
    Ok(())
}
