// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The fields that a person can change. Each change is one edit, and one step to undo.

use std::collections::BTreeSet;

use gpui_kit::component::IndexPath;
use gpui_kit::component::color_picker::ColorPickerState;
use gpui_kit::component::input::{
    InputEvent, InputState, MaskPattern, NumberInputEvent, TextareaState,
};
use gpui_kit::component::searchable_list::SearchableListItem;
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::component::{Colorize, WindowExt};
use gpui_kit::{
    App, AppContext, Context, Entity, EntityInputHandler, Hsla, SharedString, Subscription, Window,
};
use wrensmith_link::message::{
    EditScene, PathInProject, SceneAuthor, SceneCommand, SceneEdit, ThingNumber,
};

use super::colour::colour_in;
use super::content::{Field, OneNumber, Part, Row};
use super::texts;
pub(super) use super::texts::NoValue;
use super::{Inspector, Shows, names};
use crate::language::Text;
use crate::scenes::reasons::not_changed;

/// Which field it is: its part, the way to its value, and which one of several beside each other. The name of the
/// thing has no part.
#[derive(Clone, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Key {
    pub(super) part: String,
    pub(super) way: String,
    pub(super) at: usize,
}

impl Key {
    pub(super) fn of(row: &Row, at: usize) -> Self {
        Self {
            part: row.part.clone(),
            way: row.way.clone(),
            at,
        }
    }

    /// The field with the name of the thing.
    pub(super) fn name() -> Self {
        Self::default()
    }

    fn is_name(&self) -> bool {
        self.part.is_empty()
    }
}

/// Why the last change did not work, for the words under its field.
pub(super) struct Refused {
    pub(super) key: Key,
    pub(super) words: SharedString,
}

/// Degrees that a person typed for a rotation. Several sets of degrees mean the same one.
pub(super) struct TypedTurn {
    pub(super) scene: PathInProject,
    thing: ThingNumber,
    /// The four numbers that the file got for it.
    turn: [String; 4],
    typed: [String; 3],
}

/// The state of a field of GPUI Kit, with what it had when nobody typed. That is what the field made of the value,
/// because it can leave out signs.
pub(super) enum Editor {
    Line {
        input: Entity<InputState>,
        was: String,
        _hears: [Subscription; 2],
    },
    Text {
        input: Entity<TextareaState>,
        was: String,
        _hears: Subscription,
    },
    Choice {
        select: Entity<SelectState<Vec<Choice>>>,
        all: Vec<String>,
        _hears: Subscription,
    },
    Colour {
        picker: Entity<ColorPickerState>,
        was: Hsla,
        /// Somebody chose a colour, perhaps the same one.
        chose: bool,
        _hears: [Subscription; 3],
    },
}

/// A choice in the code, which a person reads in words.
#[derive(Clone, Debug)]
pub(super) struct Choice(String);

impl SearchableListItem for Choice {
    type Value = String;

    fn title(&self) -> SharedString {
        names::in_words(&self.0).into()
    }

    fn value(&self) -> &String {
        &self.0
    }
}

/// What a field shows when nobody types in it.
enum Now {
    Line(String),
    Text(String),
    Choice(Vec<String>, String),
    Colour(Hsla),
}

impl Editor {
    fn is_for(&self, now: &Now) -> bool {
        match (self, now) {
            (Self::Line { .. }, Now::Line(_))
            | (Self::Text { .. }, Now::Text(_))
            | (Self::Colour { .. }, Now::Colour(_)) => true,
            (Self::Choice { all, .. }, Now::Choice(other, _)) => all == other,
            _ => false,
        }
    }

    /// Returns what a person typed and did not send yet.
    pub(super) fn typed(&self, cx: &App) -> Option<String> {
        let (now, was) = match self {
            Self::Line { input, was, .. } => (input.read(cx).value(), was),
            Self::Text { input, was, .. } => (input.read(cx).value(), was),
            Self::Colour { .. } => {
                return self.colour(false, cx).transpose().map(|_| String::new());
            }
            Self::Choice { .. } => return None,
        };
        (now.as_ref() != was).then(|| now.to_string())
    }

    /// Returns another colour than before, which no scene has yet. The same one counts when its file is not right.
    pub(super) fn colour(&self, is_file_wrong: bool, cx: &App) -> Result<Option<Hsla>, NoValue> {
        let Self::Colour {
            picker, was, chose, ..
        } = self
        else {
            return Ok(None);
        };
        let now = colour_in(picker, cx)?;
        let is_new = |now: &Hsla| now.to_hex() != was.to_hex() || (*chose && is_file_wrong);
        Ok(now.filter(is_new))
    }

    fn show(&mut self, now: Now, window: &mut Window, cx: &mut App) {
        match (self, now) {
            (Self::Line { input, was, .. }, Now::Line(text)) => {
                *was = input.update(cx, |input, cx| {
                    if input.value().as_ref() != text {
                        input.set_value(text, window, cx);
                    }
                    input.value().to_string()
                });
            }
            (Self::Text { input, was, .. }, Now::Text(text)) => {
                *was = input.update(cx, |input, cx| {
                    if input.value().as_ref() != text {
                        input.set_value(text, window, cx);
                    }
                    input.value().to_string()
                });
            }
            (Self::Choice { select, .. }, Now::Choice(_, value)) => {
                select.update(cx, |select, cx| {
                    if select.selected_value() != Some(&value) {
                        select.set_selected_value(&value, window, cx);
                    }
                });
            }
            (
                Self::Colour {
                    picker, was, chose, ..
                },
                Now::Colour(colour),
            ) => {
                // While it is open the person moves it.
                let is_open = picker.read(cx).is_open();
                let is_shown = || matches!(colour_in(picker, cx), Ok(Some(now)) if now == colour);
                if !is_open && (*was != colour || !is_shown()) {
                    (*was, *chose) = (colour, false);
                    picker.update(cx, |picker, cx| picker.set_value(colour, window, cx));
                }
            }
            _ => {}
        }
    }
}

impl Inspector {
    /// Gives each value its field. A field in which somebody types keeps its text, unless the thing is another one.
    pub(super) fn fill(&mut self, is_another: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Shows::Thing(shown) = &self.shows else {
            return;
        };
        let mut keys = BTreeSet::new();
        if shown.has_engine {
            keys.insert(Key::name());
        }
        for part in &shown.content.parts {
            for row in part.rows.iter().chain(&part.more) {
                let count = match &row.field {
                    Field::Numbers(all) => all.len(),
                    Field::Turn(_) => 3,
                    Field::Heading | Field::Switch(_) | Field::Locked { .. } => 0,
                    _ => 1,
                };
                keys.extend((0..count).map(|at| Key::of(row, at)));
            }
        }
        self.editors.retain(|key, _| keys.contains(key));
        for key in keys {
            let Some(now) = self.now(&key) else {
                continue;
            };
            match self.editors.get_mut(&key) {
                // The scene has the new colour in a moment.
                Some(_) if !is_another && self.painting.iter().any(|it| it.is_for(&key)) => {}
                Some(editor) if editor.is_for(&now) => {
                    if is_another || editor.typed(cx).is_none() {
                        editor.show(now, window, cx);
                    }
                }
                _ => {
                    let editor = Self::editor(key.clone(), now, window, cx);
                    self.editors.insert(key, editor);
                }
            }
        }
    }

    /// Returns the degrees that the person typed for a rotation, when it is still that one.
    fn typed_degrees(&self, turn: &[String; 4]) -> Option<&[String; 3]> {
        let Shows::Thing(shown) = &self.shows else {
            return None;
        };
        let mut known = self.turns.iter().rev();
        let known = known.find(|known| {
            (&known.scene, known.thing, &known.turn) == (&shown.scene, shown.thing, turn)
        });
        known.map(|known| &known.typed)
    }

    /// Returns the degrees of a rotation for its fields.
    fn degrees(&self, turn: &[String; 4]) -> [String; 3] {
        let typed = self.typed_degrees(turn).cloned();
        typed.unwrap_or_else(|| texts::degrees_for_person(self.exact_degrees(turn)))
    }

    /// Returns the same with all digits, so that a change around one axis moves nothing around the others.
    fn exact_degrees(&self, turn: &[String; 4]) -> [f64; 3] {
        let number = |text: &String| texts::read_number(text).unwrap_or_default();
        self.typed_degrees(turn).map_or_else(
            || texts::degrees_of(turn.each_ref().map(number)),
            |typed| typed.each_ref().map(number),
        )
    }

    fn editor(key: Key, now: Now, window: &mut Window, cx: &mut Context<Self>) -> Editor {
        match now {
            Now::Line(text) => {
                // NOTE: gpui-base 1.2.0, `NumberInput`: without a mask of ours it takes a comma and an exponent out
                // of a number, which makes it another one. Without a step it tells us about the arrow keys.
                let input = cx.new(|cx| {
                    let mut input = InputState::new(window, cx)
                        .mask_pattern(MaskPattern::None)
                        .default_value(text);
                    input.set_step(None, window, cx);
                    input
                });
                let was = input.read(cx).value().to_string();
                let of_steps = key.clone();
                let steps =
                    cx.subscribe_in(&input, window, move |this, input, event, window, cx| {
                        let unit = this.row(&of_steps).and_then(|row| row.unit.clone());
                        count(unit.as_deref(), input, event, window, cx);
                    });
                let hears = cx.subscribe_in(
                    &input,
                    window,
                    move |this, _, event: &InputEvent, window, cx| match event {
                        InputEvent::PressEnter { .. } | InputEvent::Blur => {
                            this.send(&key, window, cx);
                        }
                        InputEvent::Change => cx.notify(),
                        InputEvent::Focus => {}
                    },
                );
                Editor::Line {
                    input,
                    was,
                    _hears: [hears, steps],
                }
            }
            Now::Text(text) => {
                let input = cx.new(|cx| {
                    TextareaState::new(window, cx)
                        .submit_on_enter(true)
                        .default_value(text)
                });
                let was = input.read(cx).value().to_string();
                let hears = cx.subscribe_in(
                    &input,
                    window,
                    move |this, _, event: &InputEvent, window, cx| {
                        cx.notify();
                        let is_done = match event {
                            // With Shift it begins a new line.
                            InputEvent::PressEnter { shift, .. } => !shift,
                            InputEvent::Blur => true,
                            _ => false,
                        };
                        if is_done {
                            this.send(&key, window, cx);
                        }
                    },
                );
                Editor::Text {
                    input,
                    was,
                    _hears: hears,
                }
            }
            Now::Choice(all, now) => {
                let at = all.iter().position(|choice| *choice == now);
                let items: Vec<_> = all.iter().cloned().map(Choice).collect();
                let select =
                    cx.new(|cx| SelectState::new(items, at.map(IndexPath::new), window, cx));
                let hears = cx.subscribe_in(
                    &select,
                    window,
                    move |this, _, event: &SelectEvent<Vec<Choice>>, window, cx| {
                        let SelectEvent::Confirm(Some(choice)) = event else {
                            return;
                        };
                        this.choose(&key, choice, window, cx);
                    },
                );
                Editor::Choice {
                    select,
                    all,
                    _hears: hears,
                }
            }
            Now::Colour(was) => Self::colour_editor(key, was, window, cx),
        }
    }

    /// Returns the fields that one edit changes, which are three for a rotation.
    pub(super) fn beside(&mut self, key: &Key) -> impl Iterator<Item = &mut Editor> {
        let row = self.row(key);
        let is_turn = row.is_some_and(|row| matches!(row.field, Field::Turn(_)));
        let all = self.editors.iter_mut();
        let same = all.filter(move |(other, _)| {
            (is_turn || other.at == key.at) && other.part == key.part && other.way == key.way
        });
        same.map(|(_, editor)| editor)
    }

    /// Sends what a person typed in a field, when that is new.
    pub(super) fn send(&mut self, key: &Key, window: &mut Window, cx: &mut Context<Self>) {
        let is_typed = self.has_typed(key, cx);
        let Some((scene, _)) = shown_thing(&self.shows).filter(|_| is_typed) else {
            return;
        };
        self.refused = None;
        let edit = match self.new_colour(key, cx) {
            Ok(Some(colour)) => return self.send_colour(key, colour, window, cx),
            Ok(None) => self.edit(key, cx),
            Err(why) => Err(why),
        };
        match edit {
            Ok(Some(edit)) => self.ask_for(scene, edit, Some((key.clone(), window)), cx),
            Ok(None) => drop(self.put_back(key, window, cx)),
            // A question needs an answer first, and the person can repair the text after it.
            Err(why) if window.has_active_dialog(cx) => {
                self.refused = Some(Refused {
                    key: key.clone(),
                    words: why.words().into(),
                });
            }
            Err(why) => {
                self.refuse(key.clone(), why.words().into(), window, cx);
            }
        }
        cx.notify();
    }

    /// Returns the edit for a typed text, or nothing when the value stays the same.
    pub(super) fn edit(&mut self, key: &Key, cx: &App) -> Result<Option<SceneEdit>, NoValue> {
        let Shows::Thing(shown) = &self.shows else {
            return Ok(None);
        };
        let Some(typed) = self.editors.get(key).and_then(|editor| editor.typed(cx)) else {
            return Ok(None);
        };
        let (scene, thing) = (shown.scene.clone(), shown.thing);
        if key.is_name() {
            let typed = typed.trim();
            let name = (!typed.is_empty()).then(|| typed.into());
            let is_new = typed != shown.content.name;
            return Ok(is_new.then_some(SceneEdit::Rename { thing, name }));
        }
        let Some(row) = self.row(key) else {
            return Ok(None);
        };
        let for_file = |one: &OneNumber| {
            let typed = texts::plain(&typed, row.unit.as_deref()).unwrap_or_default();
            texts::number_for_file(&typed, one.number, of_one(row), &one.limits)
                .map(|text| (text != one.text).then_some(text))
        };
        let (way, value) = match &row.field {
            Field::Number(one) => (key.way.clone(), for_file(one)?),
            Field::Numbers(all) => {
                let Some((name, one)) = all.get(key.at) else {
                    return Ok(None);
                };
                let inside = if key.way.is_empty() {
                    name.clone()
                } else {
                    format!("{}.{name}", key.way)
                };
                (inside, for_file(one)?)
            }
            Field::Turn(before) => {
                let mut degrees = self.exact_degrees(before);
                let mut typed = self.degrees(before);
                for (at, (degrees, typed)) in degrees.iter_mut().zip(&mut typed).enumerate() {
                    let beside = Key { at, ..key.clone() };
                    let editor = self.editors.get(&beside);
                    if let Some(new) = editor.and_then(|editor| editor.typed(cx)) {
                        let new = texts::plain(&new, row.unit.as_deref());
                        *typed = new.ok_or(NoValue::Number)?;
                        *degrees = texts::read_number(typed).ok_or(NoValue::Number)?;
                    }
                }
                let turn = texts::turn_for_file(degrees).ok_or(NoValue::Number)?;
                let [x, y, z, w] = &turn;
                let value = format!("glam::Quat {{ x: {x}, y: {y}, z: {z}, w: {w} }}");
                let is_new = turn != *before;
                self.turns.push(TypedTurn {
                    scene,
                    thing,
                    turn,
                    typed,
                });
                (key.way.clone(), is_new.then_some(value))
            }
            Field::Text(before) => {
                let value = (typed != *before).then(|| texts::text_for_file(&typed));
                (key.way.clone(), value)
            }
            _ => return Ok(None),
        };
        Ok(value.map(|value| SceneEdit::SetValue {
            things: vec![thing],
            part: key.part.as_str().into(),
            field: way.into(),
            value: value.into(),
        }))
    }

    pub(super) fn part(&self, key: &Key) -> Option<&Part> {
        let Shows::Thing(shown) = &self.shows else {
            return None;
        };
        let mut parts = shown.content.parts.iter();
        parts.find(|part| part.kind == key.part)
    }

    pub(super) fn row(&self, key: &Key) -> Option<&Row> {
        let Shows::Thing(shown) = &self.shows else {
            return None;
        };
        let parts = shown.content.parts.iter();
        let mut rows = parts.flat_map(|part| part.rows.iter().chain(&part.more));
        rows.find(|row| row.part == key.part && row.way == key.way)
    }

    fn choose(&mut self, key: &Key, choice: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(part), Some(row)) = (self.part(key), self.row(key)) else {
            return;
        };
        let Field::Choice { kind, now, .. } = &row.field else {
            return;
        };
        if now == choice {
            return;
        }
        let value = format!("{kind}::{choice}");
        // The part itself is the choice.
        if key.way.is_empty() && part.is_in_file {
            let replace = |thing| SceneEdit::ReplacePart {
                things: vec![thing],
                part: key.part.as_str().into(),
                new: value.into(),
            };
            self.change(key, replace, window, cx);
        } else if key.way.is_empty() {
            let add = |thing| SceneEdit::AddPart {
                things: vec![thing],
                part: value.into(),
            };
            self.change(key, add, window, cx);
        } else {
            self.set(key, value, window, cx);
        }
    }

    /// Sets a whole value, as the file writes it.
    pub(super) fn set(
        &mut self,
        key: &Key,
        value: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let set = |thing| SceneEdit::SetValue {
            things: vec![thing],
            part: key.part.as_str().into(),
            field: key.way.as_str().into(),
            value: value.into(),
        };
        self.change(key, set, window, cx);
    }

    /// Lets a value be what it starts with.
    pub(super) fn reset(&mut self, key: &Key, window: &mut Window, cx: &mut Context<Self>) {
        let reset = |thing| SceneEdit::ResetValue {
            things: vec![thing],
            part: key.part.as_str().into(),
            field: key.way.as_str().into(),
        };
        self.change(key, reset, window, cx);
    }

    fn change(
        &mut self,
        key: &Key,
        edit: impl FnOnce(ThingNumber) -> SceneEdit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Shows::Thing(shown) = &self.shows {
            let (scene, edit) = (shown.scene.clone(), edit(shown.thing));
            self.refused = None;
            self.ask_for(scene, edit, Some((key.clone(), window)), cx);
            cx.notify();
        }
    }

    /// Asks the desk for an edit. With a field, a refusal is said under it.
    pub(super) fn ask_for(
        &mut self,
        scene: PathInProject,
        edit: SceneEdit,
        field: Option<(Key, &mut Window)>,
        cx: &mut Context<Self>,
    ) {
        let question = by_person(scene, edit);
        let scenes = self.project.read(cx).engine().read(cx).scenes().clone();
        let Some((key, window)) = field else {
            scenes.update(cx, |scenes, cx| scenes.change(question, cx));
            return;
        };
        let lost = self.says_of(&key, Text::new("inspector.not_taken"), cx);
        self.hold(&key, window, cx);
        let Some(answer) = scenes.read(cx).ask(question) else {
            return;
        };
        let thing = shown_thing(&self.shows);
        cx.spawn_in(window, async move |this, cx| {
            let Err(error) = answer.answer().await else {
                return;
            };
            if let Some(lost) = lost {
                scenes.update(cx, |scenes, _| scenes.did_not_take(lost));
            }
            drop(this.update_in(cx, |this, window, cx| {
                if shown_thing(&this.shows) == thing {
                    this.refuse(key, not_changed(&error), window, cx);
                }
            }));
        })
        .detach();
    }

    /// Notes that the text of a field is on its way, so that leaving the field does not send it again. Undo is for
    /// the scene from here on.
    fn hold(&mut self, key: &Key, window: &mut Window, cx: &mut App) {
        for editor in self.beside(key) {
            let Some(typed) = editor.typed(cx) else {
                continue;
            };
            match editor {
                // A new value forgets the steps of the typing.
                Editor::Line { input, was, .. } => {
                    was.clone_from(&typed);
                    input.update(cx, |input, cx| input.set_value(typed, window, cx));
                }
                Editor::Text { input, was, .. } => {
                    was.clone_from(&typed);
                    input.update(cx, |input, cx| input.set_value(typed, window, cx));
                }
                _ => {}
            }
        }
    }

    /// Says why a change did not work, and shows the value as it is.
    pub(super) fn refuse(
        &mut self,
        key: Key,
        words: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.put_back(&key, window, cx);
        self.refused = Some(Refused { key, words });
        cx.notify();
    }

    pub(super) fn is_not_painted(&mut self, key: Key, words: SharedString, cx: &mut Context<Self>) {
        // The next look at the thing gives the field its old colour.
        self.asked = None;
        self.refused = Some(Refused { key, words });
        cx.notify();
    }

    /// Closes an open picker with the colour from before.
    pub(super) fn colour_stays(&mut self, key: &Key, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Editor::Colour {
            picker, was, chose, ..
        }) = self.editors.get_mut(key)
            && picker.read(cx).is_open()
        {
            *chose = false;
            let was = *was;
            picker.update(cx, |picker, cx| {
                picker.set_value(was, window, cx);
                picker.set_open(false, cx);
            });
            cx.stop_propagation();
        }
    }

    /// Shows the value as it is again. Returns whether somebody had typed something else.
    pub(super) fn put_back(
        &mut self,
        key: &Key,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let typed = self.editors.get(key).and_then(|editor| editor.typed(cx));
        // A new field gets the value as it is.
        let now = self.now(key);
        if let (Some(editor), Some(now)) = (self.editors.get_mut(key), now) {
            editor.show(now, window, cx);
        }
        typed.is_some()
    }

    /// Returns what a field shows when nobody types in it.
    fn now(&self, key: &Key) -> Option<Now> {
        let Shows::Thing(shown) = &self.shows else {
            return None;
        };
        if key.is_name() {
            return Some(Now::Line(shown.content.name.clone()));
        }
        let row = self.row(key)?;
        Some(match &row.field {
            Field::Number(one) => Now::Line(number(one, row)),
            Field::Numbers(all) => Now::Line(number(&all.get(key.at)?.1, row)),
            Field::Turn(turn) => Now::Line(self.degrees(turn).get(key.at)?.clone()),
            Field::Text(text) => Now::Text(text.clone()),
            Field::Choice { choices, now, .. } => Now::Choice(choices.clone(), now.clone()),
            Field::Colour(colour) => Now::Colour(*colour),
            Field::Heading | Field::Switch(_) | Field::Locked { .. } => return None,
        })
    }
}

pub(super) fn shown_thing(now: &Shows) -> Option<(PathInProject, ThingNumber)> {
    match now {
        Shows::Thing(one) => Some((one.scene.clone(), one.thing)),
        _ => None,
    }
}

pub(super) fn by_person(scene: PathInProject, edit: SceneEdit) -> EditScene {
    let command = SceneCommand {
        name: None,
        author: SceneAuthor::Person,
        edits: vec![edit],
        gesture: None,
    };
    EditScene { scene, command }
}

/// Counts a number up or down for the arrow keys and the buttons of a field.
fn count(
    unit: Option<&str>,
    input: &Entity<InputState>,
    event: &NumberInputEvent,
    window: &mut Window,
    cx: &mut Context<Inspector>,
) {
    let NumberInputEvent::Step(action) = event;
    input.update(cx, |input, cx| {
        let text = input.value();
        if let Some(next) = texts::one_step(&text, unit, *action) {
            let all = 0..text.encode_utf16().count();
            // This way undo in the field takes it back.
            input.replace_text_in_range(Some(all), &next, window, cx);
        }
    });
}

fn of_one(row: &Row) -> f64 {
    texts::of_one(row.unit.as_deref())
}

fn number(one: &OneNumber, row: &Row) -> String {
    texts::number_for_person(&one.text, one.number, of_one(row))
}
