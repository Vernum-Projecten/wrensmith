// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The desk of the app with the real engine, which can end at any moment.

use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tempfile::TempDir;
use wrensmith_desk::{Desk, DragView, News, Project as Opened, ProjectNews, Unsaved};
use wrensmith_link::app::{Engine, Picture};
use wrensmith_link::message::{
    Button, CameraMove, CameraStand, ChangeView, EditScene, GroupThings, HandleSpace, HandleTool,
    Input, InputNumber, ListSteps, ListThings, LoadScene, MoveCamera, MoveThings, OpenProject,
    Position, ReadTree, SaveScene, SceneAuthor, SceneCommand, SceneEdit, Select, SelectHow,
    SelectWhat, ThingHolder, ThingMove, ThingNumber, Undo, UngroupThings, ViewChange,
};

use crate::ENGINE;
use crate::app_side::{
    Outcome, Process, QUIET, Running, let_in, pixel, pointer, start, view, wait_until,
};
use crate::ending::{LIFTED, start_part};
use crate::project::{Project, deep_scene, scene, write_cube};
use crate::tools::two_cubes_text;

pub(crate) const SCENE: &str = "assets/a.bsn";

/// Much longer than anything here takes.
pub(crate) const LONG: Duration = Duration::from_secs(60);

/// The arrow to the right of the right cube, and a place on that cube which it leaves when it moves.
const ARROW: (f32, f32) = (470.0, 200.0);
const LEFT: (u32, u32) = (392, 185);

/// A place on the left cube, as far from the middle as `LEFT`.
const ON_THE_LEFT_CUBE: (u32, u32) = (248, 185);

/// The app with its desk, without a window.
pub(crate) struct App {
    pub(crate) files: Project,
    pub(crate) opened: Opened,
    pub(crate) news: ProjectNews,
    desk: Desk,
    _recovery: TempDir,
}

/// An engine that draws for the desk.
pub(crate) struct Drawing {
    pub(crate) engine: Arc<Engine>,
    pub(crate) process: Process,
}

impl App {
    pub(crate) fn with(text: &str) -> Outcome<Self> {
        let files = Project::new()?;
        write_cube(&files.path("assets"), [0.1, 0.1, 0.6])?;
        files.write(SCENE, text)?;
        Self::open(files)
    }

    /// Opens a project that has a scene already.
    pub(crate) fn open(files: Project) -> Outcome<Self> {
        let recovery = tempfile::tempdir()?;
        let desk = Desk::open(Some(recovery.path().to_owned()))?;
        let (opened, news) = desk.open_project(files.trusted()?, Unsaved::Keep).wait()?;
        opened
            .ask(LoadScene {
                scene: scene(SCENE),
            })
            .wait()?;
        Ok(Self {
            files,
            opened,
            news,
            desk,
            _recovery: recovery,
        })
    }

    /// Starts an engine for the scene in front.
    pub(crate) fn draws(&self) -> Outcome<Drawing> {
        self.draws_with(start(ENGINE)?)
    }

    fn draws_with(&self, running: Running) -> Outcome<Drawing> {
        let Running {
            engine, process, ..
        } = running;
        let engine = Arc::new(engine);
        engine.input(view(640, 400, 1.0));
        let open = OpenProject {
            folder: self.files.trusted()?,
        };
        engine.ask(open, LONG).wait()?;
        self.opened.draw_with(Some(Arc::clone(&engine)));
        Ok(Drawing { engine, process })
    }

    pub(crate) fn wait_for_view(&self) -> Outcome {
        wait_until("the scene in the view", || {
            let mut news = std::iter::from_fn(|| self.news.now());
            Ok(news.any(|news| matches!(news, News::InView { .. })))
        })
    }

    fn steps(&self) -> Outcome<u32> {
        let question = ListSteps {
            scene: scene(SCENE),
            from: 0,
            most: 0,
        };
        Ok(self.opened.ask(question).wait()?.all)
    }

    pub(crate) fn undo(&self) -> Outcome {
        let scene = scene(SCENE);
        self.opened.ask(Undo { scene }).wait()?;
        Ok(())
    }

    /// Saves the scene and returns what the file has then.
    pub(crate) fn save(&self) -> Outcome<String> {
        let scene = scene(SCENE);
        self.opened.ask(SaveScene { scene }).wait()?;
        Ok(std::fs::read_to_string(self.files.path(SCENE))?)
    }

    /// Waits for news of a drag that moved something.
    fn wait_for_drag(&self) -> Outcome<DragView> {
        let found = RefCell::new(None);
        wait_until("news of the drag", || {
            if let Some(view) = self.news.dragged() {
                *found.borrow_mut() = Some(view);
            }
            Ok(found.borrow().is_some())
        })?;
        Ok(found.take().ok_or("a drag")?)
    }
}

impl Drawing {
    /// Looks at both cubes from the front.
    fn look(&self) -> Outcome {
        let place = |x, y, z| Position::new(x, y, z).ok_or("a place");
        let to = CameraMove::Stand(CameraStand {
            at: place(0.0, 0.0, 8.0)?,
            target: place(0.0, 0.0, 0.0)?,
        });
        self.engine.ask(MoveCamera { to, number: 0 }, LONG).wait()?;
        // The camera needs a moment for its way, and nobody can grab what is not there yet.
        std::thread::sleep(Duration::from_secs(1));
        Ok(())
    }

    /// Selects the right cube, with the arrows around it.
    fn select(&self) -> Outcome {
        self.look()?;
        let changes = vec![ViewChange::Tool(HandleTool::Move)];
        self.engine
            .ask(ChangeView { changes, number: 0 }, LONG)
            .wait()?;
        let question = Select {
            scene: scene(SCENE),
            what: SelectWhat::Things(vec![ThingNumber(2)]),
            how: SelectHow::Only,
        };
        self.engine.ask(question, LONG).wait()?;
        self.wait_for(LEFT, "the right cube", is_blue)?;
        let there = self.engine.input(pointer(ARROW.0, ARROW.1));
        self.wait_for_input(there)
    }

    /// Presses the button on the arrow, and moves the pointer to the right.
    fn begin(&self, app: &App) -> Outcome<InputNumber> {
        self.begin_with(app, false)
    }

    fn begin_with(&self, app: &App, copies: bool) -> Outcome<InputNumber> {
        let press = self.engine.input(button(true));
        app.opened.drag_begins(press, copies);
        self.wait_for_input(press)?;
        for step in 1..=12_u8 {
            let to = pointer(ARROW.0 + 5.0 * f32::from(step), ARROW.1);
            let moved = self.engine.input(to);
            self.wait_for_input(moved)?;
        }
        Ok(press)
    }

    pub(crate) fn wait_for_input(&self, input: InputNumber) -> Outcome {
        self.picture_of(input).map(drop)
    }

    /// Waits for a picture that shows an input.
    pub(crate) fn picture_of(&self, input: InputNumber) -> Outcome<Picture> {
        let found = RefCell::new(None);
        wait_until("a picture of the input", || {
            let picture = self.engine.picture();
            let picture = picture.filter(|picture| picture.input() >= input);
            let is_there = picture.is_some();
            *found.borrow_mut() = picture;
            Ok(is_there)
        })?;
        Ok(found.take().ok_or("a picture")?)
    }

    /// Waits until no picture comes any more.
    pub(crate) fn settle(&self) -> Outcome {
        let quiet = Cell::new(Instant::now());
        wait_until("the end of the pictures", || {
            if self.engine.picture().is_some() {
                quiet.set(Instant::now());
            }
            Ok(quiet.get().elapsed() > QUIET)
        })
    }

    /// Waits until a place in the view looks like this.
    pub(crate) fn wait_for(
        &self,
        (x, y): (u32, u32),
        what: &str,
        is_so: fn([u8; 3]) -> bool,
    ) -> Outcome {
        wait_until(what, || {
            // A view that rests sends none by itself.
            let size = self.engine.input(view(640, 400, 1.0));
            let picture = self.picture_of(size)?;
            Ok(is_so(pixel(&picture, x, y)))
        })
    }
}

pub(crate) const fn button(down: bool) -> Input {
    let button = Button::Left;
    Input::Button { button, down }
}

pub(crate) fn is_blue([red, _, blue]: [u8; 3]) -> bool {
    blue > red.saturating_add(20)
}

pub(crate) fn is_not_blue(colour: [u8; 3]) -> bool {
    !is_blue(colour)
}

#[test]
fn a_drag_in_the_view_is_an_edit_of_the_app() -> Outcome {
    let text = two_cubes_text();
    let app = App::with(&text)?;
    let drawing = app.draws()?;
    app.wait_for_view()?;
    drawing.select()?;
    let press = drawing.begin(&app)?;
    let dragged = app.wait_for_drag()?;
    assert_eq!(dragged.places.len(), 1);
    assert_eq!(app.steps()?, 0, "it is no edit yet");
    drawing.engine.input(button(false));
    app.opened.let_go(press);
    wait_until("the edit", || Ok(app.steps()? == 1))?;
    let saved = app.save()?;
    assert_ne!(saved, text);
    // It is still there after the engine heard of the end.
    std::thread::sleep(Duration::from_millis(300));
    drawing.wait_for(LEFT, "the cube further to the right", is_not_blue)?;
    app.undo()?;
    drawing.wait_for(LEFT, "the cube where it was", is_blue)?;
    assert_eq!(app.save()?, text);
    Ok(())
}

/// The person edits the thing that the game holds elsewhere, and drags another one.
#[test]
fn what_a_system_of_a_game_moves_is_never_in_the_file() -> Outcome {
    let text = two_cubes_text();
    let app = App::with(&text)?;
    let drawing = app.draws_with(let_in(start_part("moves things", |_| {})?)?)?;
    app.wait_for_view()?;
    drawing.select()?;
    let is_lifted = || {
        let what = "the left cube where the game has it";
        drawing.wait_for(ON_THE_LEFT_CUBE, what, is_not_blue)
    };
    is_lifted()?;
    // The desk asks the engine where the thing stands.
    let edit = MoveThings {
        scene: scene(SCENE),
        things: vec![ThingNumber(1)],
        by: ThingMove::Move(Position::new(0.25, 0.0, 0.0).ok_or("a way")?),
        space: HandleSpace::World,
        author: SceneAuthor::Person,
        gesture: None,
    };
    app.opened.ask(edit).wait()?;
    let edited = text.replacen("x: -1.5", "x: -1.25", 1);
    assert_ne!(edited, text);
    assert_eq!(app.save()?, edited);
    is_lifted()?;

    let press = drawing.begin(&app)?;
    app.wait_for_drag()?;
    drawing.engine.input(button(false));
    app.opened.let_go(press);
    wait_until("the edit of the drag", || Ok(app.steps()? == 2))?;
    let saved = app.save()?;
    is_lifted()?;
    let (before, after): (Vec<_>, Vec<_>) =
        (edited.split("--").collect(), saved.split("--").collect());
    assert_eq!(after.len(), 3);
    assert_eq!((before[0], before[2]), (after[0], after[2]));
    assert_ne!(before[1], after[1]);
    assert!(after[1].contains("y: 0.0, z: 0.0"), "{saved}");
    assert!(!saved.contains(&LIFTED.to_string()), "{saved}");
    app.undo()?;
    app.undo()?;
    assert_eq!(app.save()?, text);
    Ok(())
}

#[test]
fn a_drag_with_copies_is_one_step_and_the_first_one_stays() -> Outcome {
    let text = two_cubes_text();
    let app = App::with(&text)?;
    let drawing = app.draws()?;
    app.wait_for_view()?;
    drawing.select()?;
    let press = drawing.begin_with(&app, true)?;
    let dragged = app.wait_for_drag()?;
    assert_eq!(dragged.places.len(), 1);
    assert_ne!(dragged.places[0].thing, ThingNumber(2), "it is the copy");
    drawing.engine.input(button(false));
    app.opened.let_go(press);
    wait_until("the end of the drag", || {
        let mut news = std::iter::from_fn(|| app.news.now());
        Ok(news.any(|news| news == News::DragOver))
    })?;
    assert_eq!(app.steps()?, 1);
    drawing.wait_for(LEFT, "the first cube in its place", is_blue)?;
    let saved = app.save()?;
    assert_eq!(
        saved.matches("cube.gltf").count(),
        text.matches("cube.gltf").count() + 1
    );
    app.undo()?;
    assert_eq!(app.save()?, text);
    Ok(())
}

#[test]
fn an_engine_that_ends_in_a_drag_loses_nothing() -> Outcome {
    let text = two_cubes_text();
    let app = App::with(&text)?;
    let mut drawing = app.draws()?;
    app.wait_for_view()?;
    drawing.select()?;
    drawing.begin(&app)?;
    app.wait_for_drag()?;
    drawing.process.kill()?;
    wait_until("the edit of the drag", || Ok(app.steps()? == 1))?;
    let after = app.save()?;
    assert_ne!(after, text);
    let next = app.draws()?;
    app.wait_for_view()?;
    next.look()?;
    next.wait_for(LEFT, "the cube further to the right", is_not_blue)?;
    app.undo()?;
    next.wait_for(LEFT, "the cube where it was", is_blue)?;
    assert_eq!(app.save()?, text);
    Ok(())
}

/// It ends while the scene is on its way, while the app edits, and in the middle of a save.
#[test]
fn an_engine_can_end_at_any_moment() -> Outcome {
    let app = App::with(&deep_scene(1000)?)?;
    let things = |app: &App| -> Outcome<Vec<ThingNumber>> {
        let question = ListThings {
            scene: scene(SCENE),
            of: ThingHolder::Top,
            from: 0,
            most: 1,
        };
        let things = app.opened.ask(question).wait()?.things;
        Ok(things.into_iter().map(|thing| thing.thing).collect())
    };
    let first = things(&app)?;
    let mut expected = 0;
    for wait in [0, 5, 40, 200] {
        let mut drawing = app.draws()?;
        std::thread::sleep(Duration::from_millis(wait));
        let things = first.clone();
        let command = SceneCommand {
            name: None,
            author: SceneAuthor::Person,
            edits: vec![SceneEdit::Duplicate { things }],
            gesture: None,
        };
        let edit = EditScene {
            scene: scene(SCENE),
            command,
        };
        let edited = app.opened.ask(edit);
        let saved = app.opened.ask(SaveScene {
            scene: scene(SCENE),
        });
        drawing.process.kill()?;
        edited.wait()?;
        saved.wait()?;
        expected += 1;
        assert_eq!(app.steps()?, expected);
    }
    let _whole = app.draws()?;
    app.wait_for_view()?;
    let began = Instant::now();
    app.desk.close().wait()?;
    assert!(began.elapsed() < Duration::from_secs(10));
    Ok(())
}

/// The ship is turned a quarter to the left and twice as large, so its own places are others than those of the world.
#[test]
fn a_group_in_a_turned_and_larger_thing_moves_nothing() -> Outcome {
    let at = |x: f32, y: f32, z: f32, more: &str| {
        format!(
            "bevy_transform::components::transform::Transform {{ translation: glam::Vec3 \
             {{ x: {x:?}, y: {y:?}, z: {z:?} }}{more} }}"
        )
    };
    let turned = ", rotation: glam::Quat { x: 0.0, y: 0.70710677, z: 0.0, w: 0.70710677 }, \
                  scale: glam::Vec3 { x: 2.0, y: 2.0, z: 2.0 }";
    let children = "bevy_ecs::hierarchy::Children";
    let text = format!(
        "#Ship {} {children} [\n#Mast {} {children} [\n#Flag {}\n]\n]\n--\n#Buoy {}\n",
        at(1.0, 0.0, 0.0, turned),
        at(1.0, 0.0, 0.0, ""),
        at(0.0, 1.0, 0.0, ""),
        at(5.0, 0.0, 0.0, ""),
    );
    let app = App::with(&text)?;
    let _drawing = app.draws()?;
    app.wait_for_view()?;
    let question = ReadTree {
        scene: scene(SCENE),
    };
    let rows = app.opened.ask(question).wait()?;
    let [_, mast, _, buoy] = &rows[..] else {
        return Err("four things".into());
    };
    let (mast, buoy) = (mast.info.thing, buoy.info.thing);
    let author = SceneAuthor::Person;
    let group = GroupThings {
        scene: scene(SCENE),
        things: vec![mast, buoy],
        author: author.clone(),
    };
    let edited = app.opened.ask(group).wait()?;
    let saved = app.save()?;
    let has = |saved: &str, name: &str, place: &str| {
        let line = saved.split('#').find(|part| part.starts_with(name));
        line.is_some_and(|line| line.contains(place))
    };
    assert!(has(&saved, "Group", "x: 0.5, y: 0.0, z: 1.0"), "{saved}");
    assert!(has(&saved, "Mast", "x: 0.5, y: 0.0, z: -1.0"), "{saved}");
    assert!(has(&saved, "Flag", "x: 0.0, y: 1.0, z: 0.0"), "{saved}");
    let [group] = edited.things[..] else {
        return Err("one group".into());
    };
    let ungroup = UngroupThings {
        scene: scene(SCENE),
        group,
        author,
    };
    let edited = app.opened.ask(ungroup).wait()?;
    assert_eq!((edited.things, edited.notes), (vec![mast, buoy], vec![]));
    let saved = app.save()?;
    assert!(has(&saved, "Mast", "x: 1.0, y: 0.0, z: 0.0"), "{saved}");
    assert!(has(&saved, "Buoy", "x: 0.0, y: 0.0, z: 2.0"), "{saved}");
    app.undo()?;
    app.undo()?;
    assert_eq!(app.save()?, text);
    Ok(())
}
