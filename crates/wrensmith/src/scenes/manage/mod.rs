// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Makes, renames, copies and deletes the scenes of a project.
//!
//! None of it is a step of undo in a scene (ADR 0048). A name can be given back, and a deleted scene is in the trash of
//! the system. No edit that is not saved is ever lost by it.
//!
//! - `follow`: the window before a new name that others have to follow
//! - `form`: the window for a new scene
//! - `name`: whether a file can have that name

mod follow;
mod form;
pub(super) mod name;

use std::io;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::WindowExt;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::notification::NotificationType;
use gpui_kit::{
    Action, App, AsyncWindowContext, Entity, FutureExt as _, Global, InteractiveElement,
    SharedString, Window, actions,
};
use wrensmith_desk::{DeskError, Project as Desk, SceneUses, Unsaved};
use wrensmith_desktop::DeletedForGood;
use wrensmith_link::message::{PathInProject, ProjectFolder, Refusal};
use wrensmith_project::scenes::InCode;
use wrensmith_project::{Foreign, ProjectRoot, WrongFolder, scenes};

use super::open::{FilesChanged, until_done};
use super::unsaved::{self, Closes};
use super::{SCENE, name as name_of, reasons};
use crate::engine::when_all_went;
use crate::language::Text;
use crate::layouts::give_back;
use crate::menus::{self, MenuName, Menus, Place};
use crate::messages::{self, Message, Topic, words};
use crate::panels::documents::{self, Replace};
use crate::project::Project;
use crate::theme::scaled;
use crate::tools::Trash;
use crate::{tasks, tools};
use follow::{Question, Rename, Users};
use form::Form;

/// How long the disk has before a question comes without all that it could say.
const LOOKS: Duration = Duration::from_secs(2);

/// How long a change has that still writes its file.
const COMES: Duration = Duration::from_secs(5);

/// The most scenes that a sentence names.
const NAMED: usize = 5;

actions!(
    scene,
    [
        /// Asks for the name of a new scene.
        New,
    ]
);

pub(crate) fn add_items(menus: &mut Menus) {
    menus.item_with_keys(
        Place(MenuName::File, 60, 5),
        Text::new("scene_file.new"),
        New,
        "mod-n",
    );
}

/// Says why the command can do nothing now.
pub(crate) fn why_not(action: &dyn Action, project: &Entity<Project>, cx: &App) -> Option<Text> {
    (action.partial_eq(&New) && !can_make(project, cx)).then(|| Text::new("scene_file.not_trusted"))
}

/// Whether the folder of the game is known, and the person trusts it.
pub(crate) fn can_make(project: &Entity<Project>, cx: &App) -> bool {
    let project = project.read(cx);
    project.trusted().is_some() && project.game_folder().is_some()
}

/// Lets a window hear the command.
pub(crate) fn handle<E: InteractiveElement>(element: E, project: &Entity<Project>, cx: &App) -> E {
    if !can_make(project, cx) {
        return element;
    }
    let project = project.clone();
    element.on_action(move |_: &New, window, cx| {
        let project = project.clone();
        menus::close_open(window, cx, move |window, cx| new(&project, window, cx));
    })
}

/// What the disk has before a question comes.
#[derive(Default)]
struct Known {
    /// Every name that is taken, also by a scene that only the app still has.
    taken: Vec<PathInProject>,
    /// The scene that the game starts with.
    first: Option<PathInProject>,
    is_flat: bool,
}

/// Looks at the disk, and gives up on a slow one. Writing looks again, so it never goes over a file.
async fn look(project: &Entity<Project>, cx: &mut AsyncWindowContext) -> Known {
    let folder = project.read_with(cx, |project, _| project.game_folder());
    let Some(folder) = folder else {
        return Known::default();
    };
    let look = move || {
        let game = ProjectRoot::open(&folder).ok()?;
        let taken: Vec<_> = scenes::find(&game)
            .scenes
            .into_iter()
            .filter_map(|scene| PathInProject::new(&game.resolve(scene).ok()?).ok())
            .collect();
        let first = first(&game);
        let text = first.as_ref().or_else(|| taken.first());
        let text = text.and_then(|scene| {
            let place = scene.resolve(&game).ok()?;
            wrensmith_scene::file::read(&place).ok()
        });
        let is_flat =
            text.is_some_and(|text| text.contains("Camera2d") && !text.contains("Camera3d"));
        Some(Known {
            taken,
            first,
            is_flat,
        })
    };
    let clock = cx.background_executor().clone();
    let known = cx.update(|_, cx| tasks::on_own_thread("the names of scenes", look, cx));
    let known = match known {
        Ok(known) => known.with_timeout(LOOKS, &clock).await.ok().flatten(),
        Err(_) => None,
    };
    let mut known = known.unwrap_or_default();
    project.read_with(cx, |project, cx| {
        let scenes = project.engine().read(cx).scenes().read(cx);
        let open = scenes.all_open().map(|(scene, _)| scene);
        let kept = scenes.kept().map(|kept| &kept.scene);
        known.taken.extend(open.chain(kept).cloned());
    });
    known
}

/// Returns the scene that the game starts with, when its code says it in the way of our templates.
pub(super) fn first(game: &ProjectRoot) -> Option<PathInProject> {
    let file = scenes::first(game)?;
    let place = game.resolve(format!("{}/{file}", scenes::ASSETS)).ok()?;
    PathInProject::new(&place).ok()
}

/// Asks for a name and makes a scene.
pub(super) fn new(project: &Entity<Project>, window: &mut Window, cx: &mut App) {
    new_in(project, None, window, cx);
}

/// Does the same in this folder, seen from `assets`.
pub(crate) fn new_in(
    project: &Entity<Project>,
    folder: Option<String>,
    window: &mut Window,
    cx: &mut App,
) {
    let project = project.clone();
    window
        .spawn(cx, async move |cx| {
            let known = look(&project, cx).await;
            // Fails when the window closed in the meantime.
            drop(cx.update(|window, cx| {
                Form::open(project, known, folder, window, cx);
            }));
        })
        .detach();
}

/// Gives a scene another name. It asks before that when other scenes or the code have the old one.
pub(super) fn rename(
    project: &Entity<Project>,
    from: PathInProject,
    to: PathInProject,
    window: &Window,
    cx: &App,
) {
    let project = project.clone();
    window
        .spawn(cx, async move |cx| {
            let Some(desk) = desk(&project, cx).await else {
                return;
            };
            let scenes = uses(&desk, &from, cx).await;
            let users = Users {
                unsaved: unsaved_of(&project, scenes.as_ref(), cx),
                scenes,
                code: in_code(&project, &from, cx).await,
            };
            if !users.are_none() {
                let rename = Rename { from, to, desk };
                // Fails when the window closed in the meantime.
                drop(cx.update(|window, cx| Question::open(project, rename, users, window, cx)));
                return;
            }
            if !everything_is_in(&project, &from, cx).await {
                let why = Text::new("scene_file.still_changes").into();
                return failed(Text::new("scene_file.rename.failed"), &from, why, cx);
            }
            let renamed = desk.rename_scene(from.clone(), to.clone(), false);
            match renamed.answer().await {
                Ok(()) => {
                    drop(cx.update(|window, cx| is_renamed(&project, &from, &to, window, cx)));
                }
                Err(error) => {
                    failed(
                        Text::new("scene_file.rename.failed"),
                        &from,
                        reason(&error),
                        cx,
                    );
                }
            }
        })
        .detach();
}

/// Waits for the changes of a scene that have to write a file first, because they know it by its old name. Returns
/// whether they came in time.
async fn everything_is_in(
    project: &Entity<Project>,
    scene: &PathInProject,
    cx: &mut AsyncWindowContext,
) -> bool {
    let waits = cx.update(|_, cx| {
        let engine = project.read(cx).engine().clone();
        let mut all = vec![when_all_went(&engine, cx)];
        let scenes = engine.read(cx).scenes().read(cx);
        let coming = scenes.coming().filter(|it| it.scene == *scene);
        all.extend(coming.map(|it| it.ends.clone()));
        until_done(all, cx)
    });
    let clock = cx.background_executor().clone();
    match waits {
        Ok(Some(waits)) => waits.with_timeout(COMES, &clock).await.is_ok(),
        Ok(None) => true,
        // The window closed in the meantime.
        Err(_) => false,
    }
}

/// Lets the tab and the list follow the new name.
fn is_renamed(
    project: &Entity<Project>,
    from: &PathInProject,
    to: &PathInProject,
    window: &Window,
    cx: &mut App,
) {
    let engine = project.read(cx).engine().clone();
    engine.update(cx, |engine, cx| {
        engine.is_renamed(from, to, cx);
        let scenes = engine.scenes().clone();
        scenes.update(cx, |scenes, cx| scenes.is_renamed(from, to, cx));
    });
    let [tab, by] = [from, to].map(|scene| documents::name(SCENE, scene.as_str()));
    window.defer(cx, move |window, cx| {
        window.dispatch_action(Box::new(Replace { tab, by: Some(by) }), cx);
    });
}

/// Returns those of the scenes that are open with work that is not saved.
fn unsaved_of(
    project: &Entity<Project>,
    uses: Option<&SceneUses>,
    cx: &AsyncWindowContext,
) -> Vec<PathInProject> {
    let all = uses.map_or_default(|uses| uses.scenes.clone());
    project.read_with(cx, |project, cx| {
        let scenes = project.engine().read(cx).scenes().read(cx);
        let unsaved = scenes.all_open().filter(|(_, state)| state.is_unsaved);
        let unsaved = unsaved.map(|(scene, _)| scene.clone());
        unsaved.filter(|scene| all.contains(scene)).collect()
    })
}

/// Returns the files of the code that name a scene, or nothing when the look took too long.
async fn in_code(
    project: &Entity<Project>,
    scene: &PathInProject,
    cx: &mut AsyncWindowContext,
) -> Option<InCode> {
    let folder = project.read_with(cx, |project, _| project.game_folder());
    let inside = scene.as_str().strip_prefix(scenes::ASSETS);
    let inside = inside.and_then(|path| path.strip_prefix('/'));
    let Some(inside) = inside.map(ToOwned::to_owned) else {
        // Code names nothing outside the assets in this way.
        return Some(InCode::default());
    };
    let folder = folder?;
    let look = move || {
        let game = ProjectRoot::open(&folder).ok()?;
        Some(scenes::named_in_code(&game, &inside))
    };
    let clock = cx.background_executor().clone();
    let found = cx.update(|_, cx| tasks::on_own_thread("the code of scenes", look, cx));
    let found = found.ok()?.with_timeout(LOOKS, &clock).await;
    found.ok().flatten()
}

/// Makes a copy beside a scene, with everything that it has now.
pub(super) fn duplicate(
    project: &Entity<Project>,
    scene: PathInProject,
    window: &Window,
    cx: &App,
) {
    let project = project.clone();
    window
        .spawn(cx, async move |cx| {
            let Some(desk) = desk(&project, cx).await else {
                return;
            };
            if !everything_is_in(&project, &scene, cx).await {
                let why = Text::new("scene_file.still_changes").into();
                return failed(Text::new("scene_file.copy_failed"), &scene, why, cx);
            }
            // A slow disk does not say in time which names are taken, and the copy looks again.
            let known = look(&project, cx).await;
            let copied = match name::copies(&scene, &known.taken) {
                Ok(names) => desk.copy_scene(scene.clone(), names).answer().await,
                // The name came from the disk, and another system made it.
                Err(problem) => {
                    let why = SharedString::from(problem.words());
                    return failed(Text::new("scene_file.copy_failed"), &scene, why, cx);
                }
            };
            drop(cx.update(|_, cx| files_changed(&project, cx)));
            if let Err(error) = copied {
                failed(
                    Text::new("scene_file.copy_failed"),
                    &scene,
                    reason(&error),
                    cx,
                );
            }
        })
        .detach();
}

/// Moves a scene to the trash of the system. It asks before that when somebody would miss something.
pub(super) fn delete(project: &Entity<Project>, scene: PathInProject, window: &Window, cx: &App) {
    let project = project.clone();
    window
        .spawn(cx, async move |cx| {
            let Some(desk) = desk(&project, cx).await else {
                return;
            };
            let uses = uses(&desk, &scene, cx).await;
            let code = in_code(&project, &scene, cx).await;
            let is_first = look(&project, cx).await.first.as_ref() == Some(&scene);
            let missed = missed(uses.as_ref(), code.as_ref(), is_first);
            // Fails when the window closed in the meantime.
            drop(cx.update(|window, cx| {
                let title =
                    Text::new("scene_file.delete.title").with(&[("name", &name_of(&scene))]);
                let go = move |window: &mut Window, cx: &mut App| {
                    let (desk, of, scene) = (desk.clone(), project.clone(), scene.clone());
                    // The question closes first.
                    window.defer(cx, move |window, cx| {
                        unsaved::ask(&of.clone(), Closes::Delete(scene.clone()), window, cx, {
                            move |window, cx| throw_away(of, desk, scene, window, cx)
                        });
                    });
                };
                match missed {
                    None => go(window, cx),
                    Some(missed) => ask_to_delete(title, missed, window, cx, go),
                }
            }));
        })
        .detach();
}

fn ask_to_delete(
    title: SharedString,
    missed: String,
    window: &mut Window,
    cx: &mut App,
    go: impl Fn(&mut Window, &mut App) + 'static,
) {
    let (before, go) = (window.focused(cx), Rc::new(go));
    window.open_alert_dialog(cx, move |alert, _, cx| {
        let go = Rc::clone(&go);
        alert
            .title(title.clone())
            .description(SharedString::from(missed.clone()))
            .on_close(give_back(before.clone()))
            .width(scaled(440., cx))
            .confirm()
            .ok_text(Text::new("things.delete"))
            .ok_variant(ButtonVariant::Danger)
            .cancel_text(Text::new("unsaved.cancel"))
            .on_ok(move |_, window, cx| {
                go(window, cx);
                true
            })
    });
}

/// Closes a scene whose work is safe or given up, and moves its file.
fn throw_away(
    project: Entity<Project>,
    desk: Desk,
    scene: PathInProject,
    window: &mut Window,
    cx: &mut App,
) {
    window
        .spawn(cx, async move |cx| {
            let could_not = Text::new("scene_file.delete.failed");
            let folder = project.read_with(cx, |project, cx| {
                project.engine().read(cx).scenes().read(cx).folder()
            });
            let Some(folder) = folder else {
                let why = Text::new("scene_file.no_folder").into();
                return failed(could_not, &scene, why, cx);
            };
            // An agent can have changed it since, and then it stays.
            match desk
                .close_scene(scene.clone(), Unsaved::Keep)
                .answer()
                .await
            {
                Ok(()) | Err(DeskError::Refused(Refusal::SceneNotOpen)) => {}
                Err(error) => return failed(could_not, &scene, reason(&error), cx),
            }
            let trash = cx.update(|window, cx| {
                let tab = documents::name(SCENE, scene.as_str());
                let goes = Replace { tab, by: None };
                window.dispatch_action(Box::new(goes), cx);
                let (trash, scene) = (tools::trash(cx), scene.clone());
                tasks::on_own_thread("trash", move || take(&folder, &scene, &trash), cx)
            });
            // The window closed in the meantime, and the file stays.
            let Ok(trash) = trash else { return };
            match trash.await {
                Ok(went @ (Went::ForGood | Went::Elsewhere)) => {
                    tracing::warn!("a file is gone, and the trash did not say that it has it");
                    drop(cx.update(|_, cx| files_changed(&project, cx)));
                    let (title, why) = gone_words(&went);
                    failed(title, &scene, why.into(), cx);
                }
                Ok(Went::ToTheTrash) => {
                    drop(cx.update(|_, cx| files_changed(&project, cx)));
                    let (title, what) = trash_words();
                    let what = what.into();
                    tell(NotificationType::Info, title, &scene, what, cx);
                }
                Err(Stays::NoFolder) => {
                    failed(
                        could_not,
                        &scene,
                        Text::new("scene_file.no_folder").into(),
                        cx,
                    );
                }
                Err(Stays::System(error)) => {
                    tracing::warn!(kind = ?error.kind(), "a file did not go to the trash");
                    let why = Foreign::from(error.to_string()).to_string();
                    let why = no_trash().with(&[("reason", &why)]);
                    failed(could_not, &scene, why, cx);
                }
            }
        })
        .detach();
}

/// Why the file of a scene stays where it is.
enum Stays {
    /// The folder is away, or another one is in its place.
    NoFolder,
    System(io::Error),
}

/// How a file left that had to go to the trash.
enum Went {
    ToTheTrash,
    /// The system deleted it, although it said before that it would not.
    ForGood,
    /// It is not in its place, and nobody knows more. The trash can have it, or another program.
    Elsewhere,
}

/// Moves the file of a scene to the trash, out of the very folder that the person trusted.
fn take(folder: &ProjectFolder, scene: &PathInProject, trash: &Trash) -> Result<Went, Stays> {
    let why = |error: io::Error| match WrongFolder::of(&error) {
        Some(_) => Stays::NoFolder,
        None => Stays::System(error),
    };
    let game = folder.open().map_err(|_away| Stays::NoFolder)?;
    let place = scene.resolve(&game);
    let place = place.map_err(|error| why(io::Error::other(error)))?;
    place.about().map_err(why)?;
    // A link goes, and what it leads to stays.
    let file = scenes::entry(&game, Path::new(scene.as_str()));
    let file = file.map_err(|error| why(io::Error::other(error)))?;
    match trash.take(&file) {
        Ok(()) => Ok(Went::ToTheTrash),
        Err(error)
            if error
                .get_ref()
                .and_then(|why| why.downcast_ref::<DeletedForGood>())
                .is_some() =>
        {
            Ok(Went::ForGood)
        }
        Err(_) if is_gone(&file) => Ok(Went::Elsewhere),
        Err(error) => Err(why(error)),
    }
}

fn is_gone(file: &Path) -> bool {
    let found = file.symlink_metadata();
    found.is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
}

/// The words of a system for its trash.
///
/// Microsoft writes "Recycle Bin", and Apple and GNOME write "Trash" (docs/research.md).
const fn trash_words() -> (Text, Text) {
    if cfg!(windows) {
        (
            Text::new("scene_file.delete.done_windows"),
            Text::new("scene_file.delete.back_windows"),
        )
    } else {
        (
            Text::new("scene_file.delete.done"),
            Text::new("scene_file.delete.back"),
        )
    }
}

const fn gone_words(went: &Went) -> (Text, Text) {
    let title = match went {
        Went::ForGood => Text::new("scene_file.delete.gone"),
        _ => Text::new("scene_file.delete.away"),
    };
    let why = match (went, cfg!(windows)) {
        (Went::ForGood, false) => Text::new("scene_file.delete.gone_why"),
        (Went::ForGood, true) => Text::new("scene_file.delete.gone_why_windows"),
        (_, false) => Text::new("scene_file.delete.look_there"),
        (_, true) => Text::new("scene_file.delete.look_there_windows"),
    };
    (title, why)
}

const fn no_trash() -> Text {
    if cfg!(windows) {
        Text::new("scene_file.delete.no_trash_windows")
    } else {
        Text::new("scene_file.delete.no_trash")
    }
}

/// Lets the list look at the disk now, and not only at its next time.
fn files_changed(project: &Entity<Project>, cx: &mut App) {
    let scenes = project.read(cx).engine().read(cx).scenes().clone();
    scenes.update(cx, |_, cx| cx.emit(FilesChanged));
}

/// Returns the open scenes of the project, or says why there are none.
async fn desk(project: &Entity<Project>, cx: &mut AsyncWindowContext) -> Option<Desk> {
    let engine = project.read_with(cx, |project, _| project.engine().clone());
    let desk = engine.update(cx, |engine, cx| engine.desk(cx)).await;
    if desk.is_none() {
        cx.update(|_, cx| {
            let message = Message {
                topic: Topic::SceneFile,
                kind: NotificationType::Error,
                title: words(Text::new("scene.not_changed.title")),
                lines: vec![words(Text::new("scene_file.no_folder"))],
                offers: Vec::new(),
                on_close: None,
            };
            // It is about the folder, and no longer true when something works again.
            if cx.has_global::<LastFailure>() {
                cx.remove_global::<LastFailure>();
            }
            messages::show(message, cx);
        })
        .ok()?;
    }
    desk
}

/// Returns nothing when nobody knows who uses a scene.
async fn uses(desk: &Desk, scene: &PathInProject, cx: &AsyncWindowContext) -> Option<SceneUses> {
    let clock = cx.background_executor().clone();
    let uses = desk.who_uses(scene.clone()).answer();
    uses.with_timeout(LOOKS, &clock).await.ok()?.ok()
}

/// Says in whole sentences what a person would miss, or nothing when that is nothing.
fn missed(uses: Option<&SceneUses>, code: Option<&InCode>, is_first: bool) -> Option<String> {
    let names = uses.filter(|uses| !uses.scenes.is_empty());
    let by = names.map(|uses| {
        let names = named(&uses.scenes);
        Text::new("scene_file.delete.used").with(&[("names", &names)])
    });
    let perhaps = is_unsure(uses).then(|| Text::new("scene_file.perhaps_used").into());
    let starts = is_first.then(|| Text::new("scene_file.delete.first").into());
    // The start of the game is in the code too, and one sentence about it is enough.
    let perhaps_code = is_unsure_code(code).then(|| Text::new("scene_file.perhaps_in_code").into());
    let code = code.filter(|code| !is_first && !code.files.is_empty());
    let code = code.map(|code| {
        let files = named_files(&code.files);
        Text::new("scene_file.delete.code").with(&[("files", &files)])
    });
    let all = [by, perhaps, starts, code, perhaps_code];
    let all: Vec<SharedString> = all.into_iter().flatten().collect();
    (!all.is_empty()).then(|| all.join(" "))
}

fn is_unsure(uses: Option<&SceneUses>) -> bool {
    uses.is_none_or(|uses| uses.is_incomplete)
}

fn is_unsure_code(code: Option<&InCode>) -> bool {
    code.is_none_or(|code| code.incomplete)
}

/// Names scenes in one sentence.
fn named(scenes: &[PathInProject]) -> String {
    let names: Vec<_> = scenes.iter().map(name_of).collect();
    some_of(&names)
}

/// Names files in one sentence.
fn named_files(files: &[String]) -> String {
    let files = files.iter();
    let files: Vec<_> = files
        .map(|file| Foreign::<String>::from(file.as_str()).to_string())
        .collect();
    some_of(&files)
}

fn some_of(all: &[String]) -> String {
    let names = all.iter().take(NAMED).map(String::as_str);
    let names = names.collect::<Vec<_>>().join(", ");
    let more = u64::try_from(all.len().saturating_sub(NAMED)).unwrap_or(u64::MAX);
    if more == 0 {
        return names;
    }
    let text = Text::new("reason.and_more").count(more, &[("names", &names)]);
    text.to_string()
}

fn reason(error: &DeskError) -> SharedString {
    match error {
        DeskError::Refused(Refusal::NotSaved { problem, reason }) => {
            reasons::words(reason.as_ref(), problem).into()
        }
        DeskError::UnsavedEdits(_) => Text::new("unsaved.newer").into(),
        error => {
            tracing::warn!(%error, "the file of a scene stays as it is");
            Text::new("scene_file.try_again").into()
        }
    }
}

/// The scene that the last failure was about.
struct LastFailure(PathInProject);

impl Global for LastFailure {}

fn failed(title: Text, scene: &PathInProject, why: SharedString, cx: &mut AsyncWindowContext) {
    tell(NotificationType::Error, title, scene, why, cx);
}

fn tell(
    kind: NotificationType,
    title: Text,
    scene: &PathInProject,
    what: SharedString,
    cx: &mut AsyncWindowContext,
) {
    // Fails when the window closed in the meantime.
    drop(cx.update(|_, cx| show(kind, title, scene, what, cx)));
}

fn show(
    kind: NotificationType,
    title: Text,
    scene: &PathInProject,
    what: SharedString,
    cx: &mut App,
) {
    if matches!(kind, NotificationType::Error) {
        cx.set_global(LastFailure(scene.clone()));
    } else if messages::has_failure(Topic::SceneFile, cx)
        && let Some(LastFailure(other)) = cx.try_global()
        && other != scene
    {
        // That one file went to the trash matters less than that another one did not, until the person closes that.
        return;
    }
    let name = name_of(scene);
    let message = Message {
        topic: Topic::SceneFile,
        kind,
        title: Rc::new(move || title.with(&[("name", &name)])),
        lines: vec![Rc::new(move || what.clone())],
        offers: Vec::new(),
        on_close: None,
    };
    messages::show(message, cx);
}

#[cfg(test)]
mod tests {
    use std::fs;

    use gpui_kit::TestAppContext;

    use super::*;
    use crate::MainWindow;
    use crate::messages::tests::{click, settle, words_of};
    use crate::scenes::open::tests::{game, marked, path};

    /// The question about the second file can close before the trash answers.
    #[gpui_kit::test]
    fn good_news_takes_no_place_of_a_failure_about_another_scene(cx: &mut TestAppContext) {
        cx.update(crate::start);
        cx.update(|cx| cx.set_reduce_motion(true));
        cx.update(MainWindow::open).detach();
        cx.run_until_parked();
        let window = cx.windows()[0];
        let say = |is_failure: bool, name: &str, cx: &mut TestAppContext| {
            let (kind, title) = if is_failure {
                let title = Text::new("scene_file.delete.failed");
                (NotificationType::Error, title)
            } else {
                (NotificationType::Info, trash_words().0)
            };
            cx.update(|cx| show(kind, title, &path(name), "why".into(), cx));
            settle(cx);
            words_of(window, cx)[0].clone()
        };
        let failure = say(true, "a.bsn", cx);
        assert!(failure.contains("a.bsn"), "{failure}");
        assert_eq!(say(false, "b.bsn", cx), failure);
        let worked = say(false, "a.bsn", cx);
        assert!(worked != failure && worked.contains("a.bsn"), "{worked}");
        say(true, "a.bsn", cx);
        click("close-message", window, cx);
        assert!(say(false, "b.bsn", cx).contains("b.bsn"));
    }

    /// Another project can stand in the place of this one, with a scene of the same name.
    #[test]
    fn only_a_scene_of_the_trusted_folder_goes_to_the_trash() {
        let around = game(&[]);
        let (place, moved) = (around.path().join("herd"), around.path().join("moved"));
        let make = || {
            fs::create_dir_all(&place).unwrap();
            fs::write(place.join("hut.bsn"), "#Hut").unwrap();
        };
        make();
        let folder = marked(&place);
        let trash = Trash::that(|file: &Path| fs::remove_file(file));
        fs::rename(&place, &moved).unwrap();
        make();
        let scene = path("hut.bsn");
        assert!(matches!(
            take(&folder, &scene, &trash),
            Err(Stays::NoFolder)
        ));
        assert!(place.join("hut.bsn").exists());
        fs::remove_dir_all(&place).unwrap();
        assert!(matches!(
            take(&folder, &scene, &trash),
            Err(Stays::NoFolder)
        ));
        fs::rename(&moved, &place).unwrap();
        assert!(matches!(
            take(&folder, &scene, &trash),
            Ok(Went::ToTheTrash)
        ));
        assert!(!place.join("hut.bsn").exists());
        make();
        let refuses = Trash::that(|_: &Path| Err(io::ErrorKind::Unsupported.into()));
        assert!(matches!(
            take(&folder, &scene, &refuses),
            Err(Stays::System(_))
        ));
        // A trash that took the file can answer with an error too.
        let strange = Trash::that(|file: &Path| {
            fs::remove_file(file)?;
            Err(io::ErrorKind::Other.into())
        });
        assert!(matches!(
            take(&folder, &scene, &strange),
            Ok(Went::Elsewhere)
        ));
        make();
        let deletes = Trash::that(|file: &Path| {
            fs::remove_file(file)?;
            Err(io::Error::other(DeletedForGood))
        });
        assert!(matches!(take(&folder, &scene, &deletes), Ok(Went::ForGood)));
    }
}
