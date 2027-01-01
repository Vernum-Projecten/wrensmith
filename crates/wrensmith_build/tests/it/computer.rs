// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The check of the computer, with scripts in place of the tools (PRJ-3).

use std::fs;

use wrensmith_build::computer::{
    Checked, Help, Part, Places, State, WhyUnknown, check, use_places,
};
use wrensmith_project::settings::{FullPath, ProgramPlace};
use wrensmith_project::{System, bevy};

use crate::support::{Answer, App};

const RUSTC: &str =
    "echo 'rustc 1.101.0'; echo 'host: x86_64-pc-windows-msvc'; echo 'release: 1.101.0'";

/// A computer that only has the tools that a test puts there.
struct Computer {
    app: App,
    places: Places,
}

impl Computer {
    fn new(system: System) -> std::io::Result<Self> {
        let mut app = App::new()?;
        fs::create_dir_all(app.path("tools"))?;
        app.set("PATH", app.path("tools"));
        let places = Places {
            system,
            neutral: app.path("home"),
            program_files: Some(app.path("Program Files")),
            os_release: vec![app.path("os-release")],
            apple: app.path("apple"),
        };
        Ok(Self { app, places })
    }

    fn tool(&self, name: &str, text: &str) -> std::io::Result<()> {
        self.app.script(name, text).map(drop)
    }

    fn check(&self, part: Part) -> Result<Checked, Box<dyn std::error::Error>> {
        check(&*self.app.open()?, &self.places, part, &|| true).ok_or("nothing".into())
    }

    fn state(&self, part: Part) -> Result<State, Box<dyn std::error::Error>> {
        Ok(self.check(part)?.state)
    }
}

fn missing(names: &[&str]) -> State {
    State::Missing(names.iter().map(|name| (*name).to_owned()).collect())
}

fn found(version: &str) -> State {
    State::Found(Some(version.to_owned()))
}

#[test]
fn rust_is_missing_old_or_ready() -> Answer {
    let computer = Computer::new(System::Linux)?;
    let checked = computer.check(Part::Rust)?;
    assert_eq!(checked.state, missing(&["rustc"]));
    assert!(matches!(
        checked.help.as_slice(),
        [Help::Command(_), Help::Page(_)]
    ));
    computer.tool("tools/rustc", RUSTC)?;
    assert_eq!(computer.state(Part::Rust)?, missing(&["cargo"]));
    computer.tool("tools/cargo", "echo 'cargo 1.101.0'")?;
    assert_eq!(computer.state(Part::Rust)?, found("1.101.0"));
    let test_version = RUSTC.replace("1.101.0", "1.102.0-nightly");
    computer.tool("tools/rustc", &test_version)?;
    assert_eq!(computer.state(Part::Rust)?, found("1.102.0-nightly"));
    computer.tool("tools/rustc", &RUSTC.replace("1.101.0", "1.80.1"))?;
    let checked = computer.check(Part::Rust)?;
    let old = State::TooOld {
        found: "1.80.1".parse()?,
        needed: bevy::RUST,
    };
    assert_eq!(checked.state, old);
    assert_eq!(
        checked.help.first(),
        Some(&Help::Command("rustup update stable"))
    );
    Ok(())
}

#[test]
fn what_cannot_be_checked_is_unknown() -> Answer {
    let computer = Computer::new(System::Linux)?;
    computer.tool("tools/cargo", "")?;
    for (says, why) in [
        ("echo hello", WhyUnknown::StrangeAnswer),
        (
            "echo 'error: could not create home directory' >&2; exit 1",
            WhyUnknown::GaveAnError("could not create home directory".to_owned()),
        ),
        (
            "echo 'error: rustup could not choose a version of rustc to run' >&2; exit 1",
            WhyUnknown::NoToolchain,
        ),
        (
            // `rustup` was told not to download the missing one.
            "[ \"$RUSTUP_AUTO_INSTALL\" = 0 ] && echo \"error: toolchain 'x' is not installed\" >&2; exit 1",
            WhyUnknown::NoToolchain,
        ),
    ] {
        computer.tool("tools/rustc", says)?;
        let checked = computer.check(Part::Rust)?;
        assert_eq!(checked.state, State::Unknown(why), "{says}");
        assert_ne!(checked.help, []);
    }
    Ok(())
}

/// A person can choose any file, and many programs say a version.
#[test]
fn a_version_of_another_program_is_no_answer() -> Answer {
    let computer = Computer::new(System::Linux)?;
    computer.tool("tools/rustc", RUSTC)?;
    for says in ["echo hello", "echo 'Python 3.14.0'", "echo 'rustc 1.101.0'"] {
        computer.tool("tools/cargo", says)?;
        computer.tool("tools/git", says)?;
        for part in [Part::Rust, Part::Git] {
            let strange = State::Unknown(WhyUnknown::StrangeAnswer);
            assert_eq!(computer.state(part)?, strange, "{part:?}: {says}");
        }
    }
    Ok(())
}

fn at(app: &App, name: &str) -> Result<ProgramPlace, Box<dyn std::error::Error>> {
    let path = FullPath::new(&app.path(name)).ok_or("no full path")?;
    Ok(ProgramPlace::At(path))
}

#[test]
fn a_program_that_the_user_chose_is_the_only_one_that_counts() -> Answer {
    let computer = Computer::new(System::Linux)?;
    computer.tool("tools/git", "echo 'git version 2.54.0'")?;
    computer.tool("tools/cargo", "echo 'cargo 1.101.0'")?;
    computer.tool("tools/rustc", RUSTC)?;
    computer.tool("mine/git", "echo 'git version 2.60.0'")?;
    computer.tool("mine/cargo", "echo 'cargo 1.102.0'")?;
    computer.tool("mine/rustc", &RUSTC.replace("1.101.0", "1.102.0"))?;
    let programs = computer.app.open()?;
    let state = |part| {
        let checked = check(&programs, &computer.places, part, &|| true);
        checked.expect("nobody stops it").state
    };
    assert_eq!(state(Part::Git), found("2.54.0"));
    use_places(
        &programs,
        &at(&computer.app, "mine/git")?,
        &at(&computer.app, "mine/cargo")?,
    );
    assert_eq!(state(Part::Git), found("2.60.0"));
    assert_eq!(state(Part::Rust), found("1.102.0"));

    // One is not there, and the system does not start the other.
    let broken = computer.app.path("broken/cargo");
    computer.tool("broken/cargo", "")?;
    fs::write(&broken, "#!/no/such/shell\n")?;
    use_places(
        &programs,
        &at(&computer.app, "gone/git")?,
        &at(&computer.app, "broken/cargo")?,
    );
    let gone = |place| State::Unknown(WhyUnknown::ChosenDoesNotStart(place));
    assert_eq!(state(Part::Git), gone(computer.app.path("gone/git")));
    assert_eq!(state(Part::Rust), gone(broken));

    use_places(&programs, &ProgramPlace::System, &ProgramPlace::System);
    assert_eq!(state(Part::Git), found("2.54.0"));
    assert_eq!(state(Part::Rust), found("1.101.0"));
    Ok(())
}

/// A person can stop a look, and then waits for no tool any more.
#[cfg(unix)]
#[test]
fn a_look_that_is_stopped_ends_at_once_and_has_no_answer() -> Answer {
    use std::time::{Duration, Instant};
    let computer = Computer::new(System::Linux)?;
    computer.tool("tools/pkg-config", "exec /bin/sleep 100")?;
    let programs = computer.app.open()?;
    let begun = Instant::now();
    let goes_on = || begun.elapsed() < Duration::from_secs(1);
    let checked = check(&programs, &computer.places, Part::LinuxLibraries, &goes_on);
    assert_eq!(checked, None);
    assert!(
        begun.elapsed() < Duration::from_secs(10),
        "{:?}",
        begun.elapsed()
    );
    Ok(())
}

/// Such a person can really have none of them, so the way to get each stays in sight.
#[cfg(unix)]
#[test]
fn a_slow_shell_hides_no_help() -> Answer {
    let mut computer = Computer::new(System::Linux)?;
    let programs = computer.app.open_with_a_slow_shell()?;
    for part in [Part::Rust, Part::CCompiler, Part::Git] {
        let checked = check(&programs, &computer.places, part, &|| true).ok_or("nothing")?;
        match &checked.state {
            State::NotSeen(_) => assert_ne!(checked.help, [], "{checked:?}"),
            // The app looks in the usual folders too, and this computer has it there.
            State::Found(_) | State::TooOld { .. } => {}
            _ => return Err(format!("{checked:?}").into()),
        }
    }
    Ok(())
}

/// Every tool of macOS opens a window for installing when the tools of Apple are missing.
#[test]
fn nothing_of_apple_starts_when_its_tools_are_missing() -> Answer {
    let mut computer = Computer::new(System::MacOs)?;
    let trap = format!("touch '{}'", computer.app.path("window").display());
    for tool in ["apple/git", "apple/xcrun", "apple/clang"] {
        computer.tool(tool, &trap)?;
    }
    computer.app.set("PATH", computer.app.path("apple"));
    computer.tool(
        "apple/xcode-select",
        "echo 'no developer tools' >&2; exit 2",
    )?;
    assert_eq!(computer.state(Part::AppleTools)?, missing(&["clang"]));
    assert_eq!(computer.state(Part::Git)?, missing(&["git"]));
    // Someone deleted Xcode, and its folder is still chosen.
    computer.tool("apple/xcode-select", "echo /no/such/folder")?;
    assert_eq!(computer.state(Part::AppleTools)?, missing(&["clang"]));
    assert_eq!(computer.state(Part::Git)?, missing(&["git"]));
    assert!(!computer.app.path("window").exists());

    computer.tool("apple/xcode-select", "echo /")?;
    computer.tool("apple/xcrun", "echo 'Apple clang version 21.0.0 (clang-1)'")?;
    computer.tool("apple/git", "echo 'git version 2.54.0 (Apple Git-157)'")?;
    assert_eq!(computer.state(Part::AppleTools)?, found("21.0.0"));
    assert_eq!(computer.state(Part::Git)?, found("2.54.0"));
    computer.tool("apple/xcrun", "exit 69")?;
    let checked = computer.check(Part::AppleTools)?;
    assert_eq!(checked.state, State::Unknown(WhyUnknown::LicenceOfXcode));
    Ok(())
}

/// Every Mac has `xcode-select` and a `git` of Apple, also one without the tools. So a start that hangs says
/// nothing about those, and the way to get them stays in sight.
#[cfg(unix)]
#[test]
fn a_full_mac_does_not_say_that_the_tools_of_apple_are_here() -> Answer {
    let mut computer = Computer::new(System::MacOs)?;
    for tool in [
        "apple/xcode-select",
        "apple/git",
        "apple/xcrun",
        "tools/rustc",
    ] {
        computer.tool(tool, "exit 2")?;
    }
    let paths = [computer.app.path("apple"), computer.app.path("tools")];
    computer.app.set("PATH", std::env::join_paths(paths)?);
    let programs = computer.app.open_on_a_full_computer()?;
    for part in [Part::AppleTools, Part::Git] {
        let checked = check(&programs, &computer.places, part, &|| true).ok_or("nothing")?;
        let why = WhyUnknown::CannotTell { is_held_up: true };
        assert_eq!(checked.state, State::Unknown(why), "{part:?}");
        assert_ne!(checked.help, [], "{part:?}");
    }
    // This one was found by its own name.
    let rust = check(&programs, &computer.places, Part::Rust, &|| true).ok_or("nothing")?;
    assert_eq!(rust.state, State::Unknown(WhyUnknown::HeldUp));
    assert_eq!(rust.help, []);
    Ok(())
}

/// Only the system can say that a tool does not start. An app that is gone says nothing about the tool.
#[cfg(unix)]
#[test]
fn a_tool_is_only_called_broken_when_the_system_refuses_it() -> Answer {
    let computer = Computer::new(System::Linux)?;
    computer.tool("tools/cc", "")?;
    fs::write(computer.app.path("tools/cc"), "#!/no/such/shell\n")?;
    let state = computer.state(Part::CCompiler)?;
    let State::Unknown(WhyUnknown::DidNotStart(why)) = &state else {
        panic!("{state:?}");
    };
    assert!(why.contains("No such file"), "{why}");

    let programs = computer.app.open_without_the_app()?;
    let checked = check(&programs, &computer.places, Part::CCompiler, &|| true).ok_or("nothing")?;
    assert!(
        matches!(
            checked.state,
            State::Unknown(WhyUnknown::NotStarted(Some(_)))
        ),
        "{checked:?}"
    );
    Ok(())
}

/// A Git of the user's own does not need the tools of Apple.
#[test]
fn another_git_on_macos_works_without_the_tools_of_apple() -> Answer {
    let computer = Computer::new(System::MacOs)?;
    computer.tool("tools/git", "echo 'git version 2.55.1'")?;
    assert_eq!(computer.state(Part::Git)?, found("2.55.1"));
    Ok(())
}

#[test]
fn the_libraries_of_linux_are_named_with_the_command_to_get_them() -> Answer {
    let computer = Computer::new(System::Linux)?;
    computer.app.write("os-release", "ID=fedora\n")?;
    let checked = computer.check(Part::LinuxLibraries)?;
    assert_eq!(checked.state, missing(&["pkg-config"]));
    assert!(matches!(
        checked.help.as_slice(),
        [Help::Command(command), Help::Page(_)] if command.starts_with("sudo dnf install ")
    ));
    computer.tool(
        "tools/pkg-config",
        "[ \"$2\" != alsa ] && [ \"$2\" != libudev ]",
    )?;
    computer.tool("tools/ldconfig", "echo 'libxkbcommon-x11.so.0 => /lib/x'")?;
    let state = computer.state(Part::LinuxLibraries)?;
    assert_eq!(state, missing(&["alsa", "libudev"]));
    computer.tool("tools/pkg-config", "true")?;
    assert_eq!(computer.state(Part::LinuxLibraries)?, State::Found(None));
    computer.tool("tools/ldconfig", "echo nothing")?;
    let state = computer.state(Part::LinuxLibraries)?;
    assert_eq!(state, missing(&["libxkbcommon-x11.so.0"]));
    assert_eq!(computer.state(Part::CCompiler)?, missing(&["cc"]));
    computer.tool("tools/cc", "echo 'cc (Ubuntu 13.2.0-4ubuntu3) 13.2.0'")?;
    assert_eq!(computer.state(Part::CCompiler)?, found("13.2.0"));
    Ok(())
}

#[test]
fn visual_studio_and_the_sdk_are_found() -> Answer {
    let computer = Computer::new(System::Windows)?;
    computer.tool("tools/rustc", RUSTC)?;
    let nothing = missing(&["msvc", "windows-sdk"]);
    assert_eq!(computer.state(Part::VisualStudio)?, nothing);
    let vswhere = "Program Files/Microsoft Visual Studio/Installer/vswhere.exe";
    // It is there, and says nothing when no Visual Studio has the build tools.
    computer.tool(vswhere, "true")?;
    assert_eq!(computer.state(Part::VisualStudio)?, nothing);
    let asks = "case \"$*\" in *VC.Tools.x86.x64*) echo 17.14.36310.24;; esac";
    computer.tool(vswhere, asks)?;
    let state = computer.state(Part::VisualStudio)?;
    assert_eq!(state, missing(&["windows-sdk"]));
    let library = "Program Files/Windows Kits/10/Lib/10.0.26100.0/um/x64/kernel32.lib";
    computer.app.write(library, "")?;
    assert_eq!(computer.state(Part::VisualStudio)?, found("17.14.36310.24"));
    computer.tool("tools/rustc", &RUSTC.replace("x86_64", "aarch64"))?;
    assert_eq!(computer.state(Part::VisualStudio)?, nothing);
    computer.tool("tools/rustc", &RUSTC.replace("msvc", "gnu"))?;
    assert_eq!(computer.state(Part::VisualStudio)?, State::NotUsed);
    Ok(())
}
