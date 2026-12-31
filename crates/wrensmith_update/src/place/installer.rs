// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};
use std::{env, fs, io};

use semver::Version;
use winsafe::{GetSystemMetrics, co};
use wrensmith_process::{Ended, Folder, Program, Start, run_after_this};

use crate::downloads::for_the_moment;
use crate::problem::Cause;
use crate::seal::Seal;
use crate::trial::Trouble;
use crate::{Next, Problem, Setup, Trial, downloads, trial};

/// An installer that `msiexec` starts when the app has ended.
#[derive(Debug)]
pub(crate) struct Prepared {
    package: PathBuf,
    seal: Seal,
    app: PathBuf,
}

/// The installer asks for the rights that it needs itself.
#[expect(clippy::unnecessary_wraps, reason = "the other systems can say no")]
pub(crate) fn check(_app: &Path) -> Result<(), Problem> {
    Ok(())
}

/// Windows would end the installer in the middle, and only the next one brings the old version back.
pub(crate) fn may_begin() -> Result<(), Problem> {
    if GetSystemMetrics(co::SM::SHUTTINGDOWN) == 0 {
        Ok(())
    } else {
        Err(Problem::Other("Windows is ending the session".into()))
    }
}

/// Windows brings an installation back that ended in the middle.
pub(crate) fn clean(_app: &Path) {}

impl Prepared {
    pub(crate) fn new(
        package: &Path,
        seal: &Seal,
        app: &Path,
        version: &Version,
        setup: &Setup,
    ) -> Result<Self, Problem> {
        let held = seal.check(package)?;
        try_out(package, version, setup)?;
        drop(held);
        Ok(Self {
            package: package.to_owned(),
            seal: seal.clone(),
            app: app.to_owned(),
        })
    }

    /// Lets a script wait for the end of this program. It installs the package without a window of its own,
    /// so there is nothing for the caller to start.
    ///
    /// The package can have waited for days, so each byte is checked again, and nobody can write to it until this
    /// program ends. `msiexec` starts right after that.
    pub(crate) fn put_in_place(self, next: Next) -> Result<Option<PathBuf>, Problem> {
        let held = self.seal.check(&self.package)?;
        let data = env::var_os("LOCALAPPDATA").unwrap_or_default();
        let text = script_for(&self.package, &self.app, Path::new(&data), next)?;
        // Security software blocks a script with more than one dot in its name:
        // https://github.com/AprilNEA/gpui-updater/commit/344b13bd
        let script = self.package.with_file_name("install.cmd");
        let around = script.parent().unwrap_or(&script);
        downloads::write(&script, text).map_err(Problem::of_downloads(around))?;
        run_after_this(&script, held).map_err(Problem::of_the_system)?;
        Ok(None)
    }
}

/// Unpacks the package without installing it, and lets the app in it start once.
///
/// Windows calls that an administrative installation, and it writes down nothing:
/// <https://learn.microsoft.com/en-us/windows/win32/msi/administrative-installation>
///
/// A script does it, because `msiexec` only takes a folder with a space when the quotes stand behind
/// `TARGETDIR=`. Otherwise it shows its help and waits.
fn try_out(package: &Path, version: &Version, setup: &Setup) -> Result<(), Problem> {
    let Trial::Within(limit) = setup.trial else {
        tracing::warn!("nobody tries whether the new version starts");
        return Ok(());
    };
    let around = package
        .parent()
        .ok_or_else(|| Problem::NotWhole("no folder".into()))?;
    let folder = for_the_moment(around).map_err(Problem::of_downloads(around))?;
    // Beside the package, because `msiexec` does not take a path with `..` in it.
    let script = package.with_file_name("unpack.cmd");
    let new = plain(folder.path().file_name().map(Path::new))?;
    let name = plain(package.file_name().map(Path::new))?;
    let text = format!(
        "@echo off\r\n\"%SystemRoot%\\System32\\msiexec.exe\" /a \"%~dp0{name}\" /qn \
         /l*v \"%~dp0unpack.log\" TARGETDIR=\"%~dp0{new}\"\r\n"
    );
    downloads::write(&script, text).map_err(Problem::of_downloads(around))?;
    let start = || -> Result<Start, Cause> {
        Ok(Start::new(
            Program::of_the_system(&script)?,
            Folder::elsewhere(around)?,
        ))
    };
    let start = start().map_err(Problem::Other)?;
    trial::run(&setup.programs, start, limit).map_err(|trouble| {
        // NOTE: our own design; without a log the problem has a name that says less.
        let log = fs::read(around.join("unpack.log")).unwrap_or_default();
        not_unpacked(trouble, &log)
    })?;
    let app = find(folder.path(), "wrensmith.exe")
        .map_err(Problem::of_the_system)?
        .ok_or_else(|| Problem::NotWhole("the package has no app".into()))?;
    setup.try_out(&app, around, version)
}

/// Names what went wrong. `msiexec` ends with 1618 when another installation runs, and with 1603 for almost
/// everything else. Then its log has the number of the message, which is the same in every language:
///
/// - <https://learn.microsoft.com/en-us/windows/win32/msi/error-codes>
/// - <https://learn.microsoft.com/en-us/windows/win32/msi/windows-installer-error-messages>
fn not_unpacked(trouble: Trouble, log: &[u8]) -> Problem {
    // It is in UTF-16.
    let log: Vec<u8> = log.iter().copied().filter(|byte| *byte != 0).collect();
    let log = String::from_utf8_lossy(&log);
    match trouble {
        Trouble::NotInTime(_) => Problem::TooSlow(trouble.into()),
        Trouble::NotStarted(_) => Problem::Other(trouble.into()),
        Trouble::Ended {
            how: Ended::Code(1618),
            ..
        } => Problem::AnotherInstallation(trouble.into()),
        Trouble::Ended { .. }
            if ["1: 1307 2:", "1: 1601 2:"]
                .iter()
                .any(|full| log.contains(full)) =>
        {
            Problem::DiskFull(trouble.into())
        }
        Trouble::Ended { .. } => Problem::NotWhole(trouble.into()),
    }
}

/// Finds a file by its name in a folder and those below.
fn find(folder: &Path, name: &str) -> io::Result<Option<PathBuf>> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            if let Some(found) = find(&entry.path(), name)? {
                return Ok(Some(found));
            }
        } else if entry.file_name() == *name {
            return Ok(Some(entry.path()));
        }
    }
    Ok(None)
}

/// Installs the package. When the app starts again, it does so whatever `msiexec` says: that can end with an
/// error although the new version is there, and otherwise the old one starts and tells about it.
///
/// `cmd` reads a script in the code page of the computer. So the parts of a path that a person chose come from
/// variables: <https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/call>
fn script_for(package: &Path, app: &Path, data: &Path, next: Next) -> Result<String, Problem> {
    let package = plain(package.file_name().map(Path::new))?;
    let mut lines = vec![
        "@echo off".to_owned(),
        r#"cd /d "%SystemRoot%""#.to_owned(),
        format!(
            r#""%SystemRoot%\System32\msiexec.exe" /i "%~dp0{package}" /passive /norestart /l*v "%~dp0install.log""#
        ),
    ];
    if next == Next::StartAgain {
        let app = app.strip_prefix(data).ok();
        let folder = plain(app.and_then(Path::parent))?;
        let app = plain(app)?;
        lines.push(format!(
            r#"if exist "%LOCALAPPDATA%\{app}" start "" /d "%LOCALAPPDATA%\{folder}" "%LOCALAPPDATA%\{app}""#
        ));
    }
    lines.push(String::new());
    Ok(lines.join("\r\n"))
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

    #[test]
    fn each_failure_of_the_unpacking_has_its_name() {
        let ended = |code| Trouble::Ended {
            how: Ended::Code(code),
            errors: String::new(),
        };
        let log: Vec<u8> = r"MSI (s) (6C:00): Note: 1: 1307 2: D:\new\wrensmith.exe"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert!(matches!(
            not_unpacked(ended(1603), &log),
            Problem::DiskFull(_)
        ));
        assert!(matches!(
            not_unpacked(ended(1603), b""),
            Problem::NotWhole(_)
        ));
        assert!(matches!(
            not_unpacked(ended(1618), b""),
            Problem::AnotherInstallation(_)
        ));
        let slow = Trouble::NotInTime(std::time::Duration::from_secs(1));
        assert!(matches!(not_unpacked(slow, b""), Problem::TooSlow(_)));
    }

    /// `packaging/windows/try.ps1` runs it.
    #[test]
    fn the_script_holds_no_text_of_a_person() {
        let data = PathBuf::from("C:\\Users\\J\u{fc}rgen 100%\\AppData\\Local");
        let data = data.as_path();
        let app = data.join(r"Programs\Wrensmith\wrensmith.exe");
        let package = data.join(r"Wrensmith\update\Wrensmith-0.2.0-windows-x86_64.msi");
        let script = script_for(&package, &app, data, Next::StartAgain).expect("a script");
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
            assert!(
                script_for(Path::new(wrong), &app, data, Next::End).is_err(),
                "{wrong}"
            );
        }
        assert!(
            script_for(
                &package,
                Path::new(r"D:\wrensmith.exe"),
                data,
                Next::StartAgain
            )
            .is_err()
        );
        let end = script_for(&package, &app, data, Next::End).expect("a script");
        assert!(!end.contains("wrensmith.exe"), "{end}");
    }
}
