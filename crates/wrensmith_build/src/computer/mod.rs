// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Which tools and libraries a game needs, whether they are there, and how to get them (PRJ-3).
//!
//! It installs nothing and needs no network. [`parts`] says what counts on this system, and
//! [`check`] looks at one part, so the app can show each answer as it comes.
//!
//! - `help`: the official page or command for each part
//! - `linux`: the C compiler and the libraries on Linux
//! - `macos`: the command line tools of Apple
//! - `windows`: the build tools of Visual Studio

mod help;
mod linux;
mod macos;
mod windows;

use std::path::{Path, PathBuf};

use semver::Version;
use wrensmith_process::{FindError, Program, Programs, UserChoice};
use wrensmith_project::settings::ProgramPlace;
use wrensmith_project::{System, bevy};

use crate::ask::{Answer, Tools, knows_all};
pub use help::Help;

/// Something that building a game needs, or that the app works with.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Part {
    /// `rustc` and `cargo`.
    Rust,
    /// The command line tools of Apple, on macOS.
    AppleTools,
    /// The C++ build tools of Visual Studio and the SDK of Windows.
    VisualStudio,
    /// A C compiler, which also puts a program together, on Linux.
    CCompiler,
    /// The libraries that Bevy names for Linux.
    LinuxLibraries,
    /// Git. A game builds without it.
    Git,
}

impl Part {
    /// Says whether no game builds without this part.
    #[must_use]
    pub const fn is_needed(self) -> bool {
        !matches!(self, Self::Git)
    }
}

/// The oldest Git that the app was tried with.
///
/// Every system that we support has a newer one: 2.39.5 in the tools of Apple for macOS 15, and 2.43 in
/// Ubuntu 24.04. An older one was not tried. Git before 2.32 does not know
/// `GIT_CONFIG_GLOBAL`, so its settings could not be told apart from those of a test.
pub const OLDEST_GIT: Version = Version::new(2, 34, 0);

/// What the check found.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum State {
    /// It is there, with its version when it has one.
    Found(Option<String>),
    /// It is there and too old for the supported Bevy, or for this app when it is Git.
    TooOld {
        /// The version that is there.
        found: Version,
        /// The oldest version that works.
        needed: Version,
    },
    /// These are missing, by the name that a tool or a library has.
    Missing(Vec<String>),
    /// These were not found, and the app does not know all the folders of the person, for example because their
    /// shell was too slow. Most often they are missing. Show how to get them, and that they can be there.
    NotSeen(Vec<String>),
    /// The toolchain for Rust is one that does not use this part.
    NotUsed,
    /// The check gave no answer. It can be there or not.
    Unknown(WhyUnknown),
}

/// Why the check gave no answer.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum WhyUnknown {
    /// The tool is there, and the system does not start it, for this reason.
    DidNotStart(String),
    /// The app could not start it, with the reason when there is one, such as an app that was replaced while it
    /// runs. That says nothing about the tool.
    NotStarted(Option<String>),
    /// Another program knows whether it is there, such as `xcode-select`, and that one gave no answer. So it can be
    /// missing, and there is a way to get it.
    CannotTell {
        /// Whether the computer held up the start of that program.
        is_held_up: bool,
    },
    /// The user chose this file for the tool, and it is not there or does not start. Nothing else is
    /// started in its place.
    ChosenDoesNotStart(PathBuf),
    /// It is there, and the computer held up its start for too long. A computer that is very busy does that, or a
    /// guard against malware that looks at each program first. It can work at the next try.
    HeldUp,
    /// The tool started, and did not end in time.
    TookTooLong,
    /// The tool said something that this Wrensmith does not understand.
    StrangeAnswer,
    /// The tool ended with this error of its own.
    GaveAnError(String),
    /// The user has not agreed to the licence of Xcode yet, so it does not work.
    LicenceOfXcode,
    /// `rustup` is there, and no toolchain is chosen.
    NoToolchain,
    /// Nothing could tell whether these libraries are there.
    Libraries(Vec<String>),
}

/// One part with what the check found, and how to get it when it is not right.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Checked {
    /// The part.
    pub part: Part,
    /// What the check found.
    pub state: State,
    /// How to get it. This is empty when all is well.
    pub help: Vec<Help>,
}

/// Where the check looks. Tests give it other places.
#[derive(Clone, Debug)]
pub struct Places {
    /// The system.
    pub system: System,
    /// A folder of the app, in which the tools run. No settings of a project may lie above it.
    pub neutral: PathBuf,
    /// The value of the variable `ProgramFiles(x86)` on Windows.
    pub program_files: Option<PathBuf>,
    /// The files that say which Linux this is. The first one that is there counts.
    pub os_release: Vec<PathBuf>,
    /// The folder with the tools that macOS brings along.
    pub apple: PathBuf,
}

impl Places {
    /// Returns the places of this computer. `neutral` is a folder that the app has made for itself.
    #[must_use]
    pub fn usual(neutral: PathBuf) -> Self {
        Self {
            system: System::current(),
            neutral,
            program_files: std::env::var_os("ProgramFiles(x86)").map(PathBuf::from),
            // https://www.freedesktop.org/software/systemd/man/latest/os-release.html
            os_release: vec!["/etc/os-release".into(), "/usr/lib/os-release".into()],
            apple: "/usr/bin".into(),
        }
    }
}

/// Takes the places of Git and Cargo that the user chose. They count from the next start on.
///
/// Call it when the app opens [`Programs`], and each time that a choice changes, also one that could not be
/// saved. It waits for nothing. The places come from [`GIT`] and [`CARGO`] or from the user in the app, and never
/// from a project. Afterwards look at the parts again, because another Git can be too old, and ask again
/// where Git keeps its settings.
///
/// [`GIT`]: wrensmith_project::settings::GIT
/// [`CARGO`]: wrensmith_project::settings::CARGO
pub fn use_places(programs: &Programs, git: &ProgramPlace, cargo: &ProgramPlace) {
    for (name, place) in [("git", git), ("cargo", cargo)] {
        let place = match place {
            ProgramPlace::System => None,
            ProgramPlace::At(path) => Some(UserChoice::made_by_the_user(path.to_path())),
        };
        if let Err(error) = programs.choose(name, place) {
            // A place holds full paths only.
            tracing::warn!(%error, "the place of a program does not count");
        }
    }
}

/// Returns the parts that count on a system, in the order to show them.
#[must_use]
pub const fn parts(system: System) -> &'static [Part] {
    match system {
        System::Windows => &[Part::Rust, Part::VisualStudio, Part::Git],
        System::MacOs => &[Part::Rust, Part::AppleTools, Part::Git],
        System::Linux => &[Part::Rust, Part::CCompiler, Part::LinuxLibraries, Part::Git],
    }
}

/// Looks at one part. It starts small programs, so call it in a background task.
///
/// It gives up as soon as `goes_on` says no, and then returns nothing. It can wait for more than a minute when
/// the computer holds up each start, so say what it waits for, and let the person stop it.
///
/// Before a new check after the user installed something, call [`Programs::refresh`].
pub fn check(
    programs: &Programs,
    places: &Places,
    part: Part,
    goes_on: &dyn Fn() -> bool,
) -> Option<Checked> {
    let tools = Tools {
        programs,
        places,
        goes_on,
    };
    let state = match part {
        Part::Rust => rust(tools),
        Part::AppleTools => macos::tools(tools),
        Part::VisualStudio => windows::tools(tools),
        Part::CCompiler => linux::compiler(tools),
        Part::LinuxLibraries => linux::libraries(tools),
        Part::Git => git(tools),
    };
    let help = match state {
        State::Found(_) | State::NotUsed => Vec::new(),
        State::TooOld { .. } | State::Missing(_) | State::NotSeen(_) | State::Unknown(_) => {
            help::for_part(part, &state, places)
        }
    };
    // What a tool said before it was stopped can be anything.
    goes_on().then_some(Checked { part, state, help })
}

/// Turns an answer without a text to read into a state.
fn without_text(answer: &Answer, name: &str) -> State {
    match answer {
        Answer::NotFound => State::Missing(vec![name.to_owned()]),
        Answer::NotSeen => State::NotSeen(vec![name.to_owned()]),
        Answer::Refused(why) => State::Unknown(WhyUnknown::DidNotStart(why.clone())),
        Answer::NotStarted(why) => State::Unknown(WhyUnknown::NotStarted(Some(why.clone()))),
        Answer::ChosenDoesNotStart(place) => {
            State::Unknown(WhyUnknown::ChosenDoesNotStart(place.clone()))
        }
        Answer::HeldUp => State::Unknown(WhyUnknown::HeldUp),
        Answer::TookTooLong => State::Unknown(WhyUnknown::TookTooLong),
        Answer::Said { .. } => State::Unknown(WhyUnknown::StrangeAnswer),
    }
}

/// Says why nobody knows about a tool, when the program that knows it did not say so.
fn without_helper(answer: &Answer) -> WhyUnknown {
    match answer {
        Answer::NotStarted(why) => WhyUnknown::NotStarted(Some(why.clone())),
        other => WhyUnknown::CannotTell {
            is_held_up: matches!(other, Answer::HeldUp),
        },
    }
}

/// What `rustc` says about itself.
struct Compiler {
    version: Version,
    host: String,
}

fn compiler(tools: Tools<'_>) -> Result<Compiler, State> {
    let answer = tools.ask(Program::named("rustc"), &["-vV"]);
    let Answer::Said {
        ended,
        text,
        errors,
    } = &answer
    else {
        return Err(without_text(&answer, "rustc"));
    };
    let field = |name: &str| {
        let mut lines = text.lines();
        lines.find_map(|line| line.strip_prefix(name)?.strip_prefix(": "))
    };
    let version = field("release").and_then(|version| Version::parse(version.trim()).ok());
    match (version, field("host")) {
        (Some(version), Some(host)) if ended.went_well() => Ok(Compiler {
            version,
            host: host.trim().to_owned(),
        }),
        // NOTE: rustup 1.29 `src/errors.rs`; both mean that no toolchain can be used.
        _ if errors.contains("rustup could not choose a version")
            || errors.contains("is not installed") =>
        {
            Err(State::Unknown(WhyUnknown::NoToolchain))
        }
        _ if !ended.went_well() => Err(State::Unknown(gave_an_error(errors))),
        _ => Err(State::Unknown(WhyUnknown::StrangeAnswer)),
    }
}

/// Takes the first line in which a tool says what is wrong.
fn gave_an_error(errors: &str) -> WhyUnknown {
    /// More than this helps nobody on one line.
    const MOST: usize = 300;
    let mut lines = errors.lines();
    let error = lines.find_map(|line| line.trim().strip_prefix("error: "));
    error.map_or(WhyUnknown::StrangeAnswer, |error| {
        WhyUnknown::GaveAnError(error.chars().take(MOST).collect())
    })
}

fn rust(tools: Tools<'_>) -> State {
    let found = match compiler(tools) {
        Ok(compiler) => compiler.version,
        Err(state) => return state,
    };
    // A Linux can have them in two packages.
    let cargo = tools.ask(Program::named("cargo"), &["--version"]);
    if !is_named(&cargo, "cargo ") {
        return without_text(&cargo, "cargo");
    }
    // A test version comes before the finished one, and has all that Bevy needs.
    let finished = Version::new(found.major, found.minor, found.patch);
    if finished < bevy::RUST {
        State::TooOld {
            found,
            needed: bevy::RUST,
        }
    } else {
        State::Found(Some(found.to_string()))
    }
}

/// Returns what the check has to say when Git may not be started, because it was not found or because nobody knows.
///
/// macOS has a `git` that opens a window to install the tools of Apple when those are missing.
pub(crate) fn in_the_way_of_git(tools: Tools<'_>) -> Option<State> {
    let missing = || State::Missing(vec!["git".to_owned()]);
    let git = match tools.programs.find(&Program::named("git"), None) {
        Ok(git) => git,
        // Asking it says which file it is, and opens no window.
        Err(FindError::ChosenIsNoProgram(_)) => return None,
        Err(_) if !knows_all(tools.programs) => {
            return Some(State::NotSeen(vec!["git".to_owned()]));
        }
        Err(_) => return Some(missing()),
    };
    if tools.places.system != System::MacOs || git.path().parent() != Some(&tools.places.apple) {
        return None;
    }
    match macos::tools(tools) {
        State::Found(_) => None,
        // The tools can be there, and then Git is too.
        unknown @ State::Unknown(_) => Some(unknown),
        _ => Some(missing()),
    }
}

fn git(tools: Tools<'_>) -> State {
    if let Some(state) = in_the_way_of_git(tools) {
        return state;
    }
    let answer = tools.ask(Program::named("git"), &["--version"]);
    let state = if is_named(&answer, "git version ") {
        version_of(&answer, "git")
    } else {
        without_text(&answer, "git")
    };
    match &state {
        State::Found(Some(text)) => match whole_version(text) {
            Some(found) if found < OLDEST_GIT => State::TooOld {
                found,
                needed: OLDEST_GIT,
            },
            _ => state,
        },
        _ => state,
    }
}

/// Whether a program went well and began with these words, as the real one does.
///
/// A person can choose any file, and most programs have an answer to `--version`.
fn is_named(answer: &Answer, words: &str) -> bool {
    matches!(answer, Answer::Said { ended, text, .. } if ended.went_well() && text.starts_with(words))
}

/// Reads a version that can lack its last number, as in `2.55`.
fn whole_version(text: &str) -> Option<Version> {
    let mut numbers = text.split('.').map(|number| number.parse().ok());
    let mut next = || numbers.next().unwrap_or(Some(0));
    Some(Version::new(next()?, next()?, next()?))
}

/// Reads the version from the first line of an answer.
fn version_of(answer: &Answer, name: &str) -> State {
    match answer {
        Answer::Said { ended, text, .. } if ended.went_well() => {
            match text.lines().next().and_then(first_version) {
                Some(version) => State::Found(Some(version)),
                None => State::Unknown(WhyUnknown::StrangeAnswer),
            }
        }
        other => without_text(other, name),
    }
}

/// Finds the first number with a point in it, such as `17.0.0` in `Apple clang version 17.0.0`.
fn first_version(line: &str) -> Option<String> {
    line.split(|sign: char| !sign.is_ascii_digit() && sign != '.')
        .map(|part| part.trim_matches('.'))
        .find(|part| part.contains('.'))
        .map(ToOwned::to_owned)
}

/// Names a program that the system keeps at a fixed place.
fn of_the_system(path: &Path) -> Option<Program> {
    Program::of_the_system(path).ok()
}

#[cfg(test)]
mod tests {
    use super::{Part, Places, State, first_version, help, whole_version};

    /// Somebody whose shell never answers can really have no Rust. Without the help nobody tells them the way.
    #[test]
    fn a_tool_that_was_not_seen_has_the_help_of_a_missing_one() {
        let mut places = Places::usual("/nowhere".into());
        for system in [
            wrensmith_project::System::Windows,
            wrensmith_project::System::MacOs,
            wrensmith_project::System::Linux,
        ] {
            places.system = system;
            for part in super::parts(system) {
                let help = |state| help::for_part(*part, &state, &places);
                let names = || vec!["a tool".to_owned()];
                assert_ne!(help(State::NotSeen(names())), [], "{part:?}");
                assert_eq!(
                    help(State::NotSeen(names())),
                    help(State::Missing(names())),
                    "{part:?}"
                );
            }
        }
        assert_eq!(super::parts(places.system).last(), Some(&Part::Git));
    }

    #[test]
    fn a_short_version_is_a_version() {
        for (text, version) in [
            ("2.54.0", Some("2.54.0")),
            ("2.55", Some("2.55.0")),
            ("2.39.5.1", Some("2.39.5")),
            ("2..1", None),
        ] {
            let read = whole_version(text).map(|version| version.to_string());
            assert_eq!(read.as_deref(), version, "{text}");
        }
    }

    #[test]
    fn a_version_is_found_in_what_each_tool_says() {
        for (line, version) in [
            ("git version 2.54.0 (Apple Git-157)", Some("2.54.0")),
            ("git version 2.52.0.windows.1", Some("2.52.0")),
            (
                "Apple clang version 21.0.0 (clang-2100.1.1)",
                Some("21.0.0"),
            ),
            ("cc (Ubuntu 13.2.0-4ubuntu3) 13.2.0", Some("13.2.0")),
            ("Ubuntu clang version 18.1.3 (1ubuntu1)", Some("18.1.3")),
            ("nothing here.", None),
        ] {
            assert_eq!(first_version(line).as_deref(), version, "{line}");
        }
    }
}
