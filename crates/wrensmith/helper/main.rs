// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Stands for the engine in the tests of the app. It draws every scene in one colour, and the
//! name of a scene can say what goes wrong.
//!
//! It writes its run and the number of its process in the file `starts` beside it, see [`begin_run`], and each
//! size of the view in `sizes`, every scene that it gets in `scenes`, what it should select in `selected`, and every other input in `inputs`, with what is hidden or locked. With a file
//! `dies` there, it ends before it joins. With `mute` it never joins, and `bevy` has another version
//! of Bevy for it. The file `ends` has a word for each start and says when and how that one ends, see
//! `end_as_wanted`. A scene with `flat` in its name has no handles. In one
//! with `several` a click selects another thing too. Each thing has the values of [`sample`].

mod hand;
#[path = "../src/inspector/sample.rs"]
mod sample;

use std::error::Error;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::path::Path;
use std::time::{Duration, Instant};
use std::{env, process, thread};

use wrensmith_link::Invitation;
use wrensmith_link::engine::{Abilities, Drawing, FromApp, Introduction, Link, PixelFormat, Reply};
use wrensmith_link::message::{
    Asked, CameraStand, Done, DrawSmallPicture, Event, FolderFound, Input, InputNumber, Key,
    Loaded, OpenProject, PathInProject, PixelSize, Position, Reason, ReasonCode, Refusal,
    SmallPicture, Text, ViewState,
};

use hand::Hand;

/// Longer than any test. It ends a process that a test forgot.
const LONG: Duration = Duration::from_secs(180);

fn main() -> Result<(), Box<dyn Error>> {
    // Then it stands for the app, which starts other programs through its own file.
    if wrensmith_process::guard::stand_when_asked(env::args_os()) {
        return Ok(());
    }
    let program = env::current_exe()?;
    // A test changes this as soon as it reads of the start.
    let dies = program.with_file_name("dies").exists();
    let (run, _running) = begin_run(&program)?;
    let list = |name| open_list(&program, name);
    let (mut sizes, mut scenes, mut inputs) = (list("sizes")?, list("scenes")?, list("inputs")?);
    if dies {
        return Err("a test wants this".into());
    }
    let link = join(&program)?;
    // Only the first engine never finds the folder.
    let lacks = !program.with_file_name("lacked").exists();
    // These get no answer.
    let mut open = Vec::new();
    // The first input over each scene is that everything went up.
    let (mut without, mut shown) = (0, None);
    let mut fading = None;
    let mut hand = Hand::default();
    while let Some(message) = link.next_within(LONG) {
        let Some(message) = hand.hear(message, &link)? else {
            continue;
        };
        match message {
            FromApp::Asked(Asked::OpenProject(question, reply)) => {
                let Some(reply) = may_open(&link, reply, &program)? else {
                    crash();
                };
                end_as_wanted(&link, &program, Moment::Project)?;
                question.folder.open()?;
                reply.give(Done::new());
            }
            FromApp::Asked(Asked::ShowScene(piece, reply)) if piece.more > 0 => {
                reply.give(Loaded::new(false));
            }
            FromApp::Asked(Asked::ShowScene(question, reply)) => {
                shown = Some(question.scene.clone());
                let scene = question.scene.as_str();
                writeln!(scenes, "{scene}")?;
                end_as_wanted(&link, &program, Moment::Scene)?;
                crash_because_of(scene, &program)?;
                if scene.contains("waits") {
                    open.push(reply);
                    continue;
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
                end_because_of(&question.scene, &link)?;
                for problem in problems(&question.scene) {
                    link.tell(problem)?;
                }
                hand.show(&question.scene, question.piece.into_bytes(), &link)?;
                if scene.contains("fading") {
                    fading = Some(question.scene.clone());
                }
                reply.give(Loaded::new(false));
            }
            FromApp::Asked(Asked::DrawSmallPicture(question, reply)) => {
                draw_small(&link, &program, question, reply)?;
            }
            FromApp::Asked(Asked::ForgetScene(_, reply)) => reply.give(Done::new()),
            FromApp::Asked(Asked::ReadView(_, reply)) => reply.give(view(shown.as_ref(), &program)),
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
                let small = size.camera().map(|small| small.size);
                add_line(&program, "camera_sizes", &format!("{small:?}"))?;
                link.show(drawing(pixels, number)?);
            }
            FromApp::Asked(Asked::HideAndLock(asked, reply)) => hand.hide(&asked, reply),
            FromApp::Input { input, .. } => {
                writeln!(inputs, "{input:?}")?;
                if shown.is_none() && matches!(input, Input::AllReleased {}) {
                    without += 1;
                    add_line(&program, "without", &run.to_string())?;
                }
                if without == 2 {
                    end_as_wanted(&link, &program, Moment::NoScene)?;
                }
                hear_key(&input, &link, &program, fading.as_ref())?;
            }
            FromApp::Gone(_) => break,
            _ => {}
        }
    }
    Ok(())
}

/// Draws a red square. A file with `slow` in its name first waits for the file `goes-on`, one with `ends` ends this
/// process, as each one does while `no-driver` is there, one with `lost` says before that the graphics card is gone, one with `nothing` shows nothing, and one with
/// `never` gets no answer. The list `small` has each file that the app asked for.
fn draw_small(
    link: &Link,
    program: &Path,
    question: DrawSmallPicture,
    reply: Reply<DrawSmallPicture>,
) -> Result<(), Box<dyn Error>> {
    let file = question.file.as_str();
    add_line(program, "small", file)?;
    if file.contains("slow") {
        wait(&program.with_file_name("goes-on"));
    }
    if file.contains("never") {
        thread::sleep(LONG);
    }
    if file.contains("lost") {
        end_with(link, lost())?;
    }
    if file.contains("ends") || program.with_file_name("no-driver").exists() {
        crash();
    }
    if file.contains("nothing") {
        reply.refuse(Refusal::NoPicture {
            problem: Text::shortened("This model shows nothing."),
            reason: Some(Reason::new(ReasonCode::NothingToSee)),
        });
        return Ok(());
    }
    let mut png = io::Cursor::new(Vec::new());
    let red = image::Rgba([200, 10, 20, 255]);
    image::RgbaImage::from_pixel(question.side, question.side, red)
        .write_to(&mut png, image::ImageFormat::Png)?;
    let mut picture = SmallPicture::default();
    picture.png = png.into_inner().into();
    picture.files = vec![question.file];
    reply.give(picture);
    Ok(())
}

/// Opens a file beside the program, to write at its end.
fn open_list(program: &Path, name: &str) -> io::Result<File> {
    let file = program.with_file_name(name);
    OpenOptions::new().create(true).append(true).open(file)
}

/// Writes a line in one piece, because a test can read it at any moment.
fn add_line(program: &Path, name: &str, line: &str) -> io::Result<()> {
    open_list(program, name)?.write_all(format!("{line}\n").as_bytes())
}

/// Looks at the ground at 3, 0, 0. The name `ponders` keeps the answer until the test lets it go on.
fn view(scene: Option<&PathInProject>, program: &Path) -> ViewState {
    if scene.is_some_and(|scene| scene.as_str().contains("ponders")) {
        wait(&program.with_file_name("goes-on"));
    }
    let mut state = ViewState::default();
    state.is_flat = scene.is_some_and(|scene| scene.as_str().contains("flat"));
    let place = |x, y, z| Position::new(x, y, z).unwrap_or_default();
    state.camera = CameraStand {
        at: place(3., 4., 4.),
        target: place(3., 2., 2.),
    };
    if state.is_flat {
        // The camera looks at a place in front of it and meets no ground, as in the engine.
        state.camera.at = place(3., 2., 0.);
        state.camera.target = place(3., 2., -10.);
    }
    state
}

/// Takes the next number in the folder `runs`, which no other engine there gets. The system gives the number of
/// a process again, and Windows does so within seconds.
///
/// The system lets go of the lock when this process ends, however that happens.
fn begin_run(program: &Path) -> io::Result<(usize, File)> {
    let runs = program.with_file_name("runs");
    fs::create_dir_all(&runs)?;
    let mut run = 0;
    loop {
        match File::create_new(runs.join(run.to_string())) {
            Ok(file) => {
                file.lock()?;
                add_line(program, "starts", &format!("{run} {}", process::id()))?;
                return Ok((run, file));
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => run += 1,
            Err(error) => return Err(error),
        }
    }
}

/// Hands the question back, or refuses the project when the test lets it go on. Some news go before that.
fn may_open(
    link: &Link,
    reply: Reply<OpenProject>,
    program: &Path,
) -> Result<Option<Reply<OpenProject>>, Box<dyn Error>> {
    if wanted(program)?.as_deref() != Some("refuses") {
        return Ok(Some(reply));
    }
    File::create(program.with_file_name("asked"))?;
    wait(&program.with_file_name("goes-on"));
    link.tell(Event::Preparing { goes_on: true })?;
    reply.refuse(Refusal::ProjectNotReadable {
        problem: Text::shortened("The disk has a fault."),
        reason: None,
    });
    Ok(None)
}

/// Does what a test wants with a key. The key z holds the engine until the test lets it go on.
fn hear_key(
    input: &Input,
    link: &Link,
    program: &Path,
    fading: Option<&PathInProject>,
) -> Result<(), Box<dyn Error>> {
    let Input::Key {
        key, down: true, ..
    } = input
    else {
        return Ok(());
    };
    let is = |name| Key::of(name).as_ref() == Some(key);
    if is("z") {
        wait(&program.with_file_name("goes-on"));
    }
    if is("x") {
        end_as_wanted(link, program, Moment::Key)?;
    }
    if let Some(scene) = fading {
        if is("g") {
            let reason = ReasonCode::WrongWithDirectX12;
            let scene = Some(scene.clone());
            link.tell(Event::ProblemGone { scene, reason })?;
        }
        if is("c") {
            link.tell(wrong(scene))?;
        }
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
    wait_while(|| program.with_file_name("mute").exists());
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

/// Waits with a slow scene until the test lets it go on. Crashes with some others: until a test repairs it, or the
/// first time only.
fn crash_because_of(scene: &str, program: &Path) -> io::Result<()> {
    if scene.contains("slow") {
        File::create(program.with_file_name("asked"))?;
        wait(&program.with_file_name("goes-on"));
    }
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

/// Returns the word of the test for this start, if there is one.
fn wanted(program: &Path) -> io::Result<Option<String>> {
    let Ok(words) = fs::read_to_string(program.with_file_name("ends")) else {
        return Ok(None);
    };
    let word = words.split_whitespace().nth(starts_before(program)?);
    Ok(word.map(ToOwned::to_owned))
}

/// Returns how many engines the app started before this one.
fn starts_before(program: &Path) -> io::Result<usize> {
    let starts = fs::read_to_string(program.with_file_name("starts"))?;
    Ok(starts.lines().count().saturating_sub(1))
}

/// When it can end.
#[derive(Clone, Copy)]
enum Moment {
    /// It gets a project.
    Project,
    /// It gets a scene.
    Scene,
    /// The key x goes down.
    Key,
    /// The app wanted a scene a second time and has none for it, so nothing is in the view.
    NoScene,
}

/// Ends when the test wants that of this start. `crash` gives no reason, `card` could not open the
/// graphics card, and `shader` got one refused by the driver. `early` gets that while it opens the project,
/// and `later` when the key x goes down or when there is no scene for the second time. `away` gives no reason and opens no project,
/// `held` does so when the test lets it go on, and `refuses` says before that the project cannot be opened.
fn end_as_wanted(link: &Link, program: &Path, now: Moment) -> Result<(), Box<dyn Error>> {
    let word = wanted(program)?;
    if matches!(now, Moment::Project) && word.as_deref() == Some("held") {
        let before = starts_before(program)?;
        File::create(program.with_file_name(format!("held-{before}")))?;
        wait(&program.with_file_name(format!("goes-on-{before}")));
        crash();
    }
    let code = match (now, word.as_deref()) {
        (Moment::Scene, Some("crash")) | (Moment::Project, Some("away")) => crash(),
        (Moment::Scene, Some("card")) => ReasonCode::GraphicsNotOpened,
        (Moment::Project, Some("early"))
        | (Moment::Scene, Some("shader"))
        | (Moment::Key | Moment::NoScene, Some("later")) => ReasonCode::ShaderRefused,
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
    wait_while(|| !file.exists());
}

fn wait_while(is_so: impl Fn() -> bool) {
    let start = Instant::now();
    while is_so() && start.elapsed() < LONG {
        thread::sleep(Duration::from_millis(10));
    }
}

/// Ends with a reason when the name of the scene wants that.
fn end_because_of(scene: &PathInProject, link: &Link) -> Result<(), Box<dyn Error>> {
    if scene.as_str().contains("guilty") {
        end_with(link, blame(scene.clone()))?;
    }
    if scene.as_str().contains("lost") {
        end_with(link, lost())?;
    }
    Ok(())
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

/// Returns what the engine says about a scene, by its name.
fn problems(scene: &PathInProject) -> Vec<Event> {
    let name = scene.as_str();
    if name.contains("odd") {
        odd(scene)
    } else if name.contains("fading") {
        vec![wrong(scene)]
    } else if name.contains("prepares") {
        vec![Event::Preparing { goes_on: true }]
    } else {
        Vec::new()
    }
}

/// A problem of a scene that goes with the key g and comes again with the key c.
fn wrong(scene: &PathInProject) -> Event {
    Event::Problem {
        file: None,
        scene: Some(scene.clone()),
        text: Text::shortened("It is drawn wrong."),
        reason: Some(Reason::new(ReasonCode::WrongWithDirectX12)),
    }
}

fn drawing(size: PixelSize, input: InputNumber) -> Result<Drawing, Box<dyn Error>> {
    let step = usize::try_from(size.width())? * 4;
    let pixels = vec![127; step * usize::try_from(size.height())?];
    let format = PixelFormat::Bgra8Srgb;
    Ok(Drawing::new(size, format, step, pixels, input)?)
}
