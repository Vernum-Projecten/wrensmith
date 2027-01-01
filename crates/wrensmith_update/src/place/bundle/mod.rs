// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unpacks the app of macOS and checks it.
//!
//! The package is an archive and no disk image. `hdiutil` leaves a helper behind that holds an open
//! image, a crash of the app ends that helper, and then macOS can open no image for minutes.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, BufReader};
use std::path::{Path, PathBuf};
use std::time::Duration;

use flate2::read::GzDecoder;
use semver::Version;
use tar::Archive;
use wrensmith_process::{Folder, Kept, Output, Program, Programs, Start, Word};
use wrensmith_project::{Foreign, flush_file, flush_folder};

use crate::problem::Cause;
use crate::{Problem, Setup};

/// A tool that takes longer than this hangs.
const LIMIT: Duration = Duration::from_mins(2);

/// The time that a tool gets to end after that.
const ENDING: Duration = Duration::from_secs(1);

/// More than any of these tools says.
const MOST: usize = 256 * 1024;

const CODESIGN: &str = "/usr/bin/codesign";
const PLUTIL: &str = "/usr/bin/plutil";

/// Unpacks the one app of a package into a new folder, and brings it to the disk.
pub(super) fn unpack(package: File, folder: &Path) -> Result<PathBuf, Problem> {
    let mut archive = Archive::new(GzDecoder::new(BufReader::new(package)));
    archive.set_preserve_permissions(true);
    archive.set_overwrite(false);
    fs::create_dir_all(folder).map_err(Problem::of_the_system)?;
    archive.unpack(folder).map_err(|error| match error.kind() {
        // The bytes themselves are wrong.
        io::ErrorKind::InvalidData
        | io::ErrorKind::InvalidInput
        | io::ErrorKind::UnexpectedEof
        | io::ErrorKind::Other => Problem::NotWhole(error.into()),
        _ => Problem::of_the_system(error),
    })?;
    flush(folder).map_err(Problem::of_the_system)?;
    let found = names_in(folder).map_err(Problem::of_the_system)?;
    match found.as_slice() {
        [app] if Path::new(app).extension().is_some_and(|end| end == "app") => Ok(folder.join(app)),
        _ => Err(Problem::NotWhole(
            "the package does not have one app".into(),
        )),
    }
}

/// Leaves out the files with `._`, in which macOS keeps attributes on a disk of FAT kind.
fn names_in(folder: &Path) -> io::Result<Vec<OsString>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(folder)? {
        let name = entry?.file_name();
        if !name.as_encoded_bytes().starts_with(b"._") {
            names.push(name);
        }
    }
    Ok(names)
}

fn flush(folder: &Path) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            flush(&entry.path())?;
        } else if !kind.is_symlink() {
            flush_file(&File::open(entry.path())?)?;
        }
    }
    flush_folder(folder);
    Ok(())
}

/// Checks the copy that will take the place of the app.
///
/// Its seal names every file with its hash. It has to be the version on offer. Apple has to vouch for our
/// team, or for the one that signed the installed app, and has to have looked at the app.
///
/// It is not checked again when it takes its place. No tool can start then, because the app has ended all
/// its programs. Until that moment only this user can open the folder around it.
pub(super) fn check(
    new: &Path,
    installed: &Path,
    version: &Version,
    setup: &Setup,
) -> Result<(), Problem> {
    let programs = &setup.programs;
    let mut words: Vec<Word> = ["--verify", "--deep", "--strict"].map(Word::fixed).into();
    words.push(path(new)?);
    run(programs, CODESIGN, words)?;

    let mut words: Vec<Word> = ["-extract", "CFBundleShortVersionString", "raw"]
        .map(Word::fixed)
        .into();
    words.push(path(&new.join("Contents/Info.plist"))?);
    let found = run(programs, PLUTIL, words)?.output;
    // Apple allows only three numbers there. The seal names the rest of a test version, and so does the app when it starts.
    let numbers = Version::new(version.major, version.minor, version.patch);
    if found.trim().parse::<Version>().ok() != Some(numbers) {
        let found = found.trim();
        return Err(Problem::NotTrusted(
            format!("the app in the package is version {found:?}, and not {version}").into(),
        ));
    }

    let ours = match setup.wanted_team() {
        Some(team) => team.to_owned(),
        None => match team(programs, installed)? {
            Some(team) => team,
            None => return Ok(()),
        },
    };
    setup.is_vouched_for(new, &ours)
}

impl Setup {
    /// Asks whether Apple vouches that this team made an app, and whether its notary looked at it.
    ///
    /// It is public so that a test release asks the same about its own signed app.
    ///
    /// # Errors
    ///
    /// [`Problem::NotTrusted`] when Apple does not, and another one when nobody knows.
    pub fn is_vouched_for(&self, app: &Path, team: &str) -> Result<(), Problem> {
        let words = vec![
            Word::fixed("--verify"),
            Word::fixed("--test-requirement"),
            Word::behind(REQUIREMENT, &quoted(team)?),
            path(app)?,
        ];
        run(&self.programs, CODESIGN, words).map_err(|problem| match problem {
            Problem::NotWhole(cause) => Problem::NotTrusted(cause),
            problem => problem,
        })?;
        Ok(())
    }
}

/// Asks for the ticket of Apple's notary and for a certificate of Apple with a team, which comes behind it.
///
/// <https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements>
const REQUIREMENT: &str = "=notarized and anchor apple generic and certificate leaf[subject.OU] = ";

/// Puts a team between quotes. Anything but letters and numbers could change what is asked.
fn quoted(team: &str) -> Result<Foreign<String>, Problem> {
    if team.is_empty() || !team.bytes().all(|letter| letter.is_ascii_alphanumeric()) {
        return Err(Problem::NotTrusted(
            "nobody knows which team signed the installed app".into(),
        ));
    }
    Ok(Foreign::from(format!("\"{team}\"")))
}

/// Returns the team that signed an app, or nothing for one without a certificate.
pub(super) fn team(programs: &Programs, app: &Path) -> Result<Option<String>, Problem> {
    let words = vec![Word::fixed("-dv"), path(app)?];
    team_in(&run(programs, CODESIGN, words)?.errors)
}

/// Reads the team in an answer. The path of the app comes first there and can hold any text, so the last such
/// line counts.
fn team_in(said: &str) -> Result<Option<String>, Problem> {
    let team = said
        .lines()
        .filter_map(|line| line.strip_prefix("TeamIdentifier="))
        .next_back()
        .ok_or_else(|| Problem::NotTrusted("nobody knows who signed the app".into()))?;
    Ok((team != "not set").then(|| team.to_owned()))
}

fn path(path: &Path) -> Result<Word, Problem> {
    Word::path(path).map_err(other)
}

fn other(error: impl Into<Cause>) -> Problem {
    Problem::Other(error.into())
}

struct Said {
    output: String,
    errors: String,
}

fn run(programs: &Programs, tool: &str, words: Vec<Word>) -> Result<Said, Problem> {
    let start = Start::new(
        Program::of_the_system(Path::new(tool)).map_err(other)?,
        Folder::elsewhere(Path::new("/")).map_err(other)?,
    )
    .arguments(words)
    .set("LC_ALL", Word::fixed("C"))
    .output(Output::Keep { bytes: MOST })
    .errors(Output::Keep { bytes: MOST });
    let mut running = programs.start(start).map_err(other)?;
    let Some(ended) = running.wait(LIMIT) else {
        if let Err(error) = running.end(ENDING) {
            tracing::warn!(%error, "{tool} does not end");
        }
        return Err(other(io::Error::new(
            io::ErrorKind::TimedOut,
            format!("{tool} does not answer"),
        )));
    };
    let text = |kept: Option<&Kept>| {
        kept.map_or_default(|kept| {
            let _ended: bool = kept.wait_for_the_end(ENDING);
            kept.take().text
        })
    };
    let said = Said {
        output: text(running.output()),
        errors: text(running.errors()),
    };
    if ended.went_well() {
        return Ok(said);
    }
    Err(Problem::NotWhole(
        format!("{tool} ended with {ended}: {}", said.errors.trim()).into(),
    ))
}

#[cfg(test)]
mod tests;
