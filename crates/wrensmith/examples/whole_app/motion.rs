// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The app moves less when the system asks for that, and as usual when it does not.
//!
//! GPUI Kit asks macOS and Windows itself and never does so in a test. This changes a setting of the computer, so it only
//! runs on those of GitHub. On Linux the desktop says it, and `theme::system` tests what the app does then.

use std::process::{Command, Output};

use crate::home::Home;
use crate::{App, Checked};

/// Puts the setting back as it was, also after a failed check.
struct Back(Option<bool>);

impl Drop for Back {
    fn drop(&mut self) {
        if let Err(error) = set(self.0) {
            eprintln!("less motion was not put back: {error}");
        }
    }
}

pub(crate) fn check(home: &Home) -> Checked {
    if std::env::var_os("GITHUB_ACTIONS").is_none() {
        eprintln!("less motion is only checked on the computers of GitHub");
        return Ok(());
    }
    let _back = Back(now()?);
    for less in [true, false] {
        let asked = set(Some(less))?;
        if !asked.status.success() {
            let why = String::from_utf8_lossy(&asked.stderr);
            eprintln!("less motion was NOT checked, because the system refuses the change: {why}");
            return Ok(());
        }
        let says = now()?;
        if says != Some(less) {
            return Err(
                format!("less motion was set to {less}, and the system says {says:?}").into(),
            );
        }
        let says = format!("motion as the system asks less={less}");
        let before = home.logged(&says);
        let mut app = App::start(home, "the start with another motion")?;
        home.until_logged(&says, before + 1)?;
        app.end()?;
        eprintln!("the app says: {says}");
    }
    Ok(())
}

/// Returns what the system asks for now, or nothing when nobody chose it yet.
#[cfg(target_os = "macos")]
fn now() -> std::io::Result<Option<bool>> {
    let read = ["read", "com.apple.universalaccess", "reduceMotion"];
    let says = Command::new("defaults").args(read).output()?;
    Ok(says.status.success().then(|| says.stdout.starts_with(b"1")))
}

#[cfg(target_os = "macos")]
fn set(less: Option<bool>) -> std::io::Result<Output> {
    let place = ["com.apple.universalaccess", "reduceMotion"];
    let mut defaults = Command::new("defaults");
    match less {
        Some(less) => {
            let value = ["-bool", if less { "true" } else { "false" }];
            defaults.arg("write").args(place).args(value)
        }
        None => defaults.arg("delete").args(place),
    };
    defaults.output()
}

#[cfg(windows)]
fn now() -> std::io::Result<Option<bool>> {
    let found = powershell("[Motion]::Moves()")?;
    // PowerShell writes `True` and `False`.
    match String::from_utf8_lossy(&found.stdout).trim() {
        "True" => Ok(Some(false)),
        "False" => Ok(Some(true)),
        _ => Err(std::io::Error::other(format!("Windows says {found:?}"))),
    }
}

#[cfg(windows)]
fn set(less: Option<bool>) -> std::io::Result<Output> {
    let moves = if less == Some(true) {
        "$false"
    } else {
        "$true"
    };
    powershell(&format!("[Motion]::Move({moves})"))
}

/// NOTE: Microsoft, `SystemParametersInfoW`: `SPI_GETCLIENTAREAANIMATION` is 0x1042 and writes a `BOOL`.
/// `SPI_SETCLIENTAREAANIMATION` is 0x1043 and takes it in place of the pointer. Without a flag it ends with the session.
#[cfg(windows)]
fn powershell(call: &str) -> std::io::Result<Output> {
    const MOTION: &str = r#"
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
public static class Motion {
    [DllImport("user32.dll", SetLastError = true)]
    static extern bool SystemParametersInfoW(uint action, uint first, out int value, uint flags);
    [DllImport("user32.dll", SetLastError = true)]
    static extern bool SystemParametersInfoW(uint action, uint first, IntPtr value, uint flags);
    public static bool Moves() {
        int moves;
        if (!SystemParametersInfoW(0x1042, 0, out moves, 0)) throw new Win32Exception();
        return moves != 0;
    }
    public static void Move(bool moves) {
        if (!SystemParametersInfoW(0x1043, 0, new IntPtr(moves ? 1 : 0), 0)) throw new Win32Exception();
    }
}
'@
"#;
    let script = format!("{MOTION}{call}\n");
    Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .output()
}
