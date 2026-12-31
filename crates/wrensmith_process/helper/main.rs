// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The small programs that the tests start. The first argument says which one.

use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ExitCode, Stdio};
use std::thread;
use std::time::Duration;

use wrensmith_process::{Environment, Folder, Output, Program, Programs, Setup, Start};
use wrensmith_process::{UserChoice, Word};

type Answer = Result<(), Box<dyn Error>>;

fn main() -> Result<ExitCode, Box<dyn Error>> {
    if wrensmith_process::guard::stand_when_asked(env::args_os()) {
        return Ok(ExitCode::SUCCESS);
    }
    let mut arguments = env::args_os().skip(1);
    let task = arguments.next().unwrap_or_default();
    let rest: Vec<PathBuf> = arguments.map(PathBuf::from).collect();
    match (task.to_str().unwrap_or_default(), rest.as_slice()) {
        ("arguments", rest) => print_arguments(rest)?,
        ("environment", names) => print_environment(names)?,
        ("copy", _) => drop(io::copy(&mut io::stdin(), &mut io::stdout())?),
        ("code", [code]) => {
            let code: u8 = code.to_str().unwrap_or_default().parse()?;
            return Ok(ExitCode::from(code));
        }
        ("pieces", _) => print_in_pieces()?,
        ("flood", _) => flood()?,
        ("terminal", _) => return in_terminal(),
        ("hold", [file]) => hold(file, None)?,
        ("hold", [file, port]) => hold(file, Some(port))?,
        ("family", [mine, childs]) => family(mine, childs, None)?,
        ("family", [mine, childs, port]) => family(mine, childs, Some(port))?,
        ("family-apart", [mine, childs]) => {
            let _child = start_holding(childs, true)?;
            hold(mine, None)?;
        }
        ("orphan", [childs]) => drop(start_holding(childs, false)?),
        ("app", [folder, guard]) => app(folder, guard, None)?,
        ("app", [folder, guard, program]) => app(folder, guard, Some(program))?,
        #[cfg(windows)]
        ("after", [script]) => {
            wrensmith_process::run_after_this(script, std::fs::File::open(script)?)?;
            thread::sleep(Duration::from_secs(2));
        }
        _ => return Ok(ExitCode::from(99)),
    }
    Ok(ExitCode::SUCCESS)
}

fn print_arguments(arguments: &[PathBuf]) -> Answer {
    let mut out = io::stdout().lock();
    for argument in arguments {
        out.write_all(argument.as_os_str().as_encoded_bytes())?;
        out.write_all(b"\0")?;
    }
    Ok(())
}

/// Prints the variables with these names, in this order, or all of them without a name. The terminal of
/// Windows breaks a long line anywhere, so a test in it asks for the few that it looks at.
fn print_environment(names: &[PathBuf]) -> Answer {
    let mut out = io::stdout().lock();
    let of = |name: &PathBuf| Some((name.into(), env::var_os(name)?));
    let variables: Vec<(OsString, OsString)> = if names.is_empty() {
        env::vars_os().collect()
    } else {
        names.iter().filter_map(of).collect()
    };
    for (name, value) in variables {
        out.write_all(name.as_encoded_bytes())?;
        out.write_all(b"=")?;
        out.write_all(value.as_encoded_bytes())?;
        out.write_all(b"\0")?;
    }
    Ok(())
}

/// Writes characters of more than one byte, with a pause in the middle of each.
fn print_in_pieces() -> Answer {
    let mut out = io::stdout().lock();
    for byte in "é€🎮".as_bytes() {
        out.write_all(&[*byte])?;
        out.flush()?;
        thread::yield_now();
    }
    Ok(())
}

fn flood() -> Answer {
    let part = [b'x'; 8192];
    let mut out = io::stdout().lock();
    loop {
        out.write_all(&part)?;
    }
}

/// Says what it knows of its terminal, again after each line, and ends after the line `end`.
fn in_terminal() -> Result<ExitCode, Box<dyn Error>> {
    use std::io::IsTerminal as _;
    let name = env::var("TERM")?;
    let (input, output, errors) = (io::stdin(), io::stdout(), io::stderr());
    say(&format!(
        "terminal {} {} {} {name}",
        input.is_terminal(),
        output.is_terminal(),
        errors.is_terminal()
    ))?;
    #[cfg(unix)]
    say_size()?;
    for line in input.lines() {
        let line = line?;
        if line == "end" {
            say("last words")?;
            return Ok(ExitCode::from(7));
        }
        say(&format!("heard {line}"))?;
        #[cfg(unix)]
        say_size()?;
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(unix)]
fn say_size() -> io::Result<()> {
    let size = rustix::termios::tcgetwinsize(io::stdout())?;
    say(&format!("size {} {}", size.ws_col, size.ws_row))
}

/// Locks a file for as long as this process lives, says so, and never ends by itself.
///
/// With a port, it also calls whoever listens there. A test cannot read what a terminal shows.
fn hold(file: &PathBuf, port: Option<&PathBuf>) -> Answer {
    let mut file = File::create(file)?;
    file.lock()?;
    write!(file, "{}", std::process::id())?;
    if let Some(port) = port {
        let port: u16 = port.to_str().unwrap_or_default().parse()?;
        drop(TcpStream::connect((Ipv4Addr::LOCALHOST, port))?);
    }
    say("held")?;
    loop {
        thread::park();
    }
}

fn say(word: &str) -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "{word}")?;
    out.flush()
}

fn family(mine: &PathBuf, childs: &PathBuf, port: Option<&PathBuf>) -> Answer {
    let _child = start_holding(childs, false)?;
    hold(mine, port)
}

/// Starts a process that holds a file, and waits until it does.
#[expect(
    clippy::disallowed_types,
    reason = "this plays a program that starts others"
)]
fn start_holding(file: &PathBuf, apart: bool) -> Result<Child, Box<dyn Error>> {
    let mut command = std::process::Command::new(env::current_exe()?);
    command.arg("hold").arg(file).stdout(Stdio::piped());
    #[cfg(unix)]
    if apart {
        use std::os::unix::process::CommandExt as _;
        command.process_group(0);
    }
    #[cfg(windows)]
    let _: bool = apart;
    let mut child = command.spawn()?;
    let mut line = String::new();
    if let Some(out) = child.stdout.take() {
        BufReader::new(out.take(100)).read_line(&mut line)?;
    }
    Ok(child)
}

/// Plays the app: it starts a program that has a child, and then never ends by itself.
///
/// The guard is this helper, or a file in the folder that a test can put there. For each line
/// of its input it starts one more program, and says when the list on the disk is up to date.
fn app(folder: &Path, guard: &Path, program: Option<&PathBuf>) -> Answer {
    let me = env::current_exe()?;
    let app = if guard == Path::new("with-guard") {
        me.clone()
    } else {
        folder.join(guard)
    };
    let setup = Setup::new(Environment::of_the_app(), app, folder.join("records"));
    let programs = Programs::open(setup)?;
    let program = program.unwrap_or(&me);
    let program = program.to_str().ok_or("a path that is text")?.to_owned();
    let start = Start::new(
        Program::chosen(UserChoice::made_by_the_user(program)),
        Folder::elsewhere(folder)?,
    )
    .argument(Word::fixed("family"))
    .argument(Word::path(&folder.join("program"))?)
    .argument(Word::path(&folder.join("child"))?)
    .output(Output::Keep { bytes: 100 });
    let running = programs.start(start)?;
    let said = running
        .output()
        .is_some_and(|output| output.wait(Duration::from_secs(60)));
    if !said {
        return Err("the program said nothing".into());
    }
    say(&format!("{:?}", programs.protection()))?;
    for line in io::stdin().lines() {
        line?;
        let me = me.to_str().ok_or("a path that is text")?.to_owned();
        let quick = Start::new(
            Program::chosen(UserChoice::made_by_the_user(me)),
            Folder::elsewhere(folder)?,
        );
        drop(programs.start(quick.argument(Word::fixed("arguments")))?);
        say("written")?;
    }
    loop {
        thread::park();
    }
}
