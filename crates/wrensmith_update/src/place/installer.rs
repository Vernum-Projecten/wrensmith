// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

use semver::Version;
use winsafe::{GetSystemMetrics, co};
use wrensmith_process::{Ended, Folder, Program, Start, run_after_this};

use crate::downloads::{
    Downloads, INSTALL, INSTALL_LOG, OpenDownloads, PACKAGE, TRIAL, UNPACK, UNPACK_LOG,
};
use crate::own::OwnFolder;
use crate::problem::Cause;
use crate::seal::Seal;
use crate::trial::Trouble;
use crate::{Next, Problem, Setup, Trial, trial};

/// An installer that `msiexec` starts when the app has ended.
#[derive(Debug)]
pub(crate) struct Prepared {
    downloads: Downloads,
    seal: Seal,
    app: PathBuf,
    asks: bool,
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
        downloads: &OpenDownloads,
        seal: &Seal,
        app: &Path,
        version: &Version,
        setup: &Setup,
    ) -> Result<Self, Problem> {
        let held = seal.check(downloads.read(PACKAGE)?)?;
        let asks = try_out(downloads, app, version, setup)?;
        drop(held);
        Ok(Self {
            downloads: Downloads::of(&setup.folders),
            seal: seal.clone(),
            app: app.to_owned(),
            asks,
        })
    }

    /// Lets a script wait for the end of this program. It installs the package without a question, so there is nothing
    /// for the caller to start. Only new terms for the parts of Microsoft open the page of the installer (ADR 0040).
    ///
    /// The package can have waited for days, so each byte is checked again, and nobody can write to it until this
    /// program ends. `msiexec` starts right after that.
    pub(crate) fn put_in_place(self, next: Next) -> Result<Option<PathBuf>, Problem> {
        let downloads = self.downloads.open()?;
        let held = self.seal.check(downloads.read(PACKAGE)?)?;
        let data = env::var_os("LOCALAPPDATA").unwrap_or_default();
        let text = script_for(&self.app, Path::new(&data), next, self.asks)?;
        downloads.write(INSTALL, text)?;
        run_after_this(&downloads.path().join(INSTALL), held).map_err(Problem::of_the_system)?;
        Ok(None)
    }
}

/// Unpacks the package without installing it, and lets the app in it start once. Says whether the person has to agree to
/// new terms.
///
/// Windows calls that an administrative installation, and it writes down nothing:
/// <https://learn.microsoft.com/en-us/windows/win32/msi/administrative-installation>
///
/// A script does it, because `msiexec` only takes a folder with a space when the quotes stand behind
/// `TARGETDIR=`. Otherwise it shows its help and waits.
fn try_out(
    downloads: &OpenDownloads,
    installed: &Path,
    version: &Version,
    setup: &Setup,
) -> Result<bool, Problem> {
    let Trial::Within(limit) = setup.trial else {
        tracing::warn!("nobody tries whether the new version starts");
        return Ok(false);
    };
    let around = downloads.path();
    let folder =
        OwnFolder::new(around, OsStr::new(TRIAL)).map_err(Problem::of_downloads(around))?;
    // Beside the package, because `msiexec` does not take a path with `..` in it.
    let new = plain(folder.path().file_name().map(Path::new))?;
    let text = format!(
        "@echo off\r\n\"%SystemRoot%\\System32\\msiexec.exe\" /a \"%~dp0{PACKAGE}\" /qn \
         /l*v \"%~dp0{UNPACK_LOG}\" TARGETDIR=\"%~dp0{new}\"\r\n"
    );
    downloads.write(UNPACK, text)?;
    let start = || -> Result<Start, Cause> {
        Ok(Start::new(
            Program::of_the_system(&around.join(UNPACK))?,
            Folder::elsewhere(around)?,
        ))
    };
    let start = start().map_err(Problem::Other)?;
    trial::run(&setup.programs, start, limit).map_err(|trouble| {
        let log = fs::read(around.join(UNPACK_LOG));
        if let Err(error) = &log {
            tracing::warn!(%error, "nobody can read what msiexec wrote");
        }
        not_unpacked(trouble, log.ok().as_deref(), has_room(around))
    })?;
    let app = find(folder.path(), "wrensmith.exe")
        .map_err(Problem::of_the_system)?
        .ok_or_else(|| Problem::NotWhole("the package has no app".into()))?;
    setup.try_out(&app, around, version)?;
    Ok(has_new_terms(installed, &app))
}

/// Says whether an app comes with other terms for the parts of Microsoft than the installed one, to which the person
/// agreed. A version without such terms has nothing to agree to.
fn has_new_terms(installed: &Path, new: &Path) -> bool {
    let terms = |app: &Path| {
        let folder = app.with_file_name("licences");
        fs::read(folder.join("microsoft-runtime.txt")).ok()
    };
    terms(new).is_some_and(|new| terms(installed) != Some(new))
}

/// Whether the disk has room to unpack the package now. Windows first copies it, and what comes out of it is at
/// least as large. When nobody knows, it has.
fn has_room(around: &Path) -> bool {
    let known = || -> Result<bool, Cause> {
        let package = fs::metadata(around.join(PACKAGE))?.len();
        let folder = around.to_str().ok_or("the folder is no text")?;
        let mut free = 0;
        winsafe::GetDiskFreeSpaceEx(Some(folder), Some(&mut free), None, None)?;
        Ok(free >= package.saturating_mul(2))
    };
    known().unwrap_or_else(|error| {
        tracing::warn!(%error, "nobody knows how much room the disk has");
        true
    })
}

/// Names what went wrong. `msiexec` ends with 112 when there is no room for a copy of the package, with 1618 when
/// another installation runs, and with 1603 for almost everything else. Then its log has the number of the message,
/// which is the same in every language:
///
/// - <https://learn.microsoft.com/en-us/windows/win32/debug/system-error-codes--0-499->
/// - <https://learn.microsoft.com/en-us/windows/win32/msi/error-codes>
/// - <https://learn.microsoft.com/en-us/windows/win32/msi/windows-installer-error-messages>
fn not_unpacked(trouble: Trouble, log: Option<&[u8]>, has_room: bool) -> Problem {
    // It is in UTF-16.
    let log: Vec<u8> = log
        .unwrap_or_default()
        .iter()
        .copied()
        .filter(|byte| *byte != 0)
        .collect();
    let log = String::from_utf8_lossy(&log);
    match trouble {
        Trouble::NotInTime(_) => Problem::TooSlow(trouble.into()),
        Trouble::NotStarted(_) => Problem::Other(trouble.into()),
        Trouble::Ended {
            how: Ended::Code(1618),
            ..
        } => Problem::AnotherInstallation(trouble.into()),
        Trouble::Ended {
            how: Ended::Code(112),
            ..
        } => Problem::DiskFull(trouble.into()),
        Trouble::Ended { .. }
            if !has_room
                || ["1: 1307 2:", "1: 1601 2:"]
                    .iter()
                    .any(|full| log.contains(full)) =>
        {
            Problem::DiskFull(trouble.into())
        }
        // Nothing says that the package is not whole.
        Trouble::Ended { .. } if log.is_empty() => Problem::Other(trouble.into()),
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
fn script_for(app: &Path, data: &Path, next: Next, asks: bool) -> Result<String, Problem> {
    // Without this word the installer opens its page, and the person can also say no.
    let quietly = if asks { "" } else { " /passive" };
    let mut lines = vec![
        "@echo off".to_owned(),
        r#"cd /d "%SystemRoot%""#.to_owned(),
        format!(
            r#""%SystemRoot%\System32\msiexec.exe" /i "%~dp0{PACKAGE}"{quietly} /norestart /l*v "%~dp0{INSTALL_LOG}""#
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
        let full = |code, log, has_room| {
            matches!(
                not_unpacked(ended(code), log, has_room),
                Problem::DiskFull(_)
            )
        };
        let else_wrong = Some(b"Note: 1: 1335 2: wix.cab".as_slice());
        assert!(full(1603, Some(&log), true));
        assert!(full(112, None, true));
        assert!(full(1603, else_wrong, false));
        assert!(full(1603, None, false));
        assert!(matches!(
            not_unpacked(ended(1603), else_wrong, true),
            Problem::NotWhole(_)
        ));
        for nothing in [None, Some(b"".as_slice())] {
            assert!(matches!(
                not_unpacked(ended(1603), nothing, true),
                Problem::Other(_)
            ));
        }
        assert!(matches!(
            not_unpacked(ended(1618), None, false),
            Problem::AnotherInstallation(_)
        ));
        let slow = Trouble::NotInTime(std::time::Duration::from_secs(1));
        assert!(matches!(
            not_unpacked(slow, None, true),
            Problem::TooSlow(_)
        ));
    }

    #[test]
    fn a_disk_has_room_for_a_small_package_and_when_nobody_knows() {
        let folder = tempfile::tempdir().unwrap();
        // There is no package yet.
        assert!(has_room(folder.path()));
        fs::write(folder.path().join(PACKAGE), "small").unwrap();
        assert!(has_room(folder.path()));
    }

    /// `packaging/windows/try.ps1` runs it.
    #[test]
    fn the_script_holds_no_text_of_a_person() {
        let data = PathBuf::from("C:\\Users\\J\u{fc}rgen 100%\\AppData\\Local");
        let data = data.as_path();
        let app = data.join(r"Programs\Wrensmith\wrensmith.exe");
        let script = script_for(&app, data, Next::StartAgain, false).expect("a script");
        assert!(script.is_ascii() && !script.contains("rgen"), "{script}");
        assert!(script.contains(&format!(r#""%~dp0{PACKAGE}""#)), "{script}");
        assert!(
            script.contains(r#"cd /d "%SystemRoot%""#)
                && script.contains(r#""%SystemRoot%\System32\msiexec.exe" /i"#),
            "{script}"
        );
        for wrong in ["a&b", "a%b", "a\u{fc}"] {
            assert!(
                script_for(
                    &data.join(wrong).join("a.exe"),
                    data,
                    Next::StartAgain,
                    false
                )
                .is_err(),
                "{wrong}"
            );
        }
        let elsewhere = Path::new(r"D:\wrensmith.exe");
        assert!(script_for(elsewhere, data, Next::StartAgain, false).is_err());
        let end = script_for(&app, data, Next::End, false).expect("a script");
        assert!(!end.contains("wrensmith.exe"), "{end}");
        assert!(end.contains(" /passive "), "{end}");
        let asks = script_for(&app, data, Next::End, true).expect("a script");
        assert!(!asks.contains("/passive"), "{asks}");
    }

    #[expect(
        clippy::panic_in_result_fn,
        reason = "a test uses `?` for its setup and an assertion for its answer"
    )]
    #[test]
    fn only_other_terms_open_the_page() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let app = |name: &str, terms: Option<&str>| -> io::Result<PathBuf> {
            let licences = folder.path().join(name).join("licences");
            fs::create_dir_all(&licences)?;
            if let Some(terms) = terms {
                fs::write(licences.join("microsoft-runtime.txt"), terms)?;
            }
            Ok(licences.with_file_name("wrensmith.exe"))
        };
        let installed = app("installed", Some("one"))?;
        assert!(!has_new_terms(&installed, &app("same", Some("one"))?));
        assert!(has_new_terms(&installed, &app("other", Some("two"))?));
        assert!(!has_new_terms(&installed, &app("without", None)?));
        assert!(has_new_terms(
            &app("older", None)?,
            &app("new", Some("one"))?
        ));
        Ok(())
    }
}
