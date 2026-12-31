// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};
use std::{env, fs};

use gpui_updater_core::install::{self, StagedInstall};
use gpui_updater_core::{InstallOptions, MsiUi};
use semver::Version;

use crate::{Next, Problem, Setup};

/// An installer that `msiexec` starts when the app has ended.
#[derive(Debug)]
pub(crate) struct Prepared {
    staged: StagedInstall,
    package: PathBuf,
    app: PathBuf,
}

/// The installer asks for the rights that it needs itself.
#[expect(clippy::unnecessary_wraps, reason = "the other systems can say no")]
pub(crate) fn check(_app: &Path) -> Result<(), Problem> {
    Ok(())
}

/// Windows brings an installation back that ended in the middle.
pub(crate) fn clean(_app: &Path) {}

impl Prepared {
    pub(crate) fn new(
        package: &Path,
        app: &Path,
        _version: &Version,
        _setup: &Setup,
    ) -> Result<Self, Problem> {
        let options = InstallOptions::new().msi_ui(MsiUi::Passive);
        Ok(Self {
            staged: install::stage(package, app, &options)?,
            package: package.to_owned(),
            app: app.to_owned(),
        })
    }

    /// Returns what to start after this program has ended.
    pub(crate) fn put_in_place(self, next: Next) -> Result<Option<PathBuf>, Problem> {
        match next {
            Next::End => {
                self.staged.finish_on_quit()?;
                Ok(None)
            }
            // Our own script names `msiexec` with its whole path, and starts the app after every end of it.
            Next::StartAgain => {
                let data = env::var_os("LOCALAPPDATA").unwrap_or_default();
                // Security software blocks a script with more than one dot in its name:
                // https://github.com/AprilNEA/gpui-updater/commit/344b13bd
                let script = self.package.with_file_name("install.cmd");
                let text = script_for(&self.package, &self.app, Path::new(&data))?;
                fs::write(&script, text).map_err(Problem::of_the_system)?;
                Ok(Some(script))
            }
        }
    }
}

/// Installs the package and then starts the app, whatever `msiexec` says: it can end with an error although
/// the new version is there, and otherwise the old one starts and tells about it.
///
/// `cmd` reads a script in the code page of the computer. So the parts of a path that a person chose come from
/// variables: <https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/call>
fn script_for(package: &Path, app: &Path, data: &Path) -> Result<String, Problem> {
    let package = plain(package.file_name().map(Path::new))?;
    let app = app.strip_prefix(data).ok();
    let folder = plain(app.and_then(Path::parent))?;
    let app = plain(app)?;
    Ok([
        "@echo off",
        r#"cd /d "%SystemRoot%""#,
        &format!(
            r#""%SystemRoot%\System32\msiexec.exe" /i "%~dp0{package}" /passive /norestart /l*v "%~dp0install.log""#
        ),
        &format!(
            r#"if exist "%LOCALAPPDATA%\{app}" start "" /d "%LOCALAPPDATA%\{folder}" "%LOCALAPPDATA%\{app}""#
        ),
        "",
    ]
    .join("\r\n"))
}

/// Returns a path that `cmd` reads in the same way in every code page.
fn plain(path: Option<&Path>) -> Result<&str, Problem> {
    path.and_then(Path::to_str)
        .filter(|text| {
            text.chars()
                .all(|letter| letter.is_ascii_alphanumeric() || r"\-_. ".contains(letter))
        })
        .ok_or_else(|| Problem::Other("the script cannot name this place".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `packaging/windows/try.ps1` runs it.
    #[test]
    fn the_script_holds_no_text_of_a_person() {
        let data = PathBuf::from("C:\\Users\\J\u{fc}rgen 100%\\AppData\\Local");
        let data = data.as_path();
        let app = data.join(r"Programs\Wrensmith\wrensmith.exe");
        let package = data.join(r"Wrensmith\update\Wrensmith-0.2.0-windows-x86_64.msi");
        let script = script_for(&package, &app, data).expect("a script");
        assert!(script.is_ascii() && !script.contains("rgen"), "{script}");
        assert!(
            script.contains(r#""%~dp0Wrensmith-0.2.0-windows-x86_64.msi""#),
            "{script}"
        );
        assert!(
            script.contains(r#"cd /d "%SystemRoot%""#)
                && script.contains(r#""%SystemRoot%\System32\msiexec.exe" /i"#),
            "{script}"
        );
        for wrong in ["a&b.msi", "a%b.msi", "a\u{fc}.msi"] {
            assert!(script_for(Path::new(wrong), &app, data).is_err(), "{wrong}");
        }
        assert!(script_for(&package, Path::new(r"D:\wrensmith.exe"), data).is_err());
    }
}
