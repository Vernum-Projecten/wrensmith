// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! From the start of the process to its end.

mod crash;
mod graphics;
mod lamps;
mod log;
pub(crate) mod plugins;
mod qualcomm;
#[cfg(test)]
mod shared;
mod watch;

use std::env;
use std::io::{self, IsTerminal as _, Write as _};
use std::panic::{self, AssertUnwindSafe};
use std::process;
use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::Duration;

use bevy::app::App;
use tracing::{error, info, warn};
use wrensmith_link::Invitation;
use wrensmith_link::Trouble;
use wrensmith_link::engine::{Abilities, Handle, Introduction, Link};
use wrensmith_link::message::{Event, Leaving, PathInProject, ReasonCode};

use crate::pace::{self, Ended};
use crate::picture;
use crate::scene::{Files, Problems, Signal};
pub(crate) use crash::survive;
use crash::{LISTENS, Panics};
use graphics::Graphics;
pub(crate) use graphics::{CardWatch, explain};
pub(crate) use plugins::add_once;
use qualcomm::ByTheProcessor;

/// The version of Bevy that draws, which is the one in `Cargo.toml`.
pub const BEVY: &str = "0.20.1";

/// How long the app may take to let the engine in.
const LONGEST_WAIT: Duration = Duration::from_secs(10);

/// How long the app may take to hear why the engine stops.
const LAST_WORDS: Duration = Duration::from_secs(1);

/// What a process returns when it ends for another reason.
const FAILED: u8 = 1;

/// How long the engine may work on after the app is gone.
const LAST_ROUND: Duration = Duration::from_secs(1);

/// What a process returns after a panic, the same number that Rust uses.
const CRASHED: i32 = 101;

/// How the work of an engine ended.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use = "the process has to end with its code"]
pub enum Ending {
    /// The app asked for it.
    Well,
    /// Something did not work, or the app is gone. The log says what.
    Badly,
}

impl Ending {
    /// What the process returns.
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Self::Well => 0,
            Self::Badly => FAILED,
        }
    }
}

/// Joins the app that started this process, and works until one of the two ends.
///
/// `more` adds to the Bevy app before it runs, such as the types of a game.
///
/// After a crash this ends the process itself, without a goodbye. The app knows by that that it
/// can start the engine again.
pub fn run(more: impl FnOnce(&mut App)) -> Ending {
    if let Err(error) = log::start() {
        // There is no log to write to, and without one nobody can find a fault, so this ends here.
        drop(writeln!(io::stderr(), "the engine has no log: {error}"));
        return Ending::Badly;
    }
    crash::describe_panics();
    if let Err(error) = go_home() {
        error!("the engine cannot work in its own folder: {error}");
        return Ending::Badly;
    }
    let input = io::stdin();
    if input.is_terminal() {
        error!("this program is the engine of Wrensmith. Start Wrensmith, which starts it");
        return Ending::Badly;
    }
    let invitation = match Invitation::get(input.lock()) {
        Ok(invitation) => invitation,
        Err(error) => {
            error!("{error}. Only Wrensmith can start this program");
            return Ending::Badly;
        }
    };
    // The app counts the seconds of silence from the moment that the engine is in, so what can
    // take long comes before that.
    let graphics = Graphics::find();
    let link = match introduction().map(|ours| Link::join(invitation, ours, LONGEST_WAIT)) {
        Ok(Ok(link)) => link,
        Ok(Err(error)) => {
            error!("the engine cannot join Wrensmith: {error}");
            return Ending::Badly;
        }
        Err(error) => {
            error!("the engine has no proper version: {error}");
            return Ending::Badly;
        }
    };
    let graphics = match graphics {
        Ok(graphics) => graphics,
        Err(missing) => {
            // The app starts another engine, and says so when that does not help either.
            if let Some(why) = missing.trouble() {
                crash(&link, why, None);
            }
            error!("no graphics card can draw, and there is no driver that draws without one");
            link.leave(Leaving::NoGraphics);
            return Ending::Badly;
        }
    };
    info!(app = %link.app(), "joined Wrensmith");
    end_with_the_app(link.handle());
    let files = Files::default();
    let ended = work(&link, graphics, &files, more);
    info!("the engine ends: {ended:?}");
    match ended {
        Ended::Asked => Ending::Well,
        Ended::Gone(_) => Ending::Badly,
        Ended::Broken(why) => crash(&link, why, files.loading().shown()),
    }
}

/// Makes the folder of this program the current one.
///
/// The app may start the engine in the folder of a project. Windows also looks there for libraries
/// that a program asks for by their name, such as `vulkan-1.dll`, so a project could bring its own.
fn go_home() -> io::Result<()> {
    let program = env::current_exe()?;
    env::set_current_dir(program.parent().unwrap_or(&program))
}

/// Ends the process some time after the app is gone, also when Bevy is in a round that takes long
/// or never ends. Nobody could end it then, and it would keep the memory and the graphics card.
fn end_with_the_app(app: Handle) {
    let watch = move || {
        if app.wait_for_the_end() == wrensmith_link::engine::Ended::ByTheApp {
            thread::sleep(LAST_ROUND);
            warn!("the engine ends in the middle of its work, because the app is gone");
            #[expect(clippy::exit, reason = "the main thread may never return")]
            process::exit(FAILED.into())
        }
    };
    let started = thread::Builder::new().name("end".to_owned()).spawn(watch);
    if let Err(error) = started {
        error!("the engine cannot watch the app: {error}");
    }
}

fn introduction() -> Result<Introduction, impl std::error::Error> {
    let engine = env!("CARGO_PKG_VERSION").parse()?;
    let abilities = Abilities::all();
    #[cfg(not(feature = "own"))]
    let abilities = abilities.without::<wrensmith_link::message::DrawSmallPicture>();
    BEVY.parse().map(|bevy| Introduction {
        engine,
        bevy,
        abilities,
    })
}

/// Runs Bevy beside the thread that hands over the pictures and the one that watches the memory.
fn work(link: &Link, graphics: Graphics, files: &Files, more: impl FnOnce(&mut App)) -> Ended {
    let device = graphics.device();
    let card = CardWatch::new(device.clone());
    // A panic ends the process here, on both threads. The scope would wait for the other one,
    // which can wait for the graphics card, and an engine without pictures is of no use.
    let shown = || files.loading().shown();
    let stop = || -> ! { crash(link, card.find_trouble().unwrap_or_else(mistake), shown()) };
    let (copied, pictures) = channel();
    let (signals, watched) = channel();
    files.loading().tell_watch(signals.clone());
    thread::scope(|scope| {
        // This ends the watch, so it goes before the scope waits for that.
        let _working = Working(signals);
        let hand_over = move || {
            let work =
                AssertUnwindSafe(|| picture::hand_over(&device, &pictures, |it| link.show(it)));
            match panic::catch_unwind(work) {
                Ok(Ok(())) => {}
                Ok(Err(why)) => crash(link, why, shown()),
                Err(_) => stop(),
            }
        };
        let watch = move || {
            if let Some((why, scene)) = watch::watch(link, files.loading(), &watched) {
                crash(link, why, scene);
            }
        };
        let (panics, _listening) = Panics::listen();
        let card = &card;
        let listen = move || {
            while let Some(panic) = panics.next() {
                // Any other one may be caught, such as one in the reader of a file.
                if let Some(why) = card.find_trouble() {
                    crash(link, why, shown());
                }
                panic.go_on();
            }
        };
        let named = |name: &str| thread::Builder::new().name(name.to_owned());
        let started = named("pictures").spawn_scoped(scope, hand_over);
        let started = started.and_then(|_| named("watch").spawn_scoped(scope, watch));
        let started = started.and_then(|_| named(LISTENS).spawn_scoped(scope, listen));
        if let Err(error) = started {
            let problem = format!("The system gives the engine no thread: {error}");
            let trouble = Trouble::new(ReasonCode::SystemRefused, problem);
            return Ended::Broken(trouble.with(&error.to_string()));
        }
        // It stays until the app heard what broke. With it the open questions go, and the app would take their end for
        // an answer of an engine that goes on.
        let mut app = None;
        let worked = panic::catch_unwind(AssertUnwindSafe(|| {
            let software = graphics.is_software();
            let longest_side = graphics.longest_side();
            let is_of_qualcomm = graphics.is_of_qualcomm();
            let app = app.insert(plugins::app(
                graphics.into_creation(),
                copied,
                files.clone(),
                more,
            ));
            if is_of_qualcomm {
                app.add_plugins(ByTheProcessor);
            }
            files.tell_main_loop(link.handle());
            files.tell_longest_side(longest_side);
            if software {
                app.world_mut().resource_mut::<Problems>().add(
                    None,
                    Trouble::new(
                        ReasonCode::DrawnByTheProcessor,
                        "No graphics card or driver was found, so the processor draws the view. \
                         That is slow.",
                    ),
                );
            }
            app.finish();
            app.cleanup();
            let main_loop = link.handle();
            card.start(move || main_loop.wake());
            pace::work(app, link, card)
        }));
        match worked {
            Ok(Ended::Broken(why)) => crash(link, why, shown()),
            Ok(ended) => ended,
            Err(_) => stop(),
        }
    })
}

fn mistake() -> Trouble {
    Trouble::new(
        ReasonCode::EngineBroke,
        "The engine has a mistake and stopped.",
    )
}

/// Stops the watch when it is dropped.
struct Working(Sender<Signal>);

impl Drop for Working {
    fn drop(&mut self) {
        drop(self.0.send(Signal::Stop));
    }
}

/// Names the scene, but not for a shader that the driver refused without a reason. The app leaves a
/// scene closed that it hears of here.
fn last_words(why: Trouble, scene: Option<PathInProject>) -> Event {
    let scene = scene.filter(|_| !why.is(ReasonCode::ShaderRefused));
    why.into_event(scene.clone(), scene)
}

/// Tells the app what happened, and ends the process while the connection is still open.
///
/// Dropping the link would say goodbye, and the app would take that for a good end. The scene is
/// the one in the view, or the one that is to blame.
fn crash(link: &Link, why: Trouble, scene: Option<PathInProject>) -> ! {
    // The text can name files of the project, and the app keeps this line in its log.
    error!(?why, "the engine stops");
    if link.tell(last_words(why, scene)).is_ok() && !link.flush(LAST_WORDS) {
        warn!("the app does not hear why");
    }
    #[expect(
        clippy::exit,
        reason = "a return would drop the link, which says goodbye"
    )]
    process::exit(CRASHED)
}

#[cfg(test)]
pub(crate) mod tests {
    use wrensmith_link::message::{Event, PathInProject, ReasonCode};

    use super::{BEVY, last_words};
    pub(crate) use crate::start::graphics::tests::open_card;
    use wrensmith_link::Trouble;

    #[test]
    fn a_shader_that_the_driver_refuses_names_no_scene() {
        for (code, names) in [
            (ReasonCode::ShaderRefused, false),
            (ReasonCode::GraphicsMemoryFull, true),
        ] {
            let shown = PathInProject::try_from("a.bsn".to_owned()).ok();
            assert!(shown.is_some());
            let event = last_words(Trouble::new(code, "why"), shown);
            let Event::Problem { file, scene, .. } = event else {
                panic!("{event:?}");
            };
            assert_eq!(
                (file.is_some(), scene.is_some()),
                (names, names),
                "{code:?}"
            );
        }
    }

    #[test]
    fn the_engine_names_the_bevy_that_it_is_built_with() {
        let lock = include_str!("../../../../Cargo.lock");
        assert!(lock.contains(&format!("name = \"bevy\"\nversion = \"{BEVY}\"\n")));
    }
}
