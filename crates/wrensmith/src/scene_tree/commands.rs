// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person does with the chosen things. Each of these is one step of undo.

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    Action, App, AppContext, Context, Entity, Focusable, Subscription, Window, actions,
};
use wrensmith_desk::Ask;
use wrensmith_link::message::{
    EditScene, PathInProject, PlaceThings, ReadTree, SceneAuthor, SceneCommand, SceneEdit,
    SceneEdited, ThingHolder, ThingNumber, ThingPlace,
};

use super::SceneTree;
use super::rows::{Rows, id};
use crate::engine::{Needs, in_order_with, refuse};
use crate::language::Text;
use crate::menus::{MenuName, Menus, Place};
use crate::scenes::{hidden, reasons};

/// What the scenes call the field for a name.
pub(super) const FIELDS: &str = "the tree";

/// The key context of the panel.
pub(super) const KEY_CONTEXT: &str = "SceneTree";
/// Where its keys count. In the field for a name they belong to the text.
pub(crate) const KEYS: &str = "SceneTree && !Input";

const CHILDREN: &str = "bevy_ecs::hierarchy::Children";

actions!(
    scene_tree,
    [
        /// Puts the chosen things before the one above them.
        MoveUp,
        /// Puts the chosen things behind the one below them.
        MoveDown,
        /// Puts the chosen things into the one above them.
        MoveIn,
        /// Takes the chosen things out of what they are in.
        MoveOut,
    ]
);

pub(crate) fn add_items(menus: &mut Menus) {
    menus.shortcut("alt-up", Box::new(MoveUp), KEYS);
    menus.shortcut("alt-down", Box::new(MoveDown), KEYS);
    menus.shortcut("alt-right", Box::new(MoveIn), KEYS);
    menus.shortcut("alt-left", Box::new(MoveOut), KEYS);
    for (order, (name, action)) in (10..).step_by(10).zip(all()) {
        menus.boxed_command(Place(MenuName::Edit, 45, order), name, action);
    }
}

fn all() -> [(Text, Box<dyn Action>); 4] {
    [
        (Text::new("scene_tree.move_up"), Box::new(MoveUp)),
        (Text::new("scene_tree.move_down"), Box::new(MoveDown)),
        (Text::new("scene_tree.move_in"), Box::new(MoveIn)),
        (Text::new("scene_tree.move_out"), Box::new(MoveOut)),
    ]
}

/// Says why one of the commands can do nothing now.
pub(crate) fn why_not(action: &dyn Action) -> Option<Text> {
    let is_ours = all().iter().any(|(_, own)| own.partial_eq(action));
    is_ours.then(|| Text::new("things.why_not"))
}

/// A name that a person types.
pub(super) struct Renaming {
    pub(super) thing: ThingNumber,
    pub(super) input: Entity<InputState>,
    _hears: Subscription,
}

pub(super) fn into(thing: Option<ThingNumber>) -> ThingHolder {
    thing.map_or(ThingHolder::Top, |thing| ThingHolder::Thing {
        thing,
        relationship: CHILDREN.into(),
    })
}

impl SceneTree {
    /// Shows a field in the row of the thing that was chosen last.
    pub(super) fn begin_to_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(thing) = self.chosen.last().copied() else {
            return;
        };
        if self.renaming.as_ref().is_some_and(|it| it.thing == thing) {
            return;
        }
        let now = self.rows.own_name(thing).unwrap_or_default().to_owned();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(now));
        let hears = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => {
                this.rename(cx);
                this.tree.focus_handle(cx).focus(window, cx);
            }
            InputEvent::Change => this.tell_typed(cx),
            // As in the file managers of the systems, a click elsewhere keeps the name.
            InputEvent::Blur => this.rename(cx),
            InputEvent::Focus => {}
        });
        input.focus_handle(cx).focus(window, cx);
        // The first letter then replaces the old name.
        input.update(cx, |input, cx| input.select_all(window, cx));
        self.renaming = Some(Renaming {
            thing,
            input,
            _hears: hears,
        });
        cx.notify();
    }

    pub(super) fn rename(&mut self, cx: &mut Context<Self>) {
        let Some(renaming) = self.renaming.take() else {
            return;
        };
        cx.notify();
        if let Some(edit) = self.edit_of(&renaming, cx) {
            self.edit(edit, |_, _, _| {}, cx);
        }
        self.tell_typed(cx);
    }

    /// Returns what the typed name changes, when it is another one. A thing can have none.
    fn edit_of(&self, renaming: &Renaming, cx: &App) -> Option<SceneEdit> {
        let thing = renaming.thing;
        let name = renaming.input.read(cx).value();
        let name = Some(name.trim()).filter(|name| !name.is_empty());
        (name != self.rows.own_name(thing)).then(|| SceneEdit::Rename {
            thing,
            name: name.map(Into::into),
        })
    }

    /// Lets a save and a close know of a name that is still typed.
    pub(super) fn tell_typed(&self, cx: &mut Context<Self>) {
        let renaming = self.renaming.as_ref();
        let typed = renaming.and_then(|it| self.edit_of(it, cx));
        let scene = self.scene.clone().filter(|_| typed.is_some());
        self.scenes
            .update(cx, |scenes, cx| scenes.is_typed_for(FIELDS, scene, cx));
    }

    pub(super) fn stop_renaming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.renaming = None;
        self.tell_typed(cx);
        self.tree.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// Removes the chosen things. The one beside them is chosen then, so that the keys go on from there.
    pub(super) fn delete(&mut self, cx: &mut Context<Self>) {
        let Some(scene) = self.scene.clone().filter(|_| !self.chosen.is_empty()) else {
            return;
        };
        // The rows can be older than the last edit. The desk answers this right before it removes the things.
        let question = ReadTree {
            scene: scene.clone(),
        };
        let Some(before) = self.scenes.read(cx).ask(question) else {
            return;
        };
        let (things, found) = (self.chosen.clone(), self.found.clone());
        let has_hidden = self.engine.read(cx).has_hidden_inside(&scene, &things);
        let edit = SceneEdit::Remove {
            things: things.clone(),
        };
        let question = Self::command(scene.clone(), edit);
        self.change_behind(
            async move { before.answer().await.map_or_default(Rows::new) },
            question,
            move |this, rows, edited, cx| {
                let next = rows.behind_or_before(&things, found.as_deref());
                this.go_on_with(next.into_iter().collect(), cx);
                if let Some(step) = edited.step.filter(|_| has_hidden) {
                    hidden::say_gone(this.engine.clone(), scene, step, cx);
                }
            },
            cx,
        );
    }

    fn edit(
        &mut self,
        edit: SceneEdit,
        then: impl FnOnce(&mut Self, SceneEdited, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(scene) = self.scene.clone() else {
            return;
        };
        self.change(Self::command(scene, edit), then, cx);
    }

    fn command(scene: PathInProject, edit: SceneEdit) -> EditScene {
        let command = SceneCommand {
            name: None,
            author: SceneAuthor::Person,
            edits: vec![edit],
            gesture: None,
        };
        EditScene { scene, command }
    }

    pub(super) fn move_up(&mut self, cx: &mut Context<Self>) {
        let things = self.rows.outer(&self.chosen);
        if let Some(first) = things.first()
            && let [Some(before), _] = self.rows.beside(*first)
        {
            self.place(things, ThingPlace::Before(before), cx);
        }
    }

    pub(super) fn move_down(&mut self, cx: &mut Context<Self>) {
        let things = self.rows.outer(&self.chosen);
        if let Some(last) = things.last()
            && let [_, Some(behind)] = self.rows.beside(*last)
        {
            self.place(things, ThingPlace::After(behind), cx);
        }
    }

    pub(super) fn move_in(&mut self, cx: &mut Context<Self>) {
        let things = self.rows.outer(&self.chosen);
        if let Some(first) = things.first()
            && let [Some(before), _] = self.rows.beside(*first)
        {
            self.place(things, ThingPlace::LastIn(into(Some(before))), cx);
        }
    }

    pub(super) fn move_out(&mut self, cx: &mut Context<Self>) {
        let things = self.rows.outer(&self.chosen);
        let around = things.first().and_then(|it| self.rows.around(*it).next());
        if let Some(around) = around {
            self.place(things, ThingPlace::After(around), cx);
        }
    }

    /// Puts things somewhere else in the tree. What they go into opens, so that a person sees them there.
    pub(super) fn place(
        &mut self,
        things: Vec<ThingNumber>,
        place: ThingPlace,
        cx: &mut Context<Self>,
    ) {
        let Some(scene) = self.scene.clone() else {
            return;
        };
        let opens = match &place {
            ThingPlace::FirstIn(ThingHolder::Thing { thing, .. })
            | ThingPlace::LastIn(ThingHolder::Thing { thing, .. }) => Some(id(*thing)),
            _ => None,
        };
        let question = PlaceThings {
            scene,
            things,
            place,
            author: SceneAuthor::Person,
        };
        let then = move |this: &mut Self, edited: SceneEdited, cx: &mut Context<Self>| {
            this.says = edited.note.as_ref().map(reasons::note);
            cx.notify();
            if let Some(opens) = opens {
                this.open_rows().insert(opens);
                this.fill(cx);
            }
        };
        self.change(question, then, cx);
    }

    /// Asks the desk for a change, and says below the tree why it did not work.
    fn change<Q: Ask<Answer = SceneEdited>>(
        &mut self,
        question: Q,
        then: impl FnOnce(&mut Self, SceneEdited, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let then =
            move |this: &mut Self, (), edited, cx: &mut Context<Self>| then(this, edited, cx);
        self.change_behind(std::future::ready(()), question, then, cx);
    }

    /// Does the same with something that the desk was asked before it.
    fn change_behind<Q: Ask<Answer = SceneEdited>, B: 'static>(
        &mut self,
        before: impl Future<Output = B> + 'static,
        question: Q,
        then: impl FnOnce(&mut Self, B, SceneEdited, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.says = None;
        cx.notify();
        let Some(changed) = self.scenes.read(cx).ask(question) else {
            return;
        };
        // The next key is for what this leaves chosen.
        let until = self.engine.update(cx, |engine, _| engine.hold_the_row());
        cx.spawn(async move |this, cx| {
            let before = before.await;
            let changed = changed.answer().await;
            // Fails when the panel closed in the meantime.
            drop(this.update(cx, |this, cx| match changed {
                Ok(edited) => then(this, before, edited, cx),
                Err(error) => {
                    this.says = Some(reasons::not_changed(&error));
                    cx.notify();
                }
            }));
            drop(until);
        })
        .detach();
    }
}

/// Lets the keys and the menus reach a command of the panel.
pub(super) fn hears(
    tree: &Entity<SceneTree>,
    does: fn(&mut SceneTree, &mut Window, &mut Context<SceneTree>),
) -> impl Fn(&mut Window, &mut App) + Clone + 'static {
    let tree = tree.clone();
    move |window, cx| {
        let (now, tree) = (tree.read(cx), tree.clone());
        let (engine, Some(scene)) = (now.engine.clone(), now.scene.clone()) else {
            return;
        };
        let needs = Needs::Choice(scene.clone());
        in_order_with(&engine.clone(), needs, window, cx, move |window, cx| {
            if tree.read(cx).scene.as_ref() != Some(&scene) {
                // Another tab came, and only the rows of its scene are left.
                return refuse(&engine, &scene, reasons::CLICK_UNCLEAR, cx);
            }
            let chosen = engine.read(cx).selected(&scene).to_vec();
            tree.update(cx, |tree, cx| {
                tree.chosen = chosen;
                does(tree, window, cx);
            });
        });
    }
}
