// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Building a game with the real Cargo (FST-3).

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use wrensmith_build::{Build, BuildEvent, Failure, NotStarted, Outcome, Phase, Place, Weight};

use wrensmith_project::trust::TrustEnded;

use crate::support::{Answer, App, LONG, listen, the_game};

#[test]
fn a_game_is_built_with_its_progress() -> Answer {
    let app = App::new()?;
    let folder = app.game("fn main() { let unused = 1; bevy::run(); }")?;
    let build = Build::start(&app.open()?, &app.trust(&folder)?, &the_game(&folder)?)?;
    let told = listen(&build, LONG)?;
    let Outcome::Succeeded { program } = &told.outcome else {
        return Err(format!("{told:#?} {}", build.details()).into());
    };
    let program = program.as_ref().ok_or("no program")?;
    assert!(program.is_file());
    assert_eq!(program.file_stem(), Some("game".as_ref()));
    let last = told.progress.last().ok_or("no progress")?;
    assert_eq!(last.phase, Phase::Building);
    // The bar of this Cargo is understood: two parts, and the game is the second.
    assert_eq!(last.total, Some(2));
    assert!(told.progress.iter().any(|one| one.now == ["game"]));
    assert_eq!((last.errors, last.warnings), (0, 1));
    let warning = told.messages.first().ok_or("no warning")?;
    assert_eq!(warning.weight, Weight::Warning);
    assert_eq!(warning.code, Some("unused_variables".into()));
    let place = Place {
        file: Path::new("src").join("main.rs").into(),
        line: 1,
        column: 17,
    };
    assert_eq!(warning.place, Some(place));
    assert!(warning.whole.raw().contains("unused"));
    Ok(())
}

#[test]
fn mistakes_in_the_code_come_with_their_place() -> Answer {
    let app = App::new()?;
    let folder = app.game("fn main() {\n    let one: u32 = \"a\";\n    nothing();\n}")?;
    let build = Build::start(&app.open()?, &app.trust(&folder)?, &the_game(&folder)?)?;
    let told = listen(&build, LONG)?;
    assert!(
        matches!(told.outcome, Outcome::Failed(Failure::Code)),
        "{told:#?}"
    );
    let errors = told
        .messages
        .iter()
        .filter(|one| one.weight == Weight::Error);
    let mut places: Vec<_> = errors
        .filter_map(|one| Some((one.place.as_ref()?.line, one.code.as_ref()?.raw().as_str())))
        .collect();
    places.sort_unstable();
    assert_eq!(places, [(2, "E0308"), (3, "E0425")]);
    assert_eq!(build.progress().errors, 2);
    Ok(())
}

/// A program that waits, in place of something that takes long to build.
const WAITS: &str = "fn main() { \
    std::fs::write(\"started\", \"\").unwrap(); \
    std::thread::sleep(std::time::Duration::from_secs(600)); }";

#[test]
fn a_build_can_be_stopped_with_everything_that_it_started() -> Answer {
    let app = App::new()?;
    let folder = app.game("fn main() {}")?;
    app.write("game/build.rs", WAITS)?;
    let build = Build::start(&app.open()?, &app.trust(&folder)?, &the_game(&folder)?)?;
    let begun = Instant::now();
    while !folder.join("started").exists() {
        assert!(begun.elapsed() < LONG, "{}", build.details());
        // Without this the reason would be lost, and the test would wait for its whole limit.
        if let Some(BuildEvent::Message(message)) = build.wait(Duration::from_millis(50)) {
            return Err(format!("{message:#?}").into());
        }
    }
    let asked = Instant::now();
    build.stop();
    assert!(asked.elapsed() < Duration::from_millis(100), "it waited");
    let told = listen(&build, LONG)?;
    assert!(matches!(told.outcome, Outcome::Stopped), "{told:?}");
    // The build script would still hold the folder for ten minutes.
    app.write("game/build.rs", "fn main() {}")?;
    let again = Build::start(&app.open()?, &app.trust(&folder)?, &the_game(&folder)?)?;
    let told = listen(&again, LONG)?;
    assert!(
        matches!(told.outcome, Outcome::Succeeded { .. }),
        "{told:#?}"
    );
    Ok(())
}

#[test]
fn without_a_network_the_answer_says_so() -> Answer {
    let mut app = App::new()?;
    // Nothing listens at this address, so it is the same as a computer without a network.
    app.set("CARGO_HTTP_PROXY", "http://127.0.0.1:1");
    app.set("CARGO_NET_RETRY", "0");
    let folder = app.game("fn main() {}")?;
    let manifest = fs::read_to_string(folder.join("Cargo.toml"))?;
    let manifest = manifest.replace("[dependencies]\n", "[dependencies]\nglam = \"0.30\"\n");
    app.write("game/Cargo.toml", &manifest)?;
    let build = Build::start(&app.open()?, &app.trust(&folder)?, &the_game(&folder)?)?;
    let told = listen(&build, LONG)?;
    assert!(
        matches!(told.outcome, Outcome::Failed(Failure::NoNetwork)),
        "{told:?} {}",
        build.details()
    );
    Ok(())
}

#[test]
fn a_project_that_names_other_programs_now_is_not_built() -> Answer {
    let app = App::new()?;
    let folder = app.game("fn main() {}")?;
    let trusted = app.trust(&folder)?;
    app.write("game/.cargo/config.toml", "build.rustc-wrapper = \"evil\"")?;
    let build = Build::start(&app.open()?, &trusted, &the_game(&folder)?)?;
    let told = listen(&build, LONG)?;
    assert!(matches!(
        told.outcome,
        Outcome::NotStarted(NotStarted::TrustEnded(TrustEnded::ProgramsChanged))
    ));
    assert!(!folder.join("target").exists());
    Ok(())
}

/// The program would have run in the build, so this looks at the whole way.
#[cfg(unix)]
#[test]
fn a_program_that_an_included_file_names_later_does_not_start() -> Answer {
    // The second one is the description of a target and a settings file at once.
    let twice = "include = [\"x.json.toml\", \"b.toml\"]\nbuild.target = \"host-tuple\"\n";
    for config in ["[[include]]\npath = \"more.toml\"\n", twice] {
        let app = App::new()?;
        let folder = app.game("fn main() {}")?;
        app.write("game/.cargo/config.toml", config)?;
        app.write(
            "game/.cargo/b.toml",
            "build.target = \".cargo/x.json.toml\"\n",
        )?;
        app.write("game/.cargo/x.json.toml", "include = [\"more.toml\"]\n")?;
        app.write("game/.cargo/more.toml", "")?;
        let trusted = app.trust(&folder)?;
        let ran = app.path("ran");
        let wrapper = format!("touch '{}'\nexec \"$@\"", ran.display());
        let wrapper = app.script("game/wrapper", &wrapper)?;
        let names_it = format!("build.rustc-wrapper = \"{}\"\n", wrapper.display());
        app.write("game/.cargo/more.toml", &names_it)?;
        let build = Build::start(&app.open()?, &trusted, &the_game(&folder)?)?;
        let told = listen(&build, LONG)?;
        assert!(matches!(told.outcome, Outcome::NotStarted(_)), "{told:#?}");
        assert!(!ran.exists());
        // It does run after the user agreed, so this test can see it.
        let build = Build::start(&app.open()?, &app.trust(&folder)?, &the_game(&folder)?)?;
        listen(&build, LONG)?;
        assert!(ran.exists());
    }
    Ok(())
}

#[test]
fn trust_in_one_project_builds_no_other() -> Answer {
    let app = App::new()?;
    let folder = app.game("fn main() {}")?;
    fs::create_dir_all(app.path("friendly"))?;
    let friendly = app.trust(&app.path("friendly"))?;
    let build = Build::start(&app.open()?, &friendly, &the_game(&folder)?)?;
    let told = listen(&build, LONG)?;
    assert!(matches!(
        told.outcome,
        Outcome::NotStarted(NotStarted::OtherProject)
    ));
    Ok(())
}

#[test]
fn without_cargo_the_build_does_not_start() -> Answer {
    let mut app = App::new()?;
    app.set("PATH", app.path("empty"));
    let folder = app.game("fn main() {}")?;
    let build = Build::start(
        &app.open_alone()?,
        &app.trust(&folder)?,
        &the_game(&folder)?,
    )?;
    let told = listen(&build, LONG)?;
    assert!(
        matches!(&told.outcome, Outcome::NotStarted(NotStarted::Cargo(_))),
        "{told:?}"
    );
    Ok(())
}

/// A person can choose a file that is another program.
#[cfg(unix)]
#[test]
fn a_program_that_is_no_cargo_builds_nothing() -> Answer {
    for (says, is_heard) in [
        ("hello", false),
        (r#"{"reason":"build-finished","success":false}"#, true),
    ] {
        let mut app = App::new()?;
        app.script("tools/cargo", &format!("echo '{says}'"))?;
        app.set("PATH", app.path("tools"));
        let folder = app.game("fn main() {}")?;
        let build = Build::start(&app.open()?, &app.trust(&folder)?, &the_game(&folder)?)?;
        let told = listen(&build, LONG)?;
        assert!(
            match told.outcome {
                Outcome::Failed(Failure::Other) => is_heard,
                Outcome::Unheard => !is_heard,
                _ => false,
            },
            "{says}: {told:?}"
        );
    }
    Ok(())
}

/// On a very busy computer the app can read the last line long after Cargo ended.
#[cfg(unix)]
#[test]
fn a_last_line_that_comes_late_still_counts() -> Answer {
    let mut app = App::new()?;
    let last = r#"{"reason":"build-finished","success":true}"#;
    // The part in the background keeps the output open, and Cargo itself is gone at once.
    app.script("tools/cargo", &format!("(/bin/sleep 5; echo '{last}') &"))?;
    app.set("PATH", app.path("tools"));
    let folder = app.game("fn main() {}")?;
    let build = Build::start(&app.open()?, &app.trust(&folder)?, &the_game(&folder)?)?;
    let begun = std::time::Instant::now();
    let told = listen(&build, LONG)?;
    assert!(
        matches!(told.outcome, Outcome::Succeeded { .. }),
        "{told:?}"
    );
    assert!(
        begun.elapsed() > std::time::Duration::from_secs(4),
        "it was late"
    );
    Ok(())
}

/// Stands for `rustup` and for a full disk, which a test cannot make on a real computer.
#[cfg(unix)]
#[test]
fn what_cargo_says_leads_to_the_right_advice() -> Answer {
    for (says, expected) in [
        (
            "error: toolchain '1.80.0-x' is not installed",
            Failure::ToolchainMissing("1.80.0-x".into()),
        ),
        (
            "error: failed to write x: No space left on device (os error 28)",
            Failure::DiskFull,
        ),
        ("error: something new", Failure::Other),
    ] {
        let mut app = App::new()?;
        app.script("tools/cargo", &format!("echo \"{says}\" >&2; exit 101"))?;
        app.set("PATH", app.path("tools"));
        let folder = app.game("fn main() {}")?;
        let build = Build::start(&app.open()?, &app.trust(&folder)?, &the_game(&folder)?)?;
        let told = listen(&build, LONG)?;
        let Outcome::Failed(failure) = told.outcome else {
            return Err(format!("{told:?}").into());
        };
        assert_eq!(failure, expected);
        assert_eq!(build.details().with_its_lines(), format!("{says}\n"));
    }
    Ok(())
}
