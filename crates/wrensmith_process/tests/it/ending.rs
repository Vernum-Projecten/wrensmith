// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Programs end with their children, and nothing else does.

use std::time::Duration;

use wrensmith_process::{Ended, StartError, Word};

use crate::support::{Answer, App, HELPER, LONG, is_freed, is_gone, is_held};

/// How long a program has to end by itself. One without a window does not hear the question on Windows, so the system
/// ends it after this time, and the test waits for all of it.
const ASKED: Duration = if cfg!(windows) {
    Duration::from_secs(1)
} else {
    LONG
};

#[test]
fn a_program_ends_with_its_child() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let mut running = app.family(&programs, "family")?;
    assert!(is_held(&app.path("mine"))? && is_held(&app.path("child"))?);
    running.end(ASKED)?;
    assert!(is_gone(&app.path("mine"))? && is_gone(&app.path("child"))?);
    Ok(())
}

#[test]
fn a_child_in_a_group_of_its_own_ends_too() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    app.family(&programs, "family-apart")?.end(Duration::ZERO)?;
    assert!(is_gone(&app.path("mine"))? && is_gone(&app.path("child"))?);
    Ok(())
}

#[test]
fn a_child_that_outlives_its_program_ends_with_the_app() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let child = app.path("child");
    let start = app
        .start(HELPER)?
        .argument(Word::fixed("orphan"))
        .argument(Word::path(&child)?);
    let running = programs.start(start)?;
    assert_eq!(running.wait(LONG), Some(Ended::Code(0)));
    assert!(is_held(&child)?);
    assert!(!running.is_gone());
    programs.end_all(Duration::ZERO)?;
    assert!(is_gone(&child)?);
    assert!(running.is_gone());
    Ok(())
}

#[test]
fn a_program_that_is_dropped_ends() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    drop(app.family(&programs, "family")?);
    assert!(is_freed(&app.path("mine"))? && is_freed(&app.path("child"))?);
    Ok(())
}

#[test]
fn closing_the_app_ends_every_program_and_no_other() -> Answer {
    let app = App::new()?;
    let stranger = App::new()?;
    let other = stranger.open()?;
    let _stranger = stranger.family(&other, "family")?;
    let programs = app.open()?;
    let running = app.family(&programs, "family")?;
    programs.end_all(ASKED)?;
    assert!(running.ended().is_some());
    assert!(is_gone(&app.path("mine"))? && is_gone(&app.path("child"))?);
    assert!(is_held(&stranger.path("mine"))? && is_held(&stranger.path("child"))?);
    Ok(())
}

#[test]
fn nothing_starts_while_the_app_closes() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    assert!(
        programs
            .find(&wrensmith_process::Program::named("x"), None)
            .is_err()
    );
    programs.end_all(Duration::ZERO)?;
    let start = app.start(HELPER)?.argument(Word::fixed("flood"));
    assert!(matches!(programs.start(start), Err(StartError::Closing)));
    Ok(())
}

/// A program can save its work when it is asked, and one that refuses ends as well.
#[cfg(unix)]
#[test]
fn a_program_is_asked_first_and_forced_after_the_limit() -> Answer {
    use crate::support::said;

    let app = App::new()?;
    let programs = app.open()?;
    let polite = app.program(
        "polite",
        "trap 'echo saved; exit 3' TERM; echo ready\nwhile :; do sleep 0.01; done",
    )?;
    let mut running = programs.start(app.start(polite)?)?;
    assert_eq!(said(running.output()), "ready\n");
    assert_eq!(running.end(LONG)?, Ended::Code(3));
    assert_eq!(said(running.output()), "saved\n");

    let stubborn = app.program(
        "stubborn",
        "trap '' TERM; echo ready\nwhile :; do sleep 0.01; done",
    )?;
    let mut running = programs.start(app.start(stubborn)?)?;
    assert_eq!(said(running.output()), "ready\n");
    assert_eq!(running.end(Duration::from_millis(100))?, Ended::Signal(9));
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_program_runs_in_its_folder() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let running = programs.start(app.start("/bin/pwd")?)?;
    let folder = app.folder.path().canonicalize()?;
    assert_eq!(
        crate::support::all_said(&running),
        format!("{}\n", folder.display())
    );
    Ok(())
}

/// The system itself says why, and not a process in between.
#[cfg(unix)]
#[test]
fn a_program_that_the_system_cannot_start_is_said() -> Answer {
    use std::os::unix::fs::PermissionsExt as _;
    use wrensmith_process::StartError;

    let app = App::new()?;
    let programs = app.open()?;
    let file = app.path("tool");
    std::fs::write(&file, "#!/no/such/interpreter\n")?;
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755))?;
    let started = programs.start(app.start(&file)?);
    assert!(
        matches!(&started, Err(StartError::DidNotStart { program, error })
            if *program == file && error.kind() == std::io::ErrorKind::NotFound),
        "{started:?}"
    );
    Ok(())
}

/// Opens a new file as the only program, as soon as the virus scanner of Windows has read it.
#[cfg(windows)]
fn alone(file: &std::path::Path) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt as _;

    let begun = std::time::Instant::now();
    loop {
        let mut alone = std::fs::File::options();
        match alone.write(true).share_mode(0).open(file) {
            Err(_) if begun.elapsed() < Duration::from_secs(20) => {
                std::thread::sleep(Duration::from_millis(50));
            }
            opened => return opened,
        }
    }
}

/// An installer or a virus scanner can hold the file for a moment. Nothing is wrong with the program then.
#[cfg(windows)]
#[test]
fn a_file_that_another_program_holds_can_be_tried_again() -> Answer {
    use wrensmith_process::StartError;

    let app = App::new()?;
    let programs = app.open()?;
    let file = app.path("tool.exe");
    std::fs::copy(r"C:\Windows\System32\whoami.exe", &file)?;
    let held = alone(&file)?;
    let started = programs.start(app.start(&file)?);
    assert!(
        matches!(started, Err(StartError::NoAnswer(_))),
        "{started:?}"
    );
    drop(held);
    drop(programs.start(app.start(&file)?)?);

    let broken = app.path("broken.exe");
    std::fs::write(&broken, "no program")?;
    drop(alone(&broken)?);
    let started = programs.start(app.start(&broken)?);
    assert!(
        matches!(started, Err(StartError::DidNotStart { .. })),
        "{started:?}"
    );
    Ok(())
}

/// A folder that nobody may enter says nothing about the program.
#[cfg(unix)]
#[test]
fn a_folder_that_is_closed_is_not_told_as_a_broken_program() -> Answer {
    use std::os::unix::fs::PermissionsExt as _;
    use wrensmith_process::{Folder, Program, Start, UserChoice};

    let app = App::new()?;
    let programs = app.open()?;
    let folder = app.path("closed");
    std::fs::create_dir_all(&folder)?;
    let asks = Start::new(
        Program::chosen(UserChoice::made_by_the_user("/usr/bin/true".to_owned())),
        Folder::elsewhere(&folder)?,
    );
    let mode = |mode| std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode));
    mode(0o000)?;
    let started = programs.start(asks);
    mode(0o755)?;
    assert!(
        matches!(&started, Err(StartError::CouldNotStart { error, .. })
            if error.kind() == std::io::ErrorKind::PermissionDenied),
        "{started:?}"
    );
    Ok(())
}

/// Parts of macOS open files that a program would get, unless the start leaves them out.
#[cfg(target_os = "macos")]
#[test]
fn a_program_gets_its_input_and_output_and_no_other_file() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    // A copy that is made this way goes to every program that is started.
    let secret = std::fs::File::create(app.path("secret"))?;
    let copy = rustix::io::fcntl_dupfd_cloexec(&secret, 50)?;
    rustix::io::fcntl_setfd(&copy, rustix::io::FdFlags::empty())?;
    let tool = app.program(
        "tool",
        "[ -e /dev/fd/1 ] && echo output; [ -e \"$1\" ] && echo secret",
    )?;
    let number = std::os::fd::AsRawFd::as_raw_fd(&copy);
    let copy_there = std::path::PathBuf::from(format!("/dev/fd/{number}"));
    let start = app.start(tool)?.argument(Word::path(&copy_there)?);
    assert_eq!(
        crate::support::all_said(&programs.start(start)?),
        "output\n"
    );
    Ok(())
}

#[test]
fn the_way_a_program_ended_is_known() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let start = app
        .start(HELPER)?
        .argument(Word::fixed("code"))
        .argument(Word::number(42));
    let running = programs.start(start)?;
    assert_eq!(running.wait(LONG), Some(Ended::Code(42)));
    Ok(())
}

/// Each process starts the next one and ends, so no two looks see the same one.
#[cfg(unix)]
#[test]
fn a_process_that_only_its_session_ties_to_the_program_ends_too() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let last = app.path("last");
    let script = app.program("relay", &crate::support::relay(&last))?;
    let mut running = programs.start(app.start(script)?)?;
    // The program itself is over at once, also while the others go on.
    assert_eq!(running.wait(LONG), Some(Ended::Code(0)));
    assert_eq!(crate::support::said(running.output()), "held\n");
    assert!(is_held(&last)?);
    running.end(Duration::ZERO)?;
    assert!(is_gone(&last)?);
    Ok(())
}

/// A guard can stop, and it counts again when it goes on.
#[cfg(unix)]
#[test]
fn a_guard_that_stops_to_listen_is_noticed() -> Answer {
    use wrensmith_process::Protection;

    let app = App::new()?;
    let guard = app.guard(
        "guard",
        &format!("echo $$ > \"$0.id\"; exec \"{HELPER}\" \"$@\""),
    )?;
    let id = crate::support::named_pipe(&app, &app.open()?, "guard.id")?;
    let mut setup = app.setup();
    setup.app = guard;
    let programs = wrensmith_process::Programs::open(setup)?;
    let id = crate::support::in_time(move || std::fs::read_to_string(id)).ok_or("no guard")??;
    let tool = app.program("tool", "exec sleep 1000")?;
    let _first = programs.start(app.start(&tool)?)?;
    crate::killed::signal("-STOP", id.trim())?;
    let second = programs.start(app.start(&tool)?);
    let protection = programs.protection();
    // It has to run again to hear that the app is gone.
    crate::killed::signal("-CONT", id.trim())?;
    let _second = second?;
    assert_eq!(protection, Protection::NextStart);
    let begun = std::time::Instant::now();
    while programs.protection() != Protection::Guard && begun.elapsed() < LONG {
        std::thread::yield_now();
    }
    assert_eq!(programs.protection(), Protection::Guard);
    Ok(())
}

/// The guard takes the end of its input for the end of the app, and then it ends every program.
///
/// This one says something wrong when the list with the program waits for it, and then does its work.
#[cfg(unix)]
#[test]
fn a_guard_with_a_wrong_answer_ends_nothing_while_the_app_is_there() -> Answer {
    let app = App::new()?;
    let mut setup = app.setup();
    setup.app = app.guard(
        "guard",
        &format!(
            "until [ -e \"$0.go-on\" ]; do sleep 0.01; done\necho wrong\nexec \"{HELPER}\" \"$@\" > /dev/null"
        ),
    )?;
    let programs = wrensmith_process::Programs::open(setup)?;
    let tool = app.program("tool", "exec sleep 1000")?;
    let running = programs.start(app.start(tool)?)?;
    app.program("guard.go-on", "")?;
    assert_eq!(running.wait(Duration::from_secs(2)), None);
    assert_eq!(
        programs.protection(),
        wrensmith_process::Protection::NextStart
    );
    Ok(())
}

/// A guard that hangs must not stop the app from starting and ending programs.
#[cfg(unix)]
#[test]
fn a_guard_that_does_not_listen_stops_nothing() -> Answer {
    let app = App::new()?;
    // It ends with this test, because nobody else ends it.
    let guard = app.guard(
        "guard",
        "while kill -0 $PPID 2>/dev/null; do sleep 0.2; done",
    )?;
    let mut setup = app.setup();
    setup.app = guard;
    let programs = wrensmith_process::Programs::open(setup)?;
    let tool = app.program("tool", "exec sleep 1000")?;
    let (tell, told) = std::sync::mpsc::channel();
    let start = app.start(tool)?;
    std::thread::spawn(move || {
        let mut running = vec![programs.start(start.clone())];
        // Its pipe has room for many lists, so only the missing answer says it.
        let protection = programs.protection();
        running.extend((0..10).map(|_| programs.start(start.clone())));
        let ended = programs.end_all(Duration::ZERO);
        let all_ended = running
            .iter()
            .all(|one| one.as_ref().is_ok_and(|one| one.ended().is_some()));
        tell.send((protection, ended.is_ok(), all_ended))
    });
    let (protection, ended, all_ended) = told.recv_timeout(LONG)?;
    assert_eq!(protection, wrensmith_process::Protection::NextStart);
    assert!(ended && all_ended);
    Ok(())
}
