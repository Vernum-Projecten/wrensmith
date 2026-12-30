// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A program in a real terminal.

use std::error::Error;
use std::io::{Read as _, Write as _};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

use wrensmith_process::{Ended, InTerminal, Program, TerminalSize, Word};

use crate::support::{Answer, App, Bell, HELPER, LONG, in_time, is_freed};

const SIZE: TerminalSize = TerminalSize {
    columns: 80,
    lines: 24,
    width: 640,
    height: 384,
};

/// Is what a program wrote so far.
struct Said {
    parts: Receiver<Vec<u8>>,
    text: String,
}

impl Said {
    fn by(terminal: &mut InTerminal) -> Result<Self, Box<dyn Error>> {
        let mut output = terminal.take_output().ok_or("an output")?;
        let (send, parts) = channel();
        thread::spawn(move || {
            let mut part = [0; 1024];
            while let Ok(read @ 1..) = output.read(&mut part) {
                let read = part.get(..read).unwrap_or_default().to_vec();
                if send.send(read).is_err() {
                    return;
                }
            }
        });
        Ok(Self {
            parts,
            text: String::new(),
        })
    }

    /// Waits until the program has written these words, and tells what it wrote when it does not.
    fn has(&mut self, words: &str) -> Result<(), String> {
        while !self.text.contains(words) {
            let Ok(part) = self.parts.recv_timeout(LONG) else {
                return Err(format!("{words:?} is not in {:?}", self.text));
            };
            self.text.push_str(&String::from_utf8_lossy(&part));
        }
        Ok(())
    }

    /// Waits until nothing can write any more.
    fn ends(&mut self) -> Result<(), String> {
        loop {
            match self.parts.recv_timeout(LONG) {
                Ok(part) => self.text.push_str(&String::from_utf8_lossy(&part)),
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
                Err(error) => return Err(format!("{error} after {:?}", self.text)),
            }
        }
    }
}

#[test]
fn a_program_in_the_terminal_ends_with_the_app() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let bell = Bell::new()?;
    let start = app
        .start(HELPER)?
        .argument(Word::fixed("family"))
        .argument(Word::path(&app.path("mine"))?)
        .argument(Word::path(&app.path("child"))?)
        .argument(bell.port()?);
    let terminal = programs.start_in_terminal(start, SIZE)?;
    assert!(bell.rings());
    programs.end_all(Duration::ZERO)?;
    assert!(is_freed(&app.path("mine"))? && is_freed(&app.path("child"))?);
    drop(terminal);
    Ok(())
}

#[test]
fn a_program_ends_when_nobody_has_its_terminal() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let bell = Bell::new()?;
    let start = app
        .start(HELPER)?
        .argument(Word::fixed("hold"))
        .argument(Word::path(&app.path("mine"))?)
        .argument(bell.port()?);
    let mut terminal = programs.start_in_terminal(start, SIZE)?;
    let mut said = Said::by(&mut terminal)?;
    assert!(bell.rings());
    drop(terminal);
    assert!(is_freed(&app.path("mine"))?);
    said.ends()?;
    Ok(())
}

#[test]
fn a_program_knows_its_terminal_and_its_size() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let start = app.start(HELPER)?.argument(Word::fixed("terminal"));
    let mut terminal = programs.start_in_terminal(start, SIZE)?;
    let mut said = Said::by(&mut terminal)?;
    let mut input = terminal.take_input().ok_or("an input")?;
    said.has("terminal true true true xterm-256color")?;
    // Unix tells the size without a library of our own only there.
    #[cfg(unix)]
    said.has("size 80 24")?;
    terminal.resize(TerminalSize {
        columns: 100,
        lines: 30,
        ..SIZE
    })?;
    input.write_all(b"one\r")?;
    said.has("heard one")?;
    #[cfg(unix)]
    said.has("size 100 30")?;
    input.write_all(b"end\r")?;
    assert_eq!(terminal.wait(LONG), Some(Ended::Code(7)), "{:?}", said.text);
    said.has("last words")?;
    Ok(())
}

/// This is how a person stops a program that does not listen.
#[test]
fn control_c_ends_a_program_that_writes_without_a_pause() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let start = app.start(HELPER)?.argument(Word::fixed("flood"));
    let mut terminal = programs.start_in_terminal(start, SIZE)?;
    let mut said = Said::by(&mut terminal)?;
    said.has("xxxx")?;
    let mut input = terminal.take_input().ok_or("an input")?;
    input.write_all(b"\x03")?;
    let ended = terminal.wait(LONG);
    assert!(ended.is_some_and(|ended| !ended.went_well()), "{ended:?}");
    Ok(())
}

/// The computer can be so busy that nobody reads for a while. macOS would drop the words.
#[test]
fn the_last_words_wait_for_whoever_reads_them() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    // They fit in one line, because Windows writes a longer text anew at the edge of the terminal.
    let start = app
        .start(HELPER)?
        .argument(Word::fixed("arguments"))
        .argument(Word::fixed("the-last-words"));
    let mut terminal = programs.start_in_terminal(start, SIZE)?;
    thread::sleep(Duration::from_secs(3));
    let mut said = Said::by(&mut terminal)?;
    said.ends()?;
    assert!(said.text.contains("the-last-words"), "{:?}", said.text);
    assert_eq!(terminal.wait(LONG), Some(Ended::Code(0)));
    Ok(())
}

/// The system does not end a program whose words wait.
#[test]
fn a_program_that_ended_unheard_does_not_hold_up_the_app() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let start = app.start(HELPER)?.argument(Word::fixed("environment"));
    let terminal = programs.start_in_terminal(start, SIZE)?;
    thread::sleep(Duration::from_secs(1));
    programs.end_all(Duration::ZERO)?;
    assert!(terminal.ended().is_some());
    Ok(())
}

/// Windows waits with closing until somebody has read what the program still writes.
#[test]
fn a_terminal_closes_while_its_program_goes_on_writing() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let start = app.start(HELPER)?.argument(Word::fixed("flood"));
    let terminal = programs.start_in_terminal(start, SIZE)?;
    assert_eq!(terminal.wait(Duration::from_millis(500)), None);
    let ended = in_time(move || terminal.end(Duration::from_secs(1)).map(drop));
    assert!(matches!(ended, Some(Ok(()))), "{ended:?}");
    Ok(())
}

/// Windows has no console any more then, and refuses the size.
#[test]
fn a_new_size_after_the_end_harms_nothing() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let start = app
        .start(HELPER)?
        .argument(Word::fixed("arguments"))
        .argument(Word::fixed("over"));
    let mut terminal = programs.start_in_terminal(start, SIZE)?;
    let mut said = Said::by(&mut terminal)?;
    said.has("over")?;
    for columns in 10..60 {
        // The system may refuse it, and nothing may break.
        drop(terminal.resize(TerminalSize { columns, ..SIZE }));
        thread::sleep(Duration::from_millis(10));
    }
    said.ends()?;
    assert_eq!(terminal.wait(LONG), Some(Ended::Code(0)));
    Ok(())
}

/// Programs get from the app that Ctrl+C does nothing, when a script started the app in a group of its
/// own.
#[cfg(windows)]
#[expect(
    clippy::disallowed_types,
    reason = "this plays the script that starts the app"
)]
#[test]
fn control_c_also_works_in_an_app_that_ignores_it() -> Answer {
    use std::os::windows::process::CommandExt as _;
    // https://learn.microsoft.com/en-us/windows/win32/procthread/process-creation-flags
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x200;
    let output = std::process::Command::new(std::env::current_exe()?)
        .args(["--exact", "--ignored", "--nocapture"])
        .arg("terminal::control_c_ends_a_program_that_writes_without_a_pause_again")
        .creation_flags(CREATE_NEW_PROCESS_GROUP)
        .output()?;
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(said.contains("1 passed"), "{said}");
    Ok(())
}

/// A script that starts the app with `&` makes it ignore Ctrl+C, and programs get that from the app.
#[cfg(unix)]
#[test]
fn control_c_also_works_in_an_app_that_ignores_it() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let start = app
        .start("/bin/sh")?
        .argument(Word::fixed("-c"))
        .argument(Word::fixed(
            "trap '' INT; exec \"$0\" --exact --ignored --nocapture \\
            terminal::control_c_ends_a_program_that_writes_without_a_pause_again",
        ))
        .argument(Word::path(&std::env::current_exe()?)?);
    let mut terminal = programs.start_in_terminal(start, SIZE)?;
    let mut said = Said::by(&mut terminal)?;
    said.has("1 passed")?;
    Ok(())
}

#[test]
#[ignore = "the test above starts it"]
fn control_c_ends_a_program_that_writes_without_a_pause_again() -> Answer {
    control_c_ends_a_program_that_writes_without_a_pause()
}

/// Nobody reads, so the program has to wait, and the app does not.
#[test]
fn a_program_that_nobody_reads_can_be_ended() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let start = app.start(HELPER)?.argument(Word::fixed("flood"));
    let terminal = programs.start_in_terminal(start, SIZE)?;
    assert_eq!(terminal.wait(Duration::from_millis(300)), None);
    terminal.end(Duration::ZERO)?;
    assert!(terminal.ended().is_some());
    Ok(())
}

#[test]
fn a_program_that_is_not_there_says_so() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let start = app.start(app.path("nothing"))?;
    let error = programs.start_in_terminal(start, SIZE).err();
    assert!(
        matches!(error, Some(wrensmith_process::StartError::Find(_))),
        "{error:?}"
    );
    Ok(())
}

/// The system refuses this one, after the terminal is there.
#[cfg(unix)]
#[test]
fn a_file_that_the_system_cannot_run_says_why() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let file = app.program("broken", "")?;
    std::fs::write(&file, "#!/no/such/interpreter\n")?;
    let error = programs.start_in_terminal(app.start(&file)?, SIZE).err();
    let Some(wrensmith_process::StartError::DidNotStart { program, error }) = error else {
        return Err(format!("{error:?}").into());
    };
    assert_eq!(program, file);
    assert!(error.raw_os_error().is_some(), "{error:?}");
    Ok(())
}

/// A shell ignores the polite signal, so it has to hear that its terminal is gone.
#[cfg(unix)]
#[test]
fn a_shell_ends_by_itself_when_its_terminal_goes_away() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let start = app.start("/bin/sh")?.argument(Word::fixed("-i"));
    let mut terminal = programs.start_in_terminal(start, SIZE)?;
    let mut said = Said::by(&mut terminal)?;
    let mut input = terminal.take_input().ok_or("an input")?;
    input.write_all(b"echo rea''dy\r")?;
    said.has("ready")?;
    let ended = terminal.end(LONG)?;
    assert_ne!(ended, Ended::Signal(9), "{:?}", said.text);
    Ok(())
}

#[test]
fn a_program_in_the_terminal_gets_the_environment_of_the_user() -> Answer {
    const FOREIGN: [&str; 3] = ["KITTY_WINDOW_ID", "TMUX", "VSCODE_INJECTION"];
    let mut app = App::new()?;
    for name in FOREIGN {
        app.set(name, "1");
    }
    app.set("LANG", "");
    let programs = app.open()?;
    let mut start = app.start(HELPER)?.argument(Word::fixed("environment"));
    for name in ["ADDED", "TERM", "COLORTERM", "HOME", "LC_CTYPE", "PATH"]
        .into_iter()
        .chain(FOREIGN)
    {
        start = start.argument(Word::fixed(name));
    }
    let start = start
        .set("ADDED", Word::fixed("a b"))
        .set("TERM", Word::fixed("chosen"))
        .unset("HOME");
    let mut terminal = programs.start_in_terminal(start, SIZE)?;
    let mut said = Said::by(&mut terminal)?;
    said.ends()?;
    let lines: Vec<&str> = said.text.split('\0').collect();
    assert!(said.text.contains("ADDED=a b"), "{:?}", said.text);
    assert!(said.text.contains("TERM=chosen"), "{:?}", said.text);
    assert!(said.text.contains("COLORTERM=truecolor"));
    #[cfg(unix)]
    {
        assert!(said.text.contains("PATH=/from/the/shell:"));
        assert!(said.text.contains("LC_CTYPE="));
        assert!(!lines.iter().any(|line| line.starts_with("HOME=")));
        for name in FOREIGN {
            assert!(!lines.iter().any(|line| line.starts_with(name)), "{name}");
        }
    }
    #[cfg(windows)]
    assert!(!said.text.contains("KITTY_WINDOW_ID=1"), "{lines:?}");
    Ok(())
}

#[test]
fn the_shell_of_the_user_opens() -> Answer {
    let mut app = App::new()?;
    #[cfg(unix)]
    app.shell(&format!("{}\necho a shell", crate::support::ANSWERS))?;
    #[cfg(windows)]
    app.set("HOME", "");
    let programs = app.open()?;
    let start = wrensmith_process::Start::new(
        Program::shell_of_the_user(),
        wrensmith_process::Folder::elsewhere(app.folder.path())?,
    );
    let mut terminal = programs.start_in_terminal(start, SIZE)?;
    let mut said = Said::by(&mut terminal)?;
    #[cfg(unix)]
    said.has("a shell")?;
    #[cfg(windows)]
    {
        let mut input = terminal.take_input().ok_or("an input")?;
        input.write_all(b"echo ('a sh' + 'ell')\r")?;
        said.has("a shell")?;
    }
    Ok(())
}

/// Windows would try `C:\Program.exe` first, and `cmd.exe` would read a `&`.
#[cfg(windows)]
#[test]
fn a_batch_file_runs_in_the_terminal() -> Answer {
    let app = App::new()?;
    let file = app.path("my tool.cmd");
    std::fs::write(&file, format!("@\"{HELPER}\" hold %1 %2\r\n"))?;
    let held = app.path("a & b");
    let programs = app.open()?;
    let bell = Bell::new()?;
    let start = app
        .start(&file)?
        .argument(Word::path(&held)?)
        .argument(bell.port()?);
    let terminal = programs.start_in_terminal(start, SIZE)?;
    assert!(bell.rings());
    terminal.end(Duration::ZERO)?;
    assert!(is_freed(&held)?);
    Ok(())
}

/// The end of a terminal waits for the program, and the interface never does.
#[test]
fn dropping_a_terminal_does_not_wait() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let start = app.start(HELPER)?.argument(Word::fixed("flood"));
    let terminal = programs.start_in_terminal(start, SIZE)?;
    let dropped = in_time(move || {
        let begun = std::time::Instant::now();
        drop(terminal);
        begun.elapsed()
    });
    assert!(
        dropped.is_some_and(|took| took < Duration::from_secs(1)),
        "{dropped:?}"
    );
    Ok(())
}
