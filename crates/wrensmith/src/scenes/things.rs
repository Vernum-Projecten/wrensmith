// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Copy, cut, paste, duplicate, rename and delete for what is selected in the scene in the view.
//!
//! The keys work in the 3D view and the tree. Elsewhere the same keys belong to the part that has the focus, and a text
//! takes them for itself first.

use gpui_kit::component::input::{Copy, Cut, Paste};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Action, App, ClipboardEntry, ClipboardItem, Entity, EventEmitter, InteractiveElement, Window,
    actions,
};
use wrensmith_desk::Ask;
use wrensmith_link::message::{
    self, CopyThings, EditScene, GroupThings, PathInProject, SceneAuthor, SceneCommand, SceneEdit,
    SceneEdited, SceneText, ThingHolder, ThingNumber, ThingPlace, UngroupThings,
};

use super::commands::is_in_text;
pub(crate) use super::menu::Choice;
use super::open::{OpenScenes, Opened};
use super::tools;
use super::tools::{FocusOnSelection, PutOnTheGround, item_for, to_line_up};
use super::{hidden, list, reasons, view};
use crate::engine::{Aim, Apart, Engine, Needs, in_order_with, refuse};
use crate::language::Text;
use crate::menus::{self, MenuName, Menus, Place};
use crate::messages::{self as corner, Topic};
use crate::panels::documents::Open;
use crate::project::Project;
use crate::scene_tree;

actions!(
    scene,
    [
        /// Makes a copy right behind each selected thing.
        Duplicate,
        /// Gives the selected thing another name.
        Rename,
        /// Removes the selected things, with everything in them.
        Delete,
        /// Puts the selected things into a new group.
        Group,
        /// Takes the things out of the selected group, which goes.
        Ungroup,
        /// Goes to the field that finds a thing by its name.
        FindThing,
        /// Hides the selected things while a person works, or shows them again.
        HideOrShow,
        /// Lets the mouse go past the selected things in the 3D view, or not any more.
        LockOrUnlock,
        /// The same as Rename, without a key beside it in the menu of a Mac.
        RenameFromMenu,
        /// The same as Delete, without a key beside it in the menu of a Mac.
        DeleteFromMenu,
    ]
);

/// Marks our own text on the clipboard, which other programs see as the text of a scene.
const THINGS: &str = "wrensmith things";

pub(crate) fn add_items(menus: &mut Menus) {
    for part in [scene_tree::commands::KEYS, view::KEY_CONTEXT] {
        menus.shortcut("mod-d", Box::new(Duplicate), part);
        menus.shortcut("mod-g", Box::new(Group), part);
        menus.shortcut("mod-shift-g", Box::new(Ungroup), part);
        menus.shortcut("mod-f", Box::new(FindThing), part);
        menus.shortcut("f2", Box::new(Rename), part);
        menus.shortcut("h", Box::new(HideOrShow), part);
        menus.shortcut("l", Box::new(LockOrUnlock), part);
        menus.shortcut("delete", Box::new(Delete), part);
        // The large key of a Mac is this one.
        menus.shortcut("backspace", Box::new(Delete), part);
    }
    menus.shortcut("mod-d", Box::new(Duplicate), list::KEYS);
    menus.shortcut("f2", Box::new(Rename), list::KEYS);
    menus.command(
        Place(MenuName::Edit, 45, 5),
        Text::new("things.find"),
        FindThing,
    );
    menus.command(
        Place(MenuName::Edit, 45, 50),
        Text::new("things.hide_or_show"),
        HideOrShow,
    );
    menus.command(
        Place(MenuName::Edit, 45, 60),
        Text::new("things.lock_or_unlock"),
        LockOrUnlock,
    );
    let place = |order| Place(MenuName::Edit, 25, order);
    menus.item(place(10), Text::new("things.duplicate"), Duplicate);
    menus.item(place(14), Text::new("things.group"), Group);
    menus.item(place(16), Text::new("things.ungroup"), Ungroup);
    // The menu of a Mac takes its keys before a text gets them, and these two are keys for typing.
    menus.item_without_keys(
        place(20),
        Text::new("things.rename"),
        Rename,
        RenameFromMenu,
    );
    menus.item_without_keys(
        place(30),
        Text::new("things.delete"),
        Delete,
        DeleteFromMenu,
    );
}

/// Returns the groups in the menu of a right click on a thing, in the tree and in the 3D view.
/// So many are selected.
pub(crate) fn on_a_thing(count: usize, aim: Option<Aim>) -> Vec<Vec<Choice>> {
    let does = |name, action: Box<dyn Action>| Choice::Does(name, action);
    let mut goes = vec![
        does(Text::new("tools.focus"), Box::new(FocusOnSelection)),
        to_line_up(count),
        does(Text::new("tools.to_the_ground"), Box::new(PutOnTheGround)),
    ];
    goes.extend(aim.map(item_for).map(|(name, action)| does(name, action)));
    if aim == Some(Aim::Camera) {
        goes.push(does(tools::LOOK, Box::new(tools::LookThroughCamera)));
    }
    vec![
        vec![
            does(Text::new("menu.edit.cut"), Box::new(Cut)),
            does(Text::new("menu.edit.copy"), Box::new(Copy)),
            does(Text::new("menu.edit.paste"), Box::new(Paste)),
            does(Text::new("things.duplicate"), Box::new(Duplicate)),
            does(Text::new("things.group"), Box::new(Group)),
            does(Text::new("things.ungroup"), Box::new(Ungroup)),
        ],
        goes,
        vec![
            does(Text::new("things.hide_or_show"), Box::new(HideOrShow)),
            does(Text::new("things.lock_or_unlock"), Box::new(LockOrUnlock)),
        ],
        vec![
            does(Text::new("things.rename"), Box::new(Rename)),
            does(Text::new("things.delete"), Box::new(Delete)),
        ],
    ]
}

/// Says why one of the commands can do nothing now.
pub(crate) fn why_not(action: &dyn Action) -> Option<Text> {
    let all: [&dyn Action; 6] = [
        &Duplicate,
        &Group,
        &Rename,
        &Delete,
        &HideOrShow,
        &LockOrUnlock,
    ];
    let is_ours = all.iter().any(|own| own.partial_eq(action));
    if action.partial_eq(&FindThing) {
        return Some(Text::new("scene_tree.no_scene"));
    }
    if action.partial_eq(&Ungroup) {
        return Some(Text::new("things.why_no_ungroup"));
    }
    is_ours.then(|| Text::new("things.why_not"))
}

/// What is selected in the scene in the view.
#[derive(Clone)]
struct Selected {
    engine: Entity<Engine>,
    scenes: Entity<OpenScenes>,
    scene: PathInProject,
    things: Vec<ThingNumber>,
}

impl Selected {
    fn of(project: &Entity<Project>, cx: &App) -> Option<Self> {
        let engine = project.read(cx).engine();
        let of_window = engine.read(cx);
        let scene = of_window.scene_in_view()?.clone();
        let opened = of_window.scenes().read(cx).get(&scene)?;
        matches!(opened, Opened::IsOpen(_)).then(|| Self {
            things: of_window.selected(&scene).to_vec(),
            scenes: of_window.scenes().clone(),
            engine: engine.clone(),
            scene,
        })
    }

    /// Whether the commands for things can do something, or a click that has no answer yet can choose one.
    fn can_have_things(&self, cx: &App) -> bool {
        !self.things.is_empty() || self.engine.read(cx).can_be_chosen(&self.scene)
    }

    /// Returns a command for what is chosen when its turn comes.
    fn hears(
        &self,
        needs: fn(PathInProject) -> Needs,
        does: fn(Self, &mut Window, &mut App),
    ) -> impl Fn(&mut Window, &mut App) + Clone + 'static {
        let selected = self.clone();
        move |window, cx| {
            if is_in_text(window) {
                return;
            }
            let mut selected = selected.clone();
            let needs = needs(selected.scene.clone());
            let is_for_things = matches!(needs, Needs::Choice(_) | Needs::Look(_));
            in_order_with(
                &selected.engine.clone(),
                needs,
                window,
                cx,
                move |window, cx| {
                    let engine = selected.engine.read(cx);
                    selected.things = engine.selected(&selected.scene).to_vec();
                    if !is_for_things || !selected.things.is_empty() {
                        does(selected, window, cx);
                    }
                },
            );
        }
    }

    /// Changes the scene as one step of undo, and selects what is new in it.
    fn change(self, name: Option<&str>, edit: SceneEdit, cx: &mut App) {
        let removes = matches!(edit, SceneEdit::Remove { .. });
        let engine = self.engine.read(cx);
        let then = if removes && engine.has_hidden_inside(&self.scene, &self.things) {
            Then::SayHiddenIsGone
        } else {
            Then::Nothing
        };
        let command = SceneCommand {
            name: name.map(message::Text::shortened),
            author: SceneAuthor::Person,
            edits: vec![edit],
            gesture: None,
        };
        let scene = self.scene.clone();
        ask(
            self.engine,
            EditScene { scene, command },
            self.scene,
            then,
            cx,
        );
    }

    fn turn(self, how: Apart, cx: &mut App) {
        self.engine.update(cx, |engine, cx| {
            engine.turn_apart(&self.scene, self.things, how, cx);
        });
    }

    /// Whether the person has to show something first.
    fn is_hidden(&self, window: &Window, cx: &mut App) -> bool {
        hidden::has_to_show_first(&self.engine, &self.scene, window, cx)
    }

    fn copy(self, is_cut: bool, cx: &mut App) {
        let question = CopyThings {
            scene: self.scene.clone(),
            things: self.things.clone(),
        };
        let Some(copied) = self.scenes.read(cx).ask(question) else {
            return;
        };
        let until = self.engine.update(cx, |engine, _| engine.hold_the_row());
        if is_cut {
            // Right behind the copy, so that undo never comes between them.
            let things = self.things.clone();
            self.change(Some("cut"), SceneEdit::Remove { things }, cx);
        }
        cx.spawn(async move |cx| {
            let copied = copied.answer().await;
            cx.update(|cx| match copied {
                Ok(copied) if copied.text.as_str().is_empty() => {}
                Ok(copied) => {
                    let text = copied.text.as_str().to_owned();
                    let item = ClipboardItem::new_string_with_metadata(text, THINGS.into());
                    cx.write_to_clipboard(item);
                }
                Err(error) => reasons::tell_not_changed(&error, cx),
            });
            drop(until);
        })
        .detach();
    }

    /// Puts what was copied behind the thing that was selected last, or at the end of the scene.
    fn paste(self, cx: &mut App) {
        let Some(things) = copied_things(cx) else {
            return;
        };
        let last = self.things.last().copied();
        let place = last.map_or(ThingPlace::LastIn(ThingHolder::Top), ThingPlace::After);
        self.change(None, SceneEdit::Paste { place, things }, cx);
    }
}

/// What else happens when an edit is done.
pub(super) enum Then {
    Nothing,
    /// Something hidden was in what it removed.
    SayHiddenIsGone,
}

/// Asks for an edit, and selects what it is about.
pub(super) fn ask<Q: Ask<Answer = SceneEdited>>(
    engine: Entity<Engine>,
    edit: Q,
    scene: PathInProject,
    then: Then,
    cx: &mut App,
) {
    let Some(changed) = engine.read(cx).scenes().read(cx).ask(edit) else {
        return;
    };
    // Only now: when it is done, a message can be about a key that was pressed since.
    corner::withdraw(Topic::NotChanged, cx);
    // The next key is for what this leaves selected.
    let until = engine.update(cx, |engine, _| engine.hold_the_row());
    cx.spawn(async move |cx| {
        let changed = changed.answer().await;
        cx.update(|cx| match changed {
            Ok(edited) => is_done(engine, scene, &edited, &then, cx),
            Err(error) => reasons::tell_not_changed(&error, cx),
        });
        drop(until);
    })
    .detach();
}

fn is_done(
    engine: Entity<Engine>,
    scene: PathInProject,
    edited: &SceneEdited,
    then: &Then,
    cx: &mut App,
) {
    // Nothing happened without a step, such as with an undo behind the last one.
    let Some(step) = edited.step else {
        return;
    };
    engine.update(cx, |engine, cx| {
        // A part of them would make the next key work on that part alone.
        if !edited.has_others {
            engine.select(&scene, edited.things.clone(), cx);
        }
    });
    reasons::say_changed(edited, cx);
    if matches!(then, Then::SayHiddenIsGone) {
        hidden::say_gone(engine, scene, step, cx);
    }
}

/// Returns what the clipboard has of a scene. Text from elsewhere is none of it.
fn copied_things(cx: &App) -> Option<SceneText> {
    let item = cx.read_from_clipboard()?;
    let [ClipboardEntry::String(text)] = item.entries() else {
        return None;
    };
    let is_ours = text.metadata.as_deref() == Some(THINGS);
    is_ours.then(|| text.text().as_str().into())
}

/// Lets the view or the tree hear the keys of the clipboard, which any other part has too.
pub(crate) fn handle_clipboard<E: InteractiveElement + FluentBuilder>(
    element: E,
    project: &Entity<Project>,
    cx: &App,
) -> E {
    let Some(selected) = Selected::of(project, cx) else {
        return element;
    };
    let has_things = selected.can_have_things(cx);
    let paste = selected.hears(Needs::TheText, |it, window, cx| {
        if !it.is_hidden(window, cx) {
            it.paste(cx);
        }
    });
    let copy = selected.hears(Needs::Look, |it, _, cx| it.copy(false, cx));
    let cut = selected.hears(Needs::Choice, |it, window, cx| {
        if !it.is_hidden(window, cx) {
            it.copy(true, cx);
        }
    });
    element
        .on_action(move |_: &Paste, window, cx| paste(window, cx))
        .when(has_things, |element| {
            element
                .on_action(move |_: &Copy, window, cx| copy(window, cx))
                .on_action(move |_: &Cut, window, cx| cut(window, cx))
        })
}

/// Lets a window hear the other commands. One that would do nothing has no handler, so the menus show it grey.
pub(crate) fn handle<E: InteractiveElement + FluentBuilder>(
    element: E,
    project: &Entity<Project>,
    cx: &App,
) -> E {
    let Some(selected) = Selected::of(project, cx) else {
        return element;
    };
    let has_things = selected.can_have_things(cx);
    let on = |does| selected.hears(Needs::Choice, does);
    // It needs nothing from a click that has no answer yet, and the next key belongs into its field.
    let finds_in = selected.engine.clone();
    let find = move |window: &mut Window, cx: &mut App| {
        if !is_in_text(window) {
            ask_the_tree(Wants::ToFind, finds_in.clone(), window, cx);
        }
    };
    let duplicate = on(|it, window, cx| {
        if it.is_hidden(window, cx) {
            return;
        }
        let things = it.things.clone();
        it.change(None, SceneEdit::Duplicate { things }, cx);
    });
    let group = on(|it, window, cx| {
        if !it.is_hidden(window, cx) {
            let (scene, things) = (it.scene.clone(), it.things);
            let author = SceneAuthor::Person;
            let edit = GroupThings {
                scene,
                things,
                author,
            };
            ask(it.engine, edit, it.scene, Then::Nothing, cx);
        }
    });
    let ungroup = on(|it, window, cx| {
        if let [group] = it.things.as_slice()
            && !it.is_hidden(window, cx)
        {
            let (scene, group) = (it.scene.clone(), *group);
            let author = SceneAuthor::Person;
            let edit = UngroupThings {
                scene,
                group,
                author,
            };
            it.engine.update(cx, |engine, cx| {
                engine.is_taken_apart(&it.scene, group, cx);
            });
            ask(it.engine, edit, it.scene, Then::Nothing, cx);
        }
    });
    let is_one = selected.things.len() == 1 || selected.engine.read(cx).is_waiting();
    let delete = on(|it, window, cx| {
        if it.is_hidden(window, cx) {
            return;
        }
        let things = it.things.clone();
        it.change(None, SceneEdit::Remove { things }, cx);
    });
    let delete_too = delete.clone();
    let hide = selected.hears(Needs::Look, |it, _, cx| it.turn(Apart::Hidden, cx));
    let lock = selected.hears(Needs::Look, |it, _, cx| it.turn(Apart::Locked, cx));
    let rename = on(|it, window, cx| {
        if it.engine.read(cx).scene_in_view() == Some(&it.scene) {
            ask_the_tree(Wants::ToRename, it.engine, window, cx);
        } else {
            // Another tab came, and the tree has its things.
            refuse(&it.engine, &it.scene, reasons::CLICK_UNCLEAR, cx);
        }
    });
    let rename_too = rename.clone();
    element
        .on_action(move |_: &FindThing, window, cx| find(window, cx))
        .when(has_things, |element| {
            element
                .on_action(move |_: &Duplicate, window, cx| duplicate(window, cx))
                .on_action(move |_: &HideOrShow, window, cx| hide(window, cx))
                .on_action(move |_: &LockOrUnlock, window, cx| lock(window, cx))
                .on_action(move |_: &Group, window, cx| group(window, cx))
                .when(is_one, |element| {
                    element.on_action(move |_: &Ungroup, window, cx| ungroup(window, cx))
                })
                .on_action(move |_: &Delete, window, cx| delete(window, cx))
                .on_action(move |_: &DeleteFromMenu, window, cx| delete_too(window, cx))
                .on_action(move |_: &Rename, window, cx| rename(window, cx))
                .on_action(move |_: &RenameFromMenu, window, cx| rename_too(window, cx))
        })
}

/// What a person wants from the tree.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Wants {
    /// A field for another name of what is selected.
    ToRename,
    /// The field that finds a thing.
    ToFind,
}

impl EventEmitter<Wants> for Engine {}

/// Asks the tree for one of its fields. It comes to the front first.
fn ask_the_tree(wants: Wants, engine: Entity<Engine>, window: &mut Window, cx: &mut App) {
    let tab = scene_tree::PANEL.into();
    window.dispatch_action(Box::new(Open { tab }), cx);
    // The panel takes the focus after a menu gave it back, and the field takes it then.
    menus::after_menu(window, cx, move |window, cx| {
        menus::after_menu(window, cx, move |_, cx| {
            engine.update(cx, |_, cx| cx.emit(wants));
        });
    });
}
