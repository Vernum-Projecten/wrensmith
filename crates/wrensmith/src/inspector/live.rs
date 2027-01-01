// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A value that changes while the pointer moves: a number that a person drags, or a colour in its picker.
//!
//! Each move is an ordinary edit, so the 3D view follows. All of them have one gesture, which makes them one step to
//! undo. The next one waits until the desk took the last one, so a slow scene gets fewer of them.

use gpui_kit::component::input::InputState;
use gpui_kit::{
    AnyElement, AppContext, Context, CursorStyle, Div, DragMoveEvent, Empty, Entity, Focusable,
    Hsla, InteractiveElement, IntoElement, Modifiers, MouseButton, Pixels, Render, Stateful,
    StatefulInteractiveElement, Styled, Window,
};
use wrensmith_desk::Pending;
use wrensmith_link::message::{
    PathInProject, ReadThing, SceneEdit, SceneText, ThingContent, ThingNumber,
};

use super::content::{Field, written_value};
use super::dragged::Dragged;
use super::editing::{Editor, Key, by_person, shown_thing};
use super::{Inspector, Shows};
use crate::scenes::reasons::not_changed;

/// With Shift a drag goes faster, and with Alt slower, as in other editors.
const FASTER: f64 = 10.;

/// The change that goes on.
pub(super) struct Live {
    key: Key,
    scene: PathInProject,
    thing: ThingNumber,
    gesture: u64,
    /// The desk has not answered the last edit.
    is_asking: bool,
    /// The newest edit, which waits for that answer.
    next: Option<SceneEdit>,
    /// The person let go.
    is_over: bool,
    /// What the file said before the first edit.
    before: Option<Pending<ThingContent>>,
    /// The part and the way of the value, when an edit has it already.
    place: Option<(SceneText, SceneText)>,
    what: Moves,
}

/// What changes.
pub(super) enum Moves {
    /// A number, with the last place of the pointer.
    Number(Pixels, Dragged),
    /// A colour that an edit has already.
    Colour(Hsla),
}

impl Live {
    pub(super) fn is_for(&self, key: &Key) -> bool {
        self.key == *key
    }

    /// Returns the last colour on its way to the scene, while the picker of this field is open.
    pub(super) fn colour_of(&self, key: &Key) -> Option<Hsla> {
        match self.what {
            Moves::Colour(colour) if self.is_for(key) && !self.is_over => Some(colour),
            _ => None,
        }
    }
}

/// What the pointer drags. Nothing is drawn beside it, because the number itself changes.
#[derive(Clone)]
struct DragNumber(Key);

impl Render for DragNumber {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

/// Lets a person drag a number by this element, which is its letter or its name. A click still goes to the field.
pub(super) fn with_drag(key: &Key, handle: Stateful<Div>, cx: &Context<Inspector>) -> AnyElement {
    let (begins, moves) = (cx.weak_entity(), key.clone());
    let ends = || {
        let key = key.clone();
        cx.listener(move |this, _, window, cx| this.live_ends(&key, window, cx))
    };
    handle
        .cursor(CursorStyle::ResizeLeftRight)
        .on_drag(DragNumber(key.clone()), move |drag, _, window, cx| {
            let key = drag.0.clone();
            let x = window.mouse_position().x;
            // Fails when the panel is going.
            drop(begins.update(cx, |this, cx| this.drag_begins(key, x, window, cx)));
            cx.new(|_| drag.clone())
        })
        .on_drag_move(
            cx.listener(move |this, event: &DragMoveEvent<DragNumber>, window, cx| {
                if event.drag(cx).0 == moves {
                    // Windows does not always tell that the button went up.
                    if event.event.pressed_button != Some(MouseButton::Left) {
                        cx.stop_active_drag(window);
                        this.live_ends(&moves, window, cx);
                        return;
                    }
                    cx.set_active_drag_cursor_style(CursorStyle::ResizeLeftRight, window);
                    let (x, held) = (event.event.position.x, event.event.modifiers);
                    this.drag_moves(x, held, window, cx);
                }
            }),
        )
        .on_mouse_up(MouseButton::Left, ends())
        .on_mouse_up_out(MouseButton::Left, ends())
        .into_any_element()
}

impl Inspector {
    fn drag_begins(&mut self, key: Key, x: Pixels, window: &mut Window, cx: &mut Context<Self>) {
        // What stands in another field comes first, and what somebody typed here is a step of its own.
        drop(self.send_each(window, cx));
        let Some(Editor::Line { input, .. }) = self.editors.get(&key) else {
            return;
        };
        let input: Entity<InputState> = input.clone();
        // Escape comes to the field then.
        input.focus_handle(cx).focus(window, cx);
        let text = input.read(cx).value();
        let number = self.row(&key).and_then(|row| {
            let one = match &row.field {
                Field::Number(one) => Some(one),
                Field::Numbers(all) => Some(&all.get(key.at)?.1),
                _ => None,
            };
            Dragged::new(&text, row.unit.as_deref(), one)
        });
        if let Some(number) = number {
            self.live_begins(key, Moves::Number(x, number), cx);
        }
    }

    fn drag_moves(
        &mut self,
        x: Pixels,
        held: Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_shown = self.live_is_shown();
        let Some(live) = self.live.as_mut().filter(|live| is_shown && !live.is_over) else {
            return;
        };
        let Moves::Number(last, number) = &mut live.what else {
            return;
        };
        let way = f64::from(f32::from(x - *last));
        *last = x;
        let speed = match (held.shift, held.alt) {
            (true, false) => FASTER,
            (false, true) => 1. / FASTER,
            _ => 1.,
        };
        let text = number.go(way * speed);
        let key = live.key.clone();
        if let Some(Editor::Line { input, .. }) = self.editors.get(&key) {
            input.update(cx, |input, cx| {
                if input.value().as_ref() != text {
                    input.set_value(text, window, cx);
                }
            });
        }
        // Nothing when the number is the same as after the last move.
        if let Ok(Some(edit)) = self.edit(&key, cx) {
            self.refused = None;
            self.hold(&key, window, cx);
            self.live_edit(edit, window, cx);
        }
        cx.notify();
    }

    /// Whether the thing is still in the panel.
    fn live_is_shown(&self) -> bool {
        let live = self.live.as_ref();
        live.is_some_and(|live| shown_thing(&self.shows) == Some((live.scene.clone(), live.thing)))
    }

    /// Begins a change. What the last one still has to send goes first.
    pub(super) fn live_begins(&mut self, key: Key, what: Moves, cx: &mut Context<Self>) {
        let Shows::Thing(shown) = &self.shows else {
            return;
        };
        let (scene, thing) = (shown.scene.clone(), shown.thing);
        self.live_sends_all(cx);
        let scenes = self.project.read(cx).engine().read(cx).scenes().clone();
        let before = scenes.read(cx).ask(ReadThing {
            scene: scene.clone(),
            thing,
        });
        self.live = Some(Live {
            key,
            scene,
            thing,
            gesture: scenes.update(cx, |scenes, _| scenes.new_gesture()),
            is_asking: false,
            next: None,
            is_over: false,
            before,
            place: None,
            what,
        });
    }

    /// Sends what waits for the desk. It takes the questions in their order, so a save behind this has it.
    pub(super) fn live_sends_all(&mut self, cx: &mut Context<Self>) {
        if let Some(live) = &mut self.live
            && let Some(edit) = live.next.take()
        {
            let question = by_person(live.scene.clone(), edit, Some(live.gesture));
            let scenes = self.project.read(cx).engine().read(cx).scenes().clone();
            scenes.update(cx, |scenes, cx| scenes.change(question, cx));
        }
    }

    pub(super) fn live_edit_of(
        &mut self,
        colour: Hsla,
        edit: SceneEdit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(live) = &mut self.live {
            live.what = Moves::Colour(colour);
        }
        self.live_edit(edit, window, cx);
    }

    /// Sends an edit, or keeps it until the desk took the last one.
    pub(super) fn live_edit(
        &mut self,
        edit: SceneEdit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(live) = &mut self.live else {
            return;
        };
        if let SceneEdit::SetValue { part, field, .. } = &edit {
            live.place = Some((part.clone(), field.clone()));
        }
        if live.is_asking {
            live.next = Some(edit);
            return;
        }
        let gesture = live.gesture;
        let question = by_person(live.scene.clone(), edit, Some(gesture));
        let scenes = self.project.read(cx).engine().read(cx).scenes().read(cx);
        let Some(answer) = scenes.ask(question) else {
            self.live = None;
            return;
        };
        live.is_asking = true;
        cx.spawn_in(window, async move |this, cx| {
            let answer = answer.answer().await;
            drop(this.update_in(cx, |this, window, cx| {
                let is_shown = this.live_is_shown();
                let Some(live) = this.live.as_mut().filter(|live| live.gesture == gesture) else {
                    return;
                };
                live.is_asking = false;
                let (next, is_over, key) = (live.next.take(), live.is_over, live.key.clone());
                match (answer, next) {
                    (Err(error), _) => {
                        this.live = None;
                        cx.stop_active_drag(window);
                        if is_shown {
                            this.refuse(key, not_changed(&error), window, cx);
                        }
                    }
                    (Ok(_), Some(next)) => this.live_edit(next, window, cx),
                    (Ok(_), None) if is_over => this.live_is_done(window, cx),
                    (Ok(_), None) => {}
                }
            }));
        })
        .detach();
    }

    /// The person let go of this value.
    pub(super) fn live_ends(&mut self, key: &Key, window: &mut Window, cx: &mut Context<Self>) {
        let Some(live) = self.live.as_mut().filter(|live| live.is_for(key)) else {
            return;
        };
        live.is_over = true;
        if !live.is_asking {
            self.live_is_done(window, cx);
        }
    }

    /// Lets the field show again what the scene has.
    fn live_is_done(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.live = None;
        self.asked = None;
        self.look(window, cx);
    }

    /// Ends a change whose end nobody heard: its field is gone, or the person let go while the panel was hidden.
    pub(super) fn live_ends_alone(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(live) = &self.live else {
            return;
        };
        let has_field = self.editors.contains_key(&live.key);
        let is_held = !matches!(live.what, Moves::Number(..)) || cx.has_active_drag();
        if has_field && (is_held || live.is_over) {
            return;
        }
        self.live_sends_all(cx);
        if self.live.take().is_some_and(|live| !live.is_over) && !has_field {
            cx.stop_active_drag(window);
        }
    }

    /// Takes a change back while it goes on. Returns whether this value was changing.
    pub(super) fn live_is_called_off(
        &mut self,
        key: &Key,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.live_ends_alone(window, cx);
        let is_it = |live: &mut Live| live.is_for(key) && !live.is_over;
        let Some(live) = self.live.take_if(is_it) else {
            return false;
        };
        cx.stop_active_drag(window);
        let scenes = self.project.read(cx).engine().read(cx).scenes().read(cx);
        // The desk takes the questions in their order, so this has the last edit too.
        let answer = scenes.call_off(live.scene.clone(), live.gesture);
        let after = scenes.ask(ReadThing {
            scene: live.scene.clone(),
            thing: live.thing,
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Some(answer) = answer
                && let Err(error) = answer.answer().await
            {
                tracing::warn!(%error, "a drag was not taken back");
            }
            let (scene, rest) = (live.scene.clone(), what_is_left(live, after).await);
            drop(this.update_in(cx, |this, window, cx| {
                if let Some(rest) = rest {
                    this.ask_for(scene, rest, None, cx);
                }
                this.asked = None;
                this.look(window, cx);
            }));
        })
        .detach();
        true
    }
}

/// Returns the edit that brings the value back when the desk could not take all of it back. A save ends a gesture, and
/// so does an edit of somebody else.
async fn what_is_left(live: Live, after: Option<Pending<ThingContent>>) -> Option<SceneEdit> {
    let (part, field) = live.place?;
    let before = live.before?.answer().await.ok()?;
    let after = after?.answer().await.ok()?;
    let value = written_value(&before, part.as_str(), field.as_str());
    if value == written_value(&after, part.as_str(), field.as_str()) {
        return None;
    }
    let things = vec![live.thing];
    Some(match value {
        Some(value) => SceneEdit::SetValue {
            things,
            part,
            field,
            value: value.into(),
        },
        None => SceneEdit::ResetValue {
            things,
            part,
            field,
        },
    })
}
