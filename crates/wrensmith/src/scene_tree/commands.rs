// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person does with the chosen things. Each of these is one step of undo.

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    Action, App, AppContext, Context, Entity, Focusable, SharedString, Subscription, Window,
    actions,
};
use wrensmith_desk::{Ask, DeskError};
use wrensmith_link::message::{
    EditScene, PlaceThings, Refusal, SceneAuthor, SceneCommand, SceneEdit, ThingHolder,
    ThingNumber, ThingPlace,
};

use super::SceneTree;
use super::rows::id;
use crate::language::Text;
use crate::menus::{MenuName, Menus, Place};
use crate::scenes::reasons;

/// The key context of the panel.
pub(super) const KEY_CONTEXT: &str = "SceneTree";

const CHILDREN: &str = "bevy_ecs::hierarchy::Children";

actions!(
    scene_tree,
    [
        /// Gives the chosen thing another name.
        Rename,
        /// Removes the chosen things, with everything in them.
        Delete,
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
    menus.shortcut("f2", Box::new(Rename), KEY_CONTEXT);
    menus.shortcut("delete", Box::new(Delete), KEY_CONTEXT);
    // The large key of a Mac is this one.
    menus.shortcut("backspace", Box::new(Delete), KEY_CONTEXT);
    menus.shortcut("alt-up", Box::new(MoveUp), KEY_CONTEXT);
    menus.shortcut("alt-down", Box::new(MoveDown), KEY_CONTEXT);
    menus.shortcut("alt-right", Box::new(MoveIn), KEY_CONTEXT);
    menus.shortcut("alt-left", Box::new(MoveOut), KEY_CONTEXT);
    for (order, (name, action)) in (10..).step_by(10).zip(all()) {
        menus.boxed_command(Place(MenuName::Edit, 45, order), name, action);
    }
}

fn all() -> [(Text, Box<dyn Action>); 6] {
    [
        (Text::new("scene_tree.rename"), Box::new(Rename)),
        (Text::new("scene_tree.delete"), Box::new(Delete)),
        (Text::new("scene_tree.move_up"), Box::new(MoveUp)),
        (Text::new("scene_tree.move_down"), Box::new(MoveDown)),
        (Text::new("scene_tree.move_in"), Box::new(MoveIn)),
        (Text::new("scene_tree.move_out"), Box::new(MoveOut)),
    ]
}

/// Says why one of the commands can do nothing now.
pub(crate) fn why_not(action: &dyn Action) -> Option<Text> {
    let is_ours = all().iter().any(|(_, own)| own.partial_eq(action));
    is_ours.then(|| Text::new("scene_tree.why_not"))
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
            // As in the file managers of the systems, a click elsewhere keeps the name.
            InputEvent::Blur => this.rename(cx),
            InputEvent::Change | InputEvent::Focus => {}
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

    fn rename(&mut self, cx: &mut Context<Self>) {
        let Some(Renaming { thing, input, .. }) = self.renaming.take() else {
            return;
        };
        cx.notify();
        let name = input.read(cx).value();
        let name = Some(name.trim()).filter(|name| !name.is_empty());
        if name != self.rows.own_name(thing) {
            let name = name.map(Into::into);
            self.edit(SceneEdit::Rename { thing, name }, |_, _| {}, cx);
        }
    }

    pub(super) fn stop_renaming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.renaming = None;
        self.tree.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// Removes the chosen things. The one beside them is chosen then, so that the keys go on from there.
    pub(super) fn delete(&mut self, cx: &mut Context<Self>) {
        let things = self.rows.outer(&self.chosen);
        let (Some(first), Some(last)) = (things.first(), things.last()) else {
            return;
        };
        let [_, behind] = self.rows.beside(*last);
        let [before, _] = self.rows.beside(*first);
        let next = behind
            .or(before)
            .or_else(|| self.rows.around(*first).next())
            .filter(|next| !things.contains(next));
        let next: Vec<_> = next.into_iter().collect();
        self.edit(
            SceneEdit::Remove { things },
            move |this, cx| this.choose(next, cx),
            cx,
        );
    }

    fn edit(
        &mut self,
        edit: SceneEdit,
        then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(scene) = self.scene.clone() else {
            return;
        };
        let command = SceneCommand {
            name: None,
            author: SceneAuthor::Person,
            edits: vec![edit],
            gesture: None,
        };
        self.change(EditScene { scene, command }, then, cx);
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
        let then = move |this: &mut Self, cx: &mut Context<Self>| {
            if let Some(opens) = opens {
                this.open_rows().insert(opens);
                this.fill(cx);
            }
        };
        self.change(question, then, cx);
    }

    /// Asks the desk for a change, and says below the tree why it did not work.
    fn change<Q: Ask>(
        &mut self,
        question: Q,
        then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) where
        Q::Answer: 'static,
    {
        self.refused = None;
        cx.notify();
        let Some(changed) = self.scenes.read(cx).ask(question) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let changed = changed.answer().await;
            // Fails when the panel closed in the meantime.
            drop(this.update(cx, |this, cx| match changed {
                Ok(_) => then(this, cx),
                Err(error) => {
                    this.refused = Some(words(&error));
                    cx.notify();
                }
            }));
        })
        .detach();
    }
}

fn words(error: &DeskError) -> SharedString {
    match error {
        DeskError::Refused(Refusal::EditRefused {
            problem, reason, ..
        }) => reasons::words(reason.as_ref(), problem).into(),
        error => {
            tracing::warn!(%error, "a scene did not change");
            Text::new("scene_tree.not_changed").into()
        }
    }
}

/// Lets the keys and the menus reach a command of the panel.
pub(super) fn hears(
    tree: &Entity<SceneTree>,
    does: fn(&mut SceneTree, &mut Window, &mut Context<SceneTree>),
) -> impl Fn(&mut Window, &mut App) + 'static {
    let tree = tree.clone();
    move |window, cx| tree.update(cx, |tree, cx| does(tree, window, cx))
}
