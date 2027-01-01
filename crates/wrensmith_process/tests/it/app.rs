// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The app helps itself: it is its own guard, and on macOS and Linux it becomes each program.

use wrensmith_process::StartError;

use crate::support::{Answer, App};

/// Its `main` does not begin with `stand_when_asked`, as the one of this test program.
#[expect(
    clippy::disallowed_types,
    reason = "a test starts itself a second time"
)]
#[test]
fn an_app_that_forgot_to_help_itself_does_not_start_for_ever() -> Answer {
    for asked in ["--wrensmith-becomes-program", "--wrensmith-guards-programs"] {
        let output = std::process::Command::new(std::env::current_exe()?)
            .args(["--exact", "app::forgets", "--ignored", "--", asked])
            .output()?;
        let said = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && said.contains("1 passed"),
            "{said}"
        );
    }
    Ok(())
}

#[test]
#[ignore = "the other test starts it"]
fn forgets() -> Answer {
    assert!(matches!(App::new()?.open(), Err(StartError::NotAsked)));
    Ok(())
}

#[cfg(unix)]
mod on_unix {
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use wrensmith_process::{Ended, Programs, StartError};

    use crate::support::{Answer, App, HELPER, LONG, all_said};

    /// Plays a guard that does nothing, and ends with the test.
    const WAITS_FOR_THE_APP: &str = "while kill -0 $PPID; do sleep 1; done 2>/dev/null";

    /// Opens an app whose file is a copy that a test may move and change.
    fn with_a_file(app: &App) -> Result<(PathBuf, Programs), Box<dyn std::error::Error>> {
        let file = app.path("Wrensmith");
        std::fs::copy(HELPER, &file)?;
        let programs = open(app, &file)?;
        Ok((file, programs))
    }

    fn open(app: &App, file: &Path) -> Result<Programs, StartError> {
        let mut setup = app.setup();
        setup.app = file.into();
        Programs::open(setup)
    }

    fn starts(app: &App, programs: &Programs) -> Result<bool, Box<dyn std::error::Error>> {
        match programs.start(app.start("/usr/bin/true")?) {
            Ok(running) => Ok(running.wait(LONG) == Some(Ended::Code(0))),
            Err(StartError::AppMoved) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    /// macOS takes such variables away from an app that is signed for others.
    #[cfg(target_os = "macos")]
    #[test]
    #[expect(
        clippy::disallowed_types,
        reason = "this plays the one who signs the app"
    )]
    fn a_signed_app_passes_on_every_variable() -> Answer {
        let app = App::new()?;
        let file = app.path("Wrensmith");
        std::fs::copy(HELPER, &file)?;
        let signed = std::process::Command::new("/usr/bin/codesign")
            .args(["--force", "--sign", "-", "--options", "runtime"])
            .arg(&file)
            .output()?;
        assert!(signed.status.success(), "{signed:?}");
        let programs = open(&app, &file)?;
        let start = app
            .start(HELPER)?
            .argument(wrensmith_process::Word::fixed("environment"))
            .set(
                "DYLD_FALLBACK_LIBRARY_PATH",
                wrensmith_process::Word::fixed("/no/such/folder"),
            );
        let said = all_said(&programs.start(start)?);
        assert!(
            said.contains("DYLD_FALLBACK_LIBRARY_PATH=/no/such/folder\0"),
            "{said}"
        );
        Ok(())
    }

    /// The parts of macOS that the app loads add a variable to it.
    #[test]
    fn a_program_gets_no_variable_of_the_app_itself() -> Answer {
        let app = App::new()?;
        let programs = app.open()?;
        let said = all_said(&programs.start(app.start("/usr/bin/env")?)?);
        assert!(said.contains("PATH=/from/the/shell:"), "{said}");
        for name in ["__CF_USER_TEXT_ENCODING", "CARGO_PKG_NAME", "NEXTEST"] {
            assert!(!said.contains(name), "{said}");
        }
        Ok(())
    }

    /// Linux can still start the file that is gone, because the app has it open.
    #[test]
    fn an_app_that_is_moved_still_starts_programs_and_one_that_is_gone_says_so() -> Answer {
        let app = App::new()?;
        let (file, programs) = with_a_file(&app)?;
        assert!(starts(&app, &programs)?);
        let there = app.path("Applications/Wrensmith");
        std::fs::create_dir_all(app.path("Applications"))?;
        std::fs::rename(&file, &there)?;
        assert!(starts(&app, &programs)?);
        std::fs::remove_file(&there)?;
        assert_eq!(starts(&app, &programs)?, !cfg!(target_os = "macos"));
        Ok(())
    }

    /// An update puts another version in the place of the app that runs.
    #[test]
    fn a_newer_version_in_the_place_of_the_app_helps_or_says_so() -> Answer {
        let app = App::new()?;
        let (file, programs) = with_a_file(&app)?;
        let new = app.path("new");
        std::fs::copy(HELPER, &new)?;
        std::fs::rename(&new, &file)?;
        assert!(starts(&app, &programs)?);
        // One that no longer knows this form, and something else with the same name.
        for text in ["printf V >&4", "exit 0", "exec 3>&- 4>&-; exec sleep 1000"] {
            let new = app.program("new", text)?;
            std::fs::rename(&new, &file)?;
            assert!(!starts(&app, &programs)?, "{text}");
        }
        Ok(())
    }

    /// It keeps the answer open, so only a limit on the wait helps.
    #[test]
    fn an_app_that_hangs_does_not_hold_up_the_start_for_ever() -> Answer {
        let app = App::new()?;
        let mut setup = app.setup();
        // Only the start hangs. A guard that hangs would stay behind after the test.
        let hangs = "[ \"$1\" = --wrensmith-becomes-program ] && exec sleep 1000";
        setup.app = app.program("Wrensmith", &format!("{hangs}\n{WAITS_FOR_THE_APP}"))?;
        setup.start_limit = Duration::from_secs(1);
        let programs = Programs::open(setup)?;
        let started = programs.start(app.start("/usr/bin/true")?);
        assert!(
            matches!(&started, Err(StartError::NoAnswer(program)) if program.ends_with("true")),
            "{started:?}"
        );
        Ok(())
    }

    /// A guard against malware can look at the app for long, also right after a start in vain.
    #[test]
    fn a_slow_start_after_one_in_vain_gets_all_the_time() -> Answer {
        let app = App::new()?;
        let hangs = app.path("hangs").display().to_string();
        let mut setup = app.setup();
        setup.app = app.guard("Wrensmith", WAITS_FOR_THE_APP)?;
        // The guard can still begin when the file is there, and one that hangs would stay behind after the test.
        let is_a_start = "[ \"$1\" = --wrensmith-becomes-program ]";
        let text = std::fs::read_to_string(&setup.app)?;
        std::fs::write(
            &setup.app,
            text.replacen(
                '\n',
                &format!("\n{is_a_start} && [ -f '{hangs}' ] && exec sleep 1000\nsleep 3\n"),
                1,
            ),
        )?;
        setup.asks_the_system = false;
        setup.start_limit = Duration::from_secs(15);
        let programs = Programs::open(setup)?;
        std::fs::write(&hangs, "")?;
        let started = programs.start(app.start("/usr/bin/true")?);
        assert!(
            matches!(started, Err(StartError::NoAnswer(_))),
            "{started:?}"
        );
        std::fs::remove_file(&hangs)?;
        assert!(starts(&app, &programs)?);
        Ok(())
    }

    /// The new process answers with the number of a full computer, and says nothing about the program with it.
    #[test]
    fn a_full_computer_is_a_reason_to_try_again() -> Answer {
        let app = App::new()?;
        let no_process = if cfg!(target_os = "macos") { 35 } else { 11 };
        for number in [no_process, 12, 23, 24, 26] {
            let says = format!(
                "printf H >&4; cat <&3 >/dev/null; printf 'R\\{number:03o}\\000\\000\\000' >&4"
            );
            let file = app.program("full", &says)?;
            let started = open(&app, &file)?.start(app.start("/usr/bin/true")?);
            assert!(
                matches!(started, Err(StartError::NoAnswer(_))),
                "{number}: {started:?}"
            );
        }
        Ok(())
    }

    /// Nobody has to wait for the limit.
    #[test]
    fn a_start_that_hangs_can_be_stopped() -> Answer {
        let app = App::new()?;
        let mut setup = app.setup();
        setup.app = app.guard("Wrensmith", WAITS_FOR_THE_APP)?;
        setup.asks_the_system = false;
        let programs = Programs::open(setup)?;
        let ran = app.path("ran");
        let slow = app.program(
            "slow",
            &format!("echo $$ > '{}'; exec sleep 60", ran.display()),
        )?;
        let file = app.path("Wrensmith");
        let text = std::fs::read_to_string(&file)?;
        std::fs::write(&file, text.replacen('\n', "\nsleep 5\n", 1))?;
        let begin = Instant::now();
        let goes_on = || begin.elapsed() < Duration::from_secs(1);
        let started = programs.start_while(app.start(&slow)?, &goes_on);
        assert!(matches!(started, Err(StartError::Stopped)), "{started:?}");
        assert!(
            begin.elapsed() < Duration::from_secs(4),
            "{:?}",
            begin.elapsed()
        );
        // The process only comes to its order after that, and gets none.
        std::thread::sleep(Duration::from_secs(9).saturating_sub(begin.elapsed()));
        assert!(!ran.exists());
        programs.end_all(LONG)?;
        Ok(())
    }

    #[test]
    fn an_app_that_ends_before_it_becomes_the_program_did_not_start_it() -> Answer {
        let app = App::new()?;
        let file = app.program("Wrensmith", "kill -KILL $$")?;
        let programs = open(&app, &file)?;
        let started = programs.start(app.start("/usr/bin/true")?);
        assert!(
            matches!(&started, Err(StartError::CouldNotStart { error, .. })
                if error.to_string().contains("signal 9")),
            "{started:?}"
        );
        Ok(())
    }

    /// The helper answers a form that it does not know, as an older version does.
    #[test]
    #[expect(
        clippy::disallowed_types,
        reason = "this plays another version of the app"
    )]
    fn an_unknown_form_gets_the_answer_that_never_changes() -> Answer {
        let app = App::new()?;
        let output = std::process::Command::new("/bin/sh")
            .args([
                "-c",
                "\"$0\" --wrensmith-becomes-program 99 3</dev/null 4>\"$1\"",
            ])
            .arg(HELPER)
            .arg(app.path("answer"))
            .output()?;
        assert!(output.status.success());
        assert_eq!(std::fs::read(app.path("answer"))?, b"V");
        Ok(())
    }
}
