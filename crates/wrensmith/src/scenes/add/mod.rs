// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The window "Add": a list of what a person can put into the scene in the view. It comes where they look.

mod another;
mod files;
mod things;

use std::cell::Cell;
use std::collections::BTreeSet;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::base::TestSupportExt;
use gpui_kit::base::actions::Confirm;
use gpui_kit::component::command::{Command, CommandGroup, CommandItem, CommandState};
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::notification::NotificationType;
use gpui_kit::component::{ActiveTheme, Sizable, WindowExt, h_flex, v_flex};
use gpui_kit::{
    Action, App, AppContext, AsyncApp, Div, Entity, Focusable, Global, InteractiveElement,
    ParentElement, SharedString, Styled, WeakEntity, Window, WindowId, actions, div,
};
use wrensmith_link::app::Engine as Link;
use wrensmith_link::message::{
    Amount, EditScene, FindGround, ListThings, PathInProject, ReadView, SceneAuthor, SceneCommand,
    SceneEdit, SceneText, Select, SelectHow, SelectWhat, ThingHolder, ThingNumber, ThingPlace,
    ViewState,
};
use wrensmith_project::{scenes, shapes};

use super::commands::has_scene;
use super::look::Missing;
use super::parts::sky;
use super::reasons;
use super::report::{Change, Changes};
use crate::language::Text;
use crate::layouts::give_back;
use crate::menus::{self, MenuName, Menus, Place};
use crate::messages::{self, Message, Topic, words};
use crate::palette;
use crate::pieces::{button, spoken, text};
use crate::project::Project;
use crate::theme::{TextSizes, scaled};
use crate::{tasks, tools};
pub(super) use another::choose_another;
use files::{File, Shelf};
use things::{Ground, Group, Thing};
pub(super) use things::{cube, material};

actions!(
    scene,
    [
        /// Shows what a person can add to the scene in the view.
        Add,
    ]
);

/// How long the view has for an answer. Without one, the thing comes to the middle of the scene.
pub(super) const ANSWERS: Duration = Duration::from_secs(2);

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
        menus::close_open(window, cx, move |window, cx| open(&project, window, cx));
    })
}

/// The windows whose list waits for the view.
#[derive(Default)]
struct OnItsWay(BTreeSet<WindowId>);

impl Global for OnItsWay {}

/// What a person chose.
enum Chosen {
    Thing(Thing),
    File(File),
    /// A camera for a scene without depth.
    FlatCamera,
}

impl Chosen {
    /// Returns where it goes: on what stands there already, or on the ground.
    fn place(&self, target: &Target) -> Ground {
        let stands = match self {
            Self::Thing(thing) => thing.stands(),
            Self::File(_) => true,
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

fn open(project: &Entity<Project>, window: &mut Window, cx: &mut App) {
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
    let project = project.downgrade();
    window
        .spawn(cx, async move |cx| {
            let view = match view {
                Some(view) => view.await.ok(),
                None => None,
            };
            let height = match (&link, &view) {
                (Some(link), Some(view)) => ask_for_height(link, &scene, view, cx),
                _ => Height::default(),
            };
            // Fails when the window closed in the meantime.
            drop(cx.update(|window, cx| {
                cx.default_global::<OnItsWay>().0.remove(&id);
                let target = Target {
                    project,
                    scene,
                    link,
                    ground: view.map_or_else(Ground::default, |view| Ground::in_view(view.camera)),
                    height,
                };
                show(target, files, view, window, cx);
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

fn show(
    target: Target,
    files: Entity<Shelf>,
    view: Option<ViewState>,
    window: &mut Window,
    cx: &mut App,
) {
    // Everything in the list is for a scene with depth.
    let is_flat = view.is_some_and(|view| view.is_flat);
    let list = cx.new(|cx| CommandState::new(window, cx));
    let target = Rc::new(target);
    let state = list.clone();
    in_dialog(&list, window, cx, move |window, cx| {
        command(&state, &files, is_flat, Rc::clone(&target), window, cx)
    });
}

/// Opens a list where a person looks, and gives the focus back when it closes.
fn in_dialog(
    list: &Entity<CommandState>,
    window: &mut Window,
    cx: &mut App,
    build: impl Fn(&mut Window, &mut App) -> Command + 'static,
) {
    let (before, build) = (window.focused(cx), Rc::new(build));
    let field = list.downgrade();
    window.open_dialog(cx, move |dialog, window, cx| {
        let build = Rc::clone(&build);
        dialog
            .close_button(false)
            .on_close(give_back(before.clone()))
            .p_0()
            .width(scaled(560., cx))
            .margin_top(palette::top(window, cx))
            .content(move |content, window, cx| {
                let list = build(window, cx);
                content.child(div().id("add").test_support().child(list))
            })
    });
    // The dialog takes the focus when it is there.
    window.on_next_frame(move |window, cx| {
        if let Some(field) = field.upgrade() {
            field.focus_handle(cx).focus(window, cx);
        }
    });
}

/// Builds a list without anything in it. Below it stands what is known about the files. The two words are what it asks
/// and what Enter does.
fn list_of(
    list: &Entity<CommandState>,
    files: &Entity<Shelf>,
    is_flat: bool,
    [asks, enter]: [Text; 2],
    window: &Window,
    cx: &App,
) -> Command {
    let found = files.read(cx).found.as_ref().filter(|_| !is_flat);
    let missing = found.and_then(|found| found.missing);
    let about_files = match found {
        _ if is_flat => None,
        None => Some(Text::new("add.looks")),
        Some(_) => missing.map(|missing| files::about(Some(missing))),
    };
    let news = files.read(cx).news.map_or_default(SharedString::from);
    let looks_again = matches!(missing, Some(Missing::TookTooLong { .. })).then(|| files.clone());
    // The list keeps its line below, so that line does not keep the list.
    let field = list.downgrade();
    // What is said below the list needs room too, also with large text in a small window.
    let said = scaled(if missing.is_some() { 90. } else { 0. }, cx);
    let height = (palette::height(window, cx) - said).max(scaled(40., cx));
    Command::new(list)
        .large()
        .bordered(false)
        .rounded(cx.theme().radius_lg)
        .highlight_matches(true)
        .placeholder(asks)
        .aria_label(asks)
        .max_h(height)
        .footer(move |_, _, cx| {
            let words = [Text::new("add.arrows"), enter];
            h_flex()
                .flex_wrap()
                .gap_x_4()
                .gap_y_2()
                .px_4()
                .py_2()
                .border_t_1()
                .border_color(cx.theme().border)
                .text_small()
                .text_color(cx.theme().muted_foreground)
                .children(words.map(SharedString::from))
                .children(about_files.map(|words| text("about-files", words)))
                .children(
                    looks_again
                        .clone()
                        .map(|files| look_again(files, &field, cx)),
                )
                .child(spoken("files-news", news.clone()))
        })
}

fn items(files: &[File]) -> impl Iterator<Item = CommandItem> {
    files.iter().map(|file| {
        CommandItem::new()
            .label(file.label())
            .icon(file.icon())
            .keywords([SharedString::from(Text::new("add.from_project"))])
    })
}

/// What a list says while nothing in it fits.
fn nothing(words: Text) -> impl Fn(&CommandState, &mut Window, &mut App) -> Div {
    move |_, _, _| {
        v_flex()
            .items_center()
            .p_6()
            .text_normal()
            .child(LiveRegion::new("nothing", words))
    }
}

/// Builds the list with a heading for each group. GPUI Kit searches in it, also by the name of a group.
fn command(
    list: &Entity<CommandState>,
    files: &Entity<Shelf>,
    is_flat: bool,
    target: Rc<Target>,
    window: &Window,
    cx: &App,
) -> Command {
    let of = move |group: Group| {
        let all = Thing::ALL.into_iter();
        all.filter(move |thing| !is_flat && thing.group() == group)
    };
    let groups = Group::ALL.map(|group| {
        let items = of(group).map(|thing| {
            CommandItem::new()
                .label(thing.name())
                .icon(thing.icon())
                .keywords([SharedString::from(group.name())])
                .keywords(thing.other_names().iter().copied())
        });
        CommandGroup::new().label(group.name()).items(items)
    });
    let found = files.read(cx).found.as_ref().filter(|_| !is_flat);
    let from_project = found.map(|found| {
        CommandGroup::new()
            .label(Text::new("add.from_project"))
            .items(items(&found.all))
    });
    let files = files.clone();
    let nothing_here = if is_flat {
        Text::new("add.only_with_depth")
    } else {
        Text::new("add.nothing")
    };
    let words = [Text::new("add.placeholder"), Text::new("add.enter")];
    let command = list_of(list, &files, is_flat, words, window, cx)
        .on_confirm(move |index, window, cx| {
            let chosen = match Group::ALL.get(index.section) {
                Some(group) => of(*group).nth(index.row).map(Chosen::Thing),
                // The files stand below the groups of the app.
                None => files.read(cx).found.as_ref().and_then(|files| {
                    let file = files.all.get(index.row)?;
                    Some(Chosen::File(file.clone()))
                }),
            };
            if let Some(chosen) = chosen {
                window.close_dialog(cx);
                if matches!(chosen, Chosen::Thing(Thing::Sky)) {
                    if let Some(project) = target.project.upgrade() {
                        sky::add(project, target.scene.clone(), window, cx);
                    }
                    return;
                }
                add(chosen, &target, cx);
            }
        })
        .empty(nothing(nothing_here));
    let groups = groups.into_iter().chain(from_project);
    groups.fold(command, Command::group)
}

/// Makes the button for another look at the files.
fn look_again(files: Entity<Shelf>, field: &WeakEntity<CommandState>, cx: &App) -> Div {
    let looks = files.read(cx).looks;
    let field = field.clone();
    let again = move |window: &mut Window, cx: &mut App| {
        files.update(cx, Shelf::look);
        // This button goes, and the person goes on with the list.
        if let Some(field) = field.upgrade() {
            field.focus_handle(cx).focus(window, cx);
        }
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
        ground: view.map_or_else(Ground::default, |view| Ground::in_view(view.camera)),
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

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::time::{Duration, Instant};

    use gpui_kit::component::WindowExt;
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{
        AnyWindowHandle, AppContext, Entity, SharedString, TestAppContext, VisualTestContext,
    };
    use wrensmith_link::message::PathInProject;
    use wrensmith_project::ProjectRoot;

    use super::files::{Files, Shelf};
    use super::{Ground, Height, Missing, Target, Thing, show};
    use crate::MainWindow;
    use crate::messages::tests::{click, has, live_words, nodes, settle};
    use crate::project::Project;

    fn wait(files: &Entity<Shelf>, cx: &mut TestAppContext) {
        let begun = Instant::now();
        while files.read_with(cx, |files, _| files.looks) {
            assert!(begun.elapsed() < Duration::from_secs(20), "it never ends");
            std::thread::sleep(Duration::from_millis(10));
            cx.run_until_parked();
        }
        cx.run_until_parked();
    }

    /// Opens the list for a scene of a game in this folder.
    fn open(around: &Path, cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Shelf>) {
        cx.executor().allow_parking();
        cx.update(crate::start);
        // A dialog that moves stays until it is out of sight.
        cx.update(|cx| cx.set_reduce_motion(true));
        cx.update(MainWindow::open).detach();
        cx.run_until_parked();
        let window = cx.windows()[0];
        let scene = PathInProject::try_from("assets/a.bsn".to_owned()).unwrap();
        let root = ProjectRoot::open(around).unwrap();
        let project = cx.update(|cx| cx.new(|cx| Project::new(root, cx)));
        let game = Some(around.to_owned());
        let files = cx.new(|_| Shelf::new(game, scene.clone()));
        let target = Target {
            project: project.downgrade(),
            scene,
            link: None,
            ground: Ground::default(),
            height: Height::default(),
        };
        let shown = files.clone();
        cx.update_window(window, |_, window, cx| {
            show(target, shown, None, window, cx);
        })
        .unwrap();
        (window, files)
    }

    /// The table has the names as Bevy spells them, and words of other programs.
    #[gpui_kit::test]
    fn the_search_finds_each_thing_by_all_its_names(cx: &mut TestAppContext) {
        let around = tempfile::tempdir().unwrap();
        let (window, _files) = open(around.path(), cx);
        settle(cx);
        let rows = |cx: &mut TestAppContext| {
            let nodes = nodes(window, cx);
            let rows = nodes.values().map(|node| &node["aria"]);
            let rows = rows.filter(|aria| aria["role"] == "ListBoxOption");
            let names = rows.filter_map(|aria| Some(aria["label"].as_str()?.to_owned()));
            names.collect::<Vec<_>>()
        };
        let all = rows(cx).len();
        for thing in Thing::ALL {
            let own = SharedString::from(thing.name());
            for name in thing.other_names() {
                let mut visual = VisualTestContext::from_window(window, cx);
                visual.simulate_keystrokes("secondary-a");
                visual.simulate_input(name);
                let found = rows(cx);
                assert!(found.iter().any(|it| *it == own), "{name}: {found:?}");
                assert!(found.len() < all, "{name} finds everything");
            }
        }
    }

    /// A busy computer is no folder that cannot be read, and the next look finds the rest.
    #[gpui_kit::test]
    fn a_look_for_files_that_took_too_long_says_so_and_looks_again(cx: &mut TestAppContext) {
        let around = tempfile::tempdir().unwrap();
        fs::create_dir_all(around.path().join("assets")).unwrap();
        fs::write(around.path().join("assets/stone.glb"), "").unwrap();
        let (window, files) = open(around.path(), cx);
        for (missing, says) in [
            (Missing::NotRead, "A folder could not be read"),
            (Missing::TooMuch, "There is too much in the folder assets"),
        ] {
            files.update(cx, |files, cx| {
                files.found = Some(Files {
                    all: Vec::new(),
                    missing: Some(missing),
                });
                cx.notify();
            });
            assert!(!has("look-again", window, cx));
            let words = format!("{:?}", nodes(window, cx));
            assert!(words.contains(says), "{says}: {words}");
            let is_unread = words.contains("could not be read");
            assert_eq!(is_unread, missing == Missing::NotRead, "{words}");
        }
        files.update(cx, |files, cx| {
            files.found = None;
            files.patience.first = Duration::ZERO;
            files.look(cx);
        });
        wait(&files, cx);
        let too_long = "Wrensmith did not finish its look at the files";
        let words = format!("{:?}", nodes(window, cx));
        assert!(words.contains(too_long), "{words}");
        assert!(!words.contains("could not be read"), "{words}");
        let heard = |cx: &mut TestAppContext| live_words(window, cx).join(" ");
        assert!(!heard(cx).contains(too_long), "nobody asked for it");
        click("look-again", window, cx);
        wait(&files, cx);
        assert!(heard(cx).contains(too_long));
        files.update(cx, |files, _| {
            files.patience.first = Duration::from_secs(60);
        });
        // The button has the focus, and Enter is for it and not for the chosen row.
        let mut visual = VisualTestContext::from_window(window, cx);
        let has_focus = |visual: &mut VisualTestContext| {
            visual.update(|window, cx| {
                window.render_frame(cx);
                window.find("look-again").focused() == Some(true)
            })
        };
        let tabs = (0..20).find(|_| {
            visual.simulate_keystrokes("tab");
            has_focus(&mut visual)
        });
        assert!(tabs.is_some(), "the keyboard does not reach the button");
        visual.simulate_keystrokes("enter");
        wait(&files, cx);
        assert!(has("add", window, cx), "Enter added the chosen thing");
        files.read_with(cx, |files, _| {
            let found = files.found.as_ref().unwrap();
            assert_eq!((found.missing, found.all.len()), (None, 1));
        });
        assert!(!has("look-again", window, cx));
        assert!(heard(cx).contains("found all files"));
        // A look ends when its list is gone, so nothing holds the files any longer.
        let held = files.downgrade();
        drop(files);
        cx.update_window(window, |_, window, cx| window.close_dialog(cx))
            .unwrap();
        settle(cx);
        cx.update_window(window, |_, window, cx| window.render_frame(cx))
            .unwrap();
        cx.run_until_parked();
        held.assert_released();
    }
}
