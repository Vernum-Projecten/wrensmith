// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Stands for the engine in the tests of the app. It draws every scene in one colour, and the
//! name of a scene can say what goes wrong.
//!
//! It writes the number of its process in the file `starts` beside it, and each size of the view in
//! `sizes`, every scene that it gets in `scenes`, and every other input in `inputs`. With a file
//! `dies` there, it ends before it joins. With `mute` it never joins, and `bevy` has another version
//! of Bevy for it. The file `ends` has a word for each start and says how that one ends when it gets
//! a scene, see `end_as_wanted`.

use std::error::Error;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::path::Path;
use std::time::{Duration, Instant};
use std::{env, process, thread};

use wrensmith_link::Invitation;
use wrensmith_link::engine::{Abilities, Drawing, FromApp, Introduction, Link, PixelFormat};
use wrensmith_link::message::{
    Asked, Done, Event, FolderFound, Input, InputNumber, Key, Loaded, PathInProject, PixelSize,
    Reason, ReasonCode, Refusal, Text,
};
use wrensmith_project::ProjectRoot;

/// Longer than any test. It ends a process that a test forgot.
const LONG: Duration = Duration::from_secs(180);

fn main() -> Result<(), Box<dyn Error>> {
    // Then it stands for the app, which starts other programs through its own file.
    if wrensmith_process::guard::stand_when_asked(env::args_os()) {
        return Ok(());
    }
    let program = env::current_exe()?;
    let starts = program.with_file_name("starts");
    let mut starts = OpenOptions::new().create(true).append(true).open(starts)?;
    writeln!(starts, "{}", process::id())?;
    let list = |name| {
        let file = program.with_file_name(name);
        OpenOptions::new().create(true).append(true).open(file)
    };
    let (mut sizes, mut scenes, mut inputs) = (list("sizes")?, list("scenes")?, list("inputs")?);
    if program.with_file_name("dies").exists() {
        return Err("a test wants this".into());
    }
    let link = join(&program)?;
    // Only the first engine never finds the folder.
    let lacks = !program.with_file_name("lacked").exists();
    let mut project = None;
    // These get no answer.
    let mut open = Vec::new();
    while let Some(message) = link.next_within(LONG) {
        match message {
            FromApp::Asked(Asked::OpenProject(question, reply)) => {
                project = Some(question.folder.open()?);
                reply.give(Done::new());
            }
            FromApp::Asked(Asked::LoadScene(question, reply)) => {
                let scene = question.scene.as_str();
                writeln!(scenes, "{scene}")?;
                end_as_wanted(&link, &program, false)?;
                if scene.contains("slow") {
                    File::create(program.with_file_name("asked"))?;
                    wait(&program.with_file_name("goes-on"));
                }
                crash_as_wanted(scene, &program)?;
                if scene.contains("waits") {
                    open.push(reply);
                    continue;
                }
                if scene.contains("prepares") {
                    link.tell(Event::Preparing { goes_on: true })?;
                }
                if scene.contains("lacks") && lacks {
                    File::create(program.with_file_name("lacked"))?;
                    reply.refuse(Refusal::NotTheTrustedFolder);
                    continue;
                }
                if scene.contains("misses") {
                    miss_the_folder(&link, &program)?;
                }
                if scene.contains("hangs") {
                    thread::sleep(LONG);
                }
                if scene.contains("guilty") {
                    end_with(&link, blame(question.scene.clone()))?;
                }
                if scene.contains("lost") {
                    end_with(&link, lost())?;
                }
                if scene.contains("odd") {
                    for problem in odd(&question.scene) {
                        link.tell(problem)?;
                    }
                }
                match load(project.as_ref(), question.scene.as_str()) {
                    Ok(is_empty) => reply.give(Loaded::new(is_empty)),
                    Err(why) => reply.refuse(why),
                }
            }
            FromApp::Asked(Asked::CloseScene(_, reply)) => reply.give(Done::new()),
            FromApp::Asked(Asked::End(_, reply)) => {
                reply.give(Done::new());
                break;
            }
            FromApp::Input {
                number,
                input: Input::View { size },
            } => {
                let pixels = size.pixels();
                writeln!(sizes, "{} {}", pixels.width(), pixels.height())?;
                link.show(drawing(pixels, number)?);
            }
            FromApp::Input { input, .. } => {
                writeln!(inputs, "{input:?}")?;
                // It hangs until the test lets it go on.
                if matches!(input, Input::Key { key, down: true, .. } if Key::of("z") == Some(key))
                {
                    wait(&program.with_file_name("goes-on"));
                }
                if matches!(input, Input::Key { key, down: true, .. } if Key::of("x") == Some(key))
                {
                    end_as_wanted(&link, &program, true)?;
                }
            }
            FromApp::Gone(_) => break,
            _ => {}
        }
    }
    Ok(())
}

/// Ends in the middle of a scene, each time or only once.
fn crash_as_wanted(scene: &str, program: &Path) -> io::Result<()> {
    if scene.contains("crash") && !program.with_file_name("repaired").exists() {
        crash();
    }
    let before = program.with_file_name("once");
    if scene.contains("once") && !before.exists() {
        File::create(before)?;
        crash();
    }
    Ok(())
}

/// Says once that the folder of the project is not the trusted one, when the test wants it.
fn miss_the_folder(link: &Link, program: &Path) -> Result<(), Box<dyn Error>> {
    let missed = program.with_file_name("missed");
    if !missed.exists() {
        File::create(program.with_file_name("asked"))?;
        wait(&program.with_file_name("goes-on"));
        File::create(missed)?;
        let found = FolderFound::Another;
        link.tell(Event::FolderMissing { found })?;
    }
    Ok(())
}

/// Ends as the engine does after a panic: at once, and without an answer or a goodbye.
#[expect(clippy::exit, reason = "nothing may be cleaned up")]
fn crash() -> ! {
    process::exit(101)
}

fn join(program: &Path) -> Result<Link, Box<dyn Error>> {
    if program.with_file_name("mute").exists() {
        thread::sleep(LONG);
    }
    let bevy = match fs::read_to_string(program.with_file_name("bevy")) {
        Ok(other) => other,
        Err(_usual) => "0.20.1".to_owned(),
    };
    let introduction = Introduction {
        engine: env!("CARGO_PKG_VERSION").parse()?,
        bevy: bevy.parse()?,
        abilities: Abilities::all(),
    };
    let invitation = Invitation::get(io::stdin().lock())?;
    Ok(Link::join(invitation, introduction, LONG)?)
}

/// Says why, and ends when the app has heard it.
fn end_with(link: &Link, why: Event) -> Result<(), Box<dyn Error>> {
    link.tell(why)?;
    if !link.flush(LONG) {
        return Err("the app did not hear it".into());
    }
    crash()
}

/// Ends when the test wants that of this start. `crash` gives no reason, `card` could not open the
/// graphics card, and `shader` got one refused by the driver. `later` gets that when the key x goes down.
fn end_as_wanted(link: &Link, program: &Path, is_later: bool) -> Result<(), Box<dyn Error>> {
    let Ok(words) = fs::read_to_string(program.with_file_name("ends")) else {
        return Ok(());
    };
    let starts = fs::read_to_string(program.with_file_name("starts"))?;
    let before = starts.lines().count().saturating_sub(1);
    let code = match words.split_whitespace().nth(before) {
        Some("later") if is_later => ReasonCode::ShaderRefused,
        _ if is_later => return Ok(()),
        Some("crash") => crash(),
        Some("card") => ReasonCode::GraphicsNotOpened,
        Some("shader") => ReasonCode::ShaderRefused,
        _ => return Ok(()),
    };
    let why = Event::Problem {
        file: None,
        scene: None,
        text: Text::shortened("The card has a fault."),
        reason: Some(Reason::new(code)),
    };
    end_with(link, why)
}

/// Hangs until the test makes this file.
fn wait(file: &Path) {
    let start = Instant::now();
    while !file.exists() && start.elapsed() < LONG {
        thread::sleep(Duration::from_millis(10));
    }
}

/// Names a scene as the reason for the end, as the engine does when the memory is full.
fn blame(scene: PathInProject) -> Event {
    Event::Problem {
        file: Some(scene.clone()),
        scene: Some(scene),
        text: Text::shortened("The memory is full."),
        reason: Some(Reason::new(ReasonCode::MemoryFull).with("512")),
    }
}

/// Says that the graphics card is gone, which is the fault of no scene.
fn lost() -> Event {
    Event::Problem {
        file: None,
        scene: None,
        text: Text::shortened("The card is gone."),
        reason: Some(Reason::new(ReasonCode::GraphicsLost)),
    }
}

/// What the engine says about a scene that has a part of the game and a model that is gone. The
/// last one comes from an engine that is newer than the app.
fn odd(scene: &PathInProject) -> Vec<Event> {
    let model = PathInProject::try_from("assets/fox\u{202e}.glb".to_owned()).ok();
    let goblin = Reason::new(ReasonCode::UnknownComponents).with("village::Goblin");
    let problem = |file, text, reason| Event::Problem {
        file,
        scene: Some(scene.clone()),
        text: Text::shortened(text),
        reason,
    };
    vec![
        problem(Some(scene.clone()), "It is unknown.", Some(goblin)),
        problem(
            model,
            "It is gone.",
            Some(Reason::new(ReasonCode::FileMissing)),
        ),
        problem(
            None,
            "The moon is full.",
            Some(Reason::new(ReasonCode::Unknown)),
        ),
    ]
}

/// Says whether nothing stands in the scene.
fn load(project: Option<&ProjectRoot>, scene: &str) -> Result<bool, Refusal> {
    let project = project.ok_or(Refusal::NoProject)?;
    let file = project
        .resolve(scene)
        .map_err(|_leads_out| Refusal::SceneNotFound)?;
    if !file.absolute().is_file() {
        return Err(Refusal::SceneNotFound);
    }
    if scene.contains("mistake") {
        return Err(Refusal::SceneNotReadable {
            problem: Text::shortened("a bracket is missing"),
            line: Some(3),
            reason: None,
        });
    }
    Ok(scene.contains("empty"))
}

fn drawing(size: PixelSize, input: InputNumber) -> Result<Drawing, Box<dyn Error>> {
    let step = usize::try_from(size.width())? * 4;
    let pixels = vec![127; step * usize::try_from(size.height())?];
    let format = PixelFormat::Bgra8Srgb;
    Ok(Drawing::new(size, format, step, pixels, input)?)
}
