// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The window "Add": what a person can put into the scene in the view. It comes where they look.

mod another;
mod browse;
mod draw;
mod files;
mod lately;
mod pictures;
#[cfg(test)]
mod tests;
mod things;

use std::cell::Cell;
use std::collections::BTreeSet;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt;
use gpui_kit::base::actions::Confirm;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::notification::NotificationType;
use gpui_kit::component::{ActiveTheme, h_flex, v_flex};
use gpui_kit::{
    Action, AnyElement, App, AppContext, AsyncApp, Div, Entity, FocusHandle, FutureExt, Global,
    Hsla, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, Task, WeakEntity,
    Window, WindowId, actions, div,
};
use wrensmith_link::app::Engine as Link;
use wrensmith_link::message::{
    Amount, EditScene, FindGround, ListThings, PathInProject, Position, ReadView, SceneAuthor,
    SceneCommand, SceneEdit, SceneText, Select, SelectHow, SelectWhat, ThingHolder, ThingNumber,
    ThingPlace, ViewState,
};
use wrensmith_project::{scenes, shapes};

use super::commands::has_scene;
use super::look::Missing;
use super::parts::sky;
use super::reasons;
use super::report::{Change, Changes};
use crate::language::Text;
use crate::menus::{self, MenuName, Menus, Place};
use crate::messages::{self, Message, Topic, words};
use crate::pieces::{button, spoken, text};
use crate::project::Project;
use crate::theme::TextSizes;
use crate::{tasks, tools};
pub(super) use another::choose_another;
pub(crate) use files::about;
use files::{File, Shelf};
use things::{Ground, Group, Thing};
pub(super) use things::{cube, material};

actions!(
    scene,
    [
        /// Shows what a person can add to the scene in the view.
        Add,
        /// The same for the place of a right click in the view. It is only in the menu of that click.
        AddHere,
    ]
);

/// How long the view has for an answer. Without one, the thing comes to the middle of the scene.
pub(super) const ANSWERS: Duration = Duration::from_secs(2);

/// How long the window waits for what was used before.
const LATELY: Duration = Duration::from_millis(500);

/// The most things that the desk names at once.
const MOST: u32 = 1000;

pub(crate) fn add_items(menus: &mut Menus) {
    menus.item_with_keys(
        Place(MenuName::Add, 10, 10),
        Text::new("add.command"),
        Add,
        "mod-shift-a",
    );
}

/// Says why the command can do nothing now.
pub(crate) fn why_not(action: &dyn Action, project: &Entity<Project>, cx: &App) -> Option<Text> {
    (action.partial_eq(&Add) && !has_scene(project, cx)).then(|| Text::new("scene.no_scene"))
}

/// Lets a window hear the command while a scene is in the view.
pub(crate) fn handle<E: InteractiveElement>(element: E, project: &Entity<Project>, cx: &App) -> E {
    if !has_scene(project, cx) {
        return element;
    }
    let project = project.clone();
    element.on_action(move |_: &Add, window, cx| {
        let project = project.clone();
        menus::close_open(window, cx, move |window, cx| {
            open(&project, None, window, cx);
        });
    })
}

/// The windows whose list waits for the view.
#[derive(Default)]
struct OnItsWay(BTreeSet<WindowId>);

impl Global for OnItsWay {}

/// What a person can add.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Chosen {
    Thing(Thing),
    File(File),
    /// Only a place, for others to go into.
    Empty,
    /// A camera for a scene without depth.
    FlatCamera,
}

impl Chosen {
    /// Returns its whole name. A file has its path, which also tells two files with one name apart.
    fn name(&self) -> SharedString {
        match self {
            Self::Thing(thing) => thing.name().into(),
            Self::File(file) => file.label(),
            Self::Empty => Text::new("add.empty_thing").into(),
            Self::FlatCamera => Thing::Camera.name().into(),
        }
    }

    /// Returns what stands below its picture.
    fn short_name(&self) -> SharedString {
        match self {
            Self::File(file) => file.short_label(),
            _ => self.name(),
        }
    }

    const fn icon(&self) -> IconName {
        match self {
            Self::Thing(thing) => thing.icon(),
            Self::File(file) => file.icon(),
            Self::Empty => IconName::Box,
            Self::FlatCamera => Thing::Camera.icon(),
        }
    }

    /// Returns the colour of its icon, which is the one of the tree.
    fn colour(&self, cx: &App) -> Hsla {
        match self {
            Self::Thing(thing) => thing.group().colour(cx),
            Self::File(_) => cx.theme().blue,
            Self::Empty => Group::Others.colour(cx),
            Self::FlatCamera => Group::Cameras.colour(cx),
        }
    }

    /// Returns where it goes: on what stands there already, or on the ground.
    fn place(&self, target: &Target) -> Ground {
        let stands = match self {
            Self::Thing(thing) => thing.stands(),
            Self::File(_) | Self::Empty => true,
            Self::FlatCamera => false,
        };
        let height = target.height.get().filter(|_| stands);
        height.map_or(target.ground, |height| target.ground.at_height(height))
    }

    /// Writes it as in a scene file. Only a camera needs to know of another one.
    fn written(&self, on: Ground, has_camera: bool) -> SceneText {
        match self {
            Self::Thing(thing) => thing.written(on, has_camera),
            Self::File(file) => file.written(on),
            Self::Empty => things::empty(on),
            Self::FlatCamera => "bevy_camera::components::Camera2d".into(),
        }
    }
}

/// Writes a sun for a scene that has none. Only its direction counts.
pub(super) fn sun() -> SceneText {
    Thing::Sun.written(Ground::default(), false)
}

/// Where a new thing goes.
struct Target {
    /// The window can close while the disk works.
    project: WeakEntity<Project>,
    scene: PathInProject,
    link: Option<Arc<Link>>,
    ground: Ground,
    /// How high something stands there, once the engine said so. Nobody waits for it.
    height: Height,
}

type Height = Rc<Cell<Option<f32>>>;

/// Asks the engine on what something new stands in the middle of the view.
fn ask_for_height(
    link: &Arc<Link>,
    scene: &PathInProject,
    view: &ViewState,
    cx: &AsyncApp,
) -> Height {
    let height = Height::default();
    let place = Ground::where_it_meets(view.camera).filter(|_| !view.is_flat);
    if let Some(at) = place.and_then(Option::from) {
        let scene = scene.clone();
        let (found, tells) = (link.ask(FindGround { scene, at }, ANSWERS), height.clone());
        cx.spawn(async move |_| {
            if let Ok(found) = found.await {
                tells.set(found.height.map(Amount::get));
            }
        })
        .detach();
    }
    height
}

/// Opens the window for the place of a click, once the engine knows it.
pub(super) fn open_here(
    project: &Entity<Project>,
    clicked: Option<Task<Option<Position>>>,
    window: &mut Window,
    cx: &mut App,
) {
    let project = project.clone();
    menus::close_open(window, cx, move |window, cx| {
        open(&project, clicked, window, cx);
    });
}

fn open(
    project: &Entity<Project>,
    clicked: Option<Task<Option<Position>>>,
    window: &mut Window,
    cx: &mut App,
) {
    let engine = project.read(cx).engine().read(cx);
    let Some(scene) = engine.scene_in_view().cloned() else {
        return;
    };
    let link = engine.link();
    let id = window.window_handle().window_id();
    if !cx.default_global::<OnItsWay>().0.insert(id) {
        return;
    }
    let view = link.as_ref().map(|link| link.ask(ReadView {}, ANSWERS));
    let files = look_for_files(project, &scene, cx);
    let engine = project.read(cx).engine().downgrade();
    let lately = lately::read(project.read(cx).game_folder(), scene.clone(), cx);
    let project = project.downgrade();
    window
        .spawn(cx, async move |cx| {
            let view = match view {
                Some(view) => view.await.ok(),
                None => None,
            };
            // Nothing is there, such as in the sky, or the view gave no answer.
            let clicked = match clicked {
                Some(clicked) => clicked.await,
                None => None,
            };
            let height = match (&link, &view) {
                _ if clicked.is_some() => Height::default(),
                (Some(link), Some(view)) => ask_for_height(link, &scene, view, cx),
                _ => Height::default(),
            };
            let clock = cx.background_executor().clone();
            // A disk that gives no answer does not keep the window away.
            let lately = lately.with_timeout(LATELY, &clock).await;
            // Fails when the window closed in the meantime.
            drop(cx.update(|window, cx| {
                cx.default_global::<OnItsWay>().0.remove(&id);
                let target = Target {
                    project,
                    scene,
                    link,
                    ground: match (clicked, view) {
                        (Some(place), _) => place.into(),
                        (None, Some(view)) => Ground::in_view(&view),
                        (None, None) => Ground::default(),
                    },
                    height,
                };
                let offer = browse::Offer {
                    engine,
                    files,
                    lately: lately.unwrap_or_default(),
                    is_flat: view.is_some_and(|view| view.is_flat),
                    is_here: clicked.is_some(),
                };
                let target = Rc::new(target);
                let then = move |chosen, window: &mut Window, cx: &mut App| {
                    choose(chosen, &target, window, cx);
                };
                browse::show(Rc::new(then), offer, window, cx);
            }));
        })
        .detach();
}

/// Looks for the files of a game. A large project takes some time, so a list shows them when they are there.
fn look_for_files(project: &Entity<Project>, scene: &PathInProject, cx: &mut App) -> Entity<Shelf> {
    let game = project.read(cx).game_folder();
    cx.new(|cx| {
        let mut shelf = Shelf::new(game, scene.clone());
        shelf.look(cx);
        shelf
    })
}

/// Says below the window what is known about the files, with a button for another look. `field` gets the focus when that
/// button goes. When all files are known, only a screen reader hears it.
fn about_files(files: &Entity<Shelf>, field: &FocusHandle, cx: &App) -> AnyElement {
    let shelf = files.read(cx);
    let missing = shelf.found.as_ref().map(|found| found.missing);
    let words = match missing {
        None => Some(Text::new("add.looks")),
        Some(missing) => missing.map(|missing| files::about(Some(missing))),
    };
    let news = spoken("files-news", shelf.news.map_or_default(SharedString::from));
    let Some(words) = words else {
        return news.into_any_element();
    };
    let looks_again = matches!(missing, Some(Some(Missing::TookTooLong { .. })));
    h_flex()
        .flex_row_dir(cx)
        .flex_shrink_0()
        .flex_wrap()
        .gap_x_4()
        .gap_y_2()
        .px_4()
        .py_2()
        .border_t_1()
        .border_color(cx.theme().border)
        .text_small()
        .text_color(cx.theme().muted_foreground)
        .child(text("about-files", words).min_w_0())
        .children(looks_again.then(|| look_again(files.clone(), field, cx)))
        .child(news)
        .into_any_element()
}

/// What a list says while nothing in it fits.
fn nothing(words: Text) -> Div {
    v_flex()
        .items_center()
        .p_6()
        .text_normal()
        .child(LiveRegion::new("nothing", words))
}

/// Makes the button for another look at the files.
fn look_again(files: Entity<Shelf>, field: &FocusHandle, cx: &App) -> Div {
    let looks = files.read(cx).looks;
    let field = field.clone();
    let again = move |window: &mut Window, cx: &mut App| {
        files.update(cx, Shelf::look);
        // This button goes, and the person goes on with the list.
        field.focus(window, cx);
    };
    let presses = again.clone();
    let button = button("look-again", Text::new("opening.look_again"))
        .loading(looks)
        .on_click(move |_, window, cx| again(window, cx));
    // The list takes Enter for the chosen row, also while the button has the focus.
    div()
        .on_action(move |_: &Confirm, window, cx| presses(window, cx))
        .child(button)
}

/// Adds what a person chose in the window, and keeps it for the next time.
fn choose(chosen: Chosen, target: &Rc<Target>, window: &mut Window, cx: &mut App) {
    let Some(project) = target.project.upgrade() else {
        return;
    };
    lately::remember(&chosen, project.read(cx).game_folder(), cx);
    if matches!(chosen, Chosen::Thing(Thing::Sky)) {
        sky::add(project, target.scene.clone(), window, cx);
    } else {
        add(chosen, target, cx);
    }
}

/// Puts a thing into the scene and selects it.
fn add(chosen: Chosen, target: &Rc<Target>, cx: &mut App) {
    let Some(project) = target.project.upgrade() else {
        return;
    };
    let target = Rc::clone(target);
    let change = Change::begin(&project, &target.scene, Changes::Thing, cx);
    cx.spawn(async move |cx| add_and_select(&chosen, &target, change, cx).await)
        .detach();
}

/// The change ends with the edit, because the thing is in its scene then. The engine can need longer for the choice.
async fn add_and_select(chosen: &Chosen, target: &Target, change: Change, cx: &mut AsyncApp) {
    let added = bring_and_edit(chosen, target, &change, cx).await;
    let went = added.as_ref().map(|_| ()).map_err(Clone::clone);
    cx.update(|cx| change.end(went, cx));
    let things = match added {
        Ok(things) => things,
        Err(why) => return cx.update(|cx| tell(why, cx)),
    };
    let Some(link) = target.link.as_ref().filter(|_| !things.is_empty()) else {
        return;
    };
    let select = Select {
        scene: target.scene.clone(),
        what: SelectWhat::Things(things),
        how: SelectHow::Only,
    };
    if let Err(error) = link.ask(select, ANSWERS).await {
        tracing::debug!(%error, "the new thing is not selected");
    }
}

/// Puts the file with our shapes into the project when it is not there.
pub(super) async fn bring_shapes(
    project: &WeakEntity<Project>,
    _for: &Change,
    cx: &AsyncApp,
) -> Result<(), Text> {
    let place = project.read_with(cx, |project, _| {
        Some((project.trusted()?.root().clone(), project.game_folder()?))
    });
    let brought = match place {
        Ok(Some((root, game))) => {
            let disk = cx.update(|cx| tools::disk(cx));
            let bring = move || {
                disk.begins();
                shapes::bring(&root, &game.join(Path::new(scenes::ASSETS)))
            };
            cx.update(|cx| tasks::on_own_thread("shapes", bring, cx))
                .await
        }
        _ => return Err(Text::new("add.failed.scene")),
    };
    if let Err(error) = brought {
        tracing::warn!(%error, "the shapes did not get into the project");
        return Err(Text::new("add.failed.file"));
    }
    Ok(())
}

pub(super) fn tell(why: SharedString, cx: &mut App) {
    let message = Message {
        topic: Topic::NotAdded,
        kind: NotificationType::Error,
        title: words(Text::new("add.failed.title")),
        lines: vec![Rc::new(move || why.clone())],
        offers: Vec::new(),
        on_close: None,
    };
    messages::show(message, cx);
}

/// Puts a camera where the person looks, for a part that belongs on one.
pub(super) async fn add_camera(project: Entity<Project>, scene: PathInProject, cx: &mut AsyncApp) {
    let change = cx.update(|cx| Change::begin(&project, &scene, Changes::Thing, cx));
    let link = project.read_with(cx, |project, cx| project.engine().read(cx).link());
    let view = match &link {
        Some(link) => link.ask(ReadView {}, ANSWERS).await.ok(),
        None => None,
    };
    let is_flat = view.as_ref().is_some_and(|view| view.is_flat);
    let target = Target {
        project: project.downgrade(),
        scene,
        link,
        ground: view.map_or_else(Ground::default, |view| Ground::in_view(&view)),
        height: Height::default(),
    };
    let camera = if is_flat {
        Chosen::FlatCamera
    } else {
        Chosen::Thing(Thing::Camera)
    };
    add_and_select(&camera, &target, change, cx).await;
}

/// Returns the new things, or why it did not work.
async fn bring_and_edit(
    chosen: &Chosen,
    target: &Target,
    change: &Change,
    cx: &AsyncApp,
) -> Result<Vec<ThingNumber>, SharedString> {
    if matches!(chosen, Chosen::Thing(thing) if thing.needs_shapes()) {
        bring_shapes(&target.project, change, cx).await?;
    }
    let opened = target
        .project
        .read_with(cx, |project, cx| project.engine().read(cx).scenes().clone());
    let Ok(opened) = opened else {
        // The window closed in the meantime.
        return Ok(Vec::new());
    };
    let scene = || target.scene.clone();
    let there = opened.read_with(cx, |opened, _| {
        opened.ask(ListThings {
            scene: scene(),
            of: ThingHolder::Top,
            from: 0,
            most: MOST,
        })
    });
    let has_camera = match there {
        Some(there) => there.answer().await.is_ok_and(|there| {
            let mut things = there.things.iter();
            things.any(|one| things::is_camera(&one.parts))
        }),
        None => false,
    };
    let mut things = chosen
        .written(chosen.place(target), has_camera)
        .into_string();
    if matches!(chosen, Chosen::Thing(Thing::Camera))
        && let Some(project) = target.project.upgrade()
    {
        let more = sky::with_new_camera(&project, &target.scene, cx).await;
        things = format!("{things} {more}");
    }
    let edit = SceneEdit::Add {
        place: ThingPlace::LastIn(ThingHolder::Top),
        things: things.trim_end().into(),
    };
    let edited = opened.read_with(cx, |opened, _| {
        opened.ask(EditScene {
            scene: scene(),
            command: SceneCommand {
                name: None,
                author: SceneAuthor::Person,
                edits: vec![edit],
                gesture: None,
            },
        })
    });
    let Some(edited) = edited else {
        return Err(Text::new("add.failed.scene").into());
    };
    let edited = edited.answer().await;
    let edited = edited.map_err(|error| reasons::not_changed(&error))?;
    Ok(edited.things)
}
