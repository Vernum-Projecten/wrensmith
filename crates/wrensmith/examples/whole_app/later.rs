// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A second process opens its project in the app that runs, and that app comes to the front (DSK-14).

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Instant;

use wrensmith_project::look::look_at;
use wrensmith_project::recent::RecentFile;
use wrensmith_project::trust::{OwnFolders, TrustFile, TrustQuestion};
use wrensmith_project::{Build, Folders, Surroundings};

use crate::home::Home;
use crate::{App, Checked, LIMIT, STEP, demand, wait};

/// Tells a process of this program to trust the folder that it gets, or to look for it in the list.
pub(crate) const TRUST: &str = "trust";
pub(crate) const IS_OPENED: &str = "is opened";

pub(crate) fn check(home: &Home, name: &str) -> Checked {
    let project = make_game(home.folder(), name)?;
    let trusted = home.app_as(TRUST).arg(&project).status()?;
    demand(trusted.success(), "the project could not be trusted")?;

    let mut first = App::start(home, "the start before a second one with a project")?;
    #[cfg(windows)]
    let other = in_front::Other::start(&first)?;
    let mut second = home.app().arg(&project).spawn()?;
    let ended = wait(&mut second, "the second start with a project")?;
    demand(ended, "the second start did not hand its project over")?;

    let start = Instant::now();
    while !home.app_as(IS_OPENED).arg(&project).status()?.success() {
        demand(
            start.elapsed() < LIMIT,
            "the first app did not open the project",
        )?;
        thread::sleep(STEP);
    }
    #[cfg(windows)]
    in_front::check(&first, other)?;
    first.end()
}

/// Writes a small game. Its Bevy is an empty crate beside it, so a build needs no network.
fn make_game(around: &Path, name: &str) -> Result<PathBuf, Box<dyn Error>> {
    let folder = around.join(name);
    let game = format!(
        "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\
         [dependencies]\nbevy = {{ path = \"bevy\" }}\n[workspace]\n"
    );
    let bevy = "[package]\nname = \"bevy\"\nversion = \"0.20.1\"\nedition = \"2024\"\n";
    for (file, text) in [
        ("Cargo.toml", game.as_str()),
        ("src/main.rs", "fn main() {}\n"),
        ("bevy/Cargo.toml", bevy),
        ("bevy/src/lib.rs", ""),
    ] {
        let file = folder.join(file);
        fs::create_dir_all(file.parent().ok_or("a file without a folder")?)?;
        fs::write(file, text)?;
    }
    Ok(folder)
}

/// Does what one of the two parts says, in the folders of the app.
pub(crate) fn play(part: &str) -> Checked {
    let folder = PathBuf::from(std::env::args_os().nth(1).ok_or("no folder")?);
    let folders = Folders::find(Build::current(), &Surroundings::current())?;
    let looked = look_at(&folder)?;
    if part == TRUST {
        let question = TrustQuestion::about(&looked, &OwnFolders::default());
        TrustFile::new(&folders).user_trusts(&question)?;
        return Ok(());
    }
    let list = RecentFile::new(&folders).read()?;
    let folder = fs::canonicalize(folder)?;
    let is_there = list
        .iter()
        .any(|project| fs::canonicalize(project.folder.raw()).is_ok_and(|other| other == folder));
    demand(is_there, "the project is not in the list")
}

/// Windows says which window is in front and has the keyboard.
#[cfg(windows)]
mod in_front {
    use std::process::{Child, Command, Stdio};

    use super::{App, Checked, Error, Instant, LIMIT, STEP, demand, thread};

    /// Is a window of another program that lies in front of the app. It closes with this value.
    pub(super) struct Other(Child);

    impl Drop for Other {
        fn drop(&mut self) {
            // It can be gone already.
            drop(self.0.kill());
            drop(self.0.wait());
        }
    }

    const OTHER: &str = "Add-Type -AssemblyName System.Windows.Forms; \
        $form = New-Object System.Windows.Forms.Form; $form.Text = 'in front'; $form.TopMost = $true; \
        $form.Add_Shown({ $form.TopMost = $false; $form.Activate() }); \
        [System.Windows.Forms.Application]::Run($form)";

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

    fn powershell(text: &str) -> Command {
        let mut shell = Command::new("powershell");
        shell.args(["-NoProfile", "-STA", "-Command", text]);
        shell
    }

    /// Returns the process in front, and the kind and the name of what has the keyboard.
    fn look() -> Result<(u32, String), Box<dyn Error>> {
        let output = powershell(LOOK).output()?;
        let said = String::from_utf8_lossy(&output.stdout);
        let (id, keyboard) = said
            .trim()
            .split_once(' ')
            .ok_or("nobody says what is in front")?;
        Ok((id.parse()?, keyboard.to_owned()))
    }

    impl Other {
        pub(super) fn start(app: &App) -> Result<Self, Box<dyn Error>> {
            let other = Self(powershell(OTHER).stdin(Stdio::null()).spawn()?);
            let start = Instant::now();
            while look()?.0 == app.id() {
                demand(
                    start.elapsed() < LIMIT,
                    "no other window comes to the front",
                )?;
                thread::sleep(STEP);
            }
            Ok(other)
        }
    }

    pub(super) fn check(app: &App, other: Other) -> Checked {
        let start = Instant::now();
        let mut seen = look()?;
        while seen.0 != app.id() {
            demand(start.elapsed() < LIMIT, "the app did not come to the front")?;
            thread::sleep(STEP);
            seen = look()?;
        }
        eprintln!("in front, with the keyboard on: {}", seen.1);
        drop(other);
        // GPUI presses Alt to come to the front, and a lone Alt goes to the menu bar.
        demand(
            !seen.1.contains("ControlType.Menu"),
            "the menu bar has the keyboard after the app came to the front",
        )
    }
}
