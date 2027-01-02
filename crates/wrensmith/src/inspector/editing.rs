// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The fields that a person can change. Each change is one edit, and one step to undo.

use std::collections::BTreeSet;

use gpui_kit::component::IndexPath;
use gpui_kit::component::WindowExt;
use gpui_kit::component::input::{
    InputEvent, InputState, MaskPattern, NumberInputEvent, TextareaState,
};
use gpui_kit::component::searchable_list::SearchableListItem;
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::{App, AppContext, Context, Entity, EntityInputHandler, SharedString, Window};
use wrensmith_link::message::{
    EditScene, PathInProject, SceneAuthor, SceneCommand, SceneEdit, ThingNumber,
};

use super::chooser::Chooser;
use super::content::{Field, OneNumber, Part, Row};
use super::curves;
pub(super) use super::fields::Editor;
use super::fields::{Choice, Now};
use super::texts;
pub(super) use super::texts::NoValue;
use super::texts::Number;
use super::{Inspector, Shows};
use crate::project::Project;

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

/// Why the last change did not work, or what became of it, for the words under its field.
pub(super) struct Refused {
    pub(super) key: Key,
    pub(super) words: SharedString,
    /// The scene has a value for it, such as the limit that it went past.
    pub(super) is_taken: bool,
}

impl Inspector {
    /// Gives each value its field. A field in which somebody types keeps its text, unless the thing is another one.
    pub(super) fn fill(&mut self, is_another: bool, window: &mut Window, cx: &mut Context<Self>) {
        if is_another {
            self.live_sends_all(cx);
            self.live = None;
        }
        self.prepare_titles(window, cx);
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
                    Field::Turn(_) if self.is_four(&Key::of(row, 0)) => 4,
                    Field::Turn(_) => 3,
                    Field::Range(..) => 2,
                    Field::Heading | Field::NotSet | Field::Switch(_) | Field::Locked { .. } => 0,
                    _ => 1,
                };
                keys.extend((0..count).map(|at| Key::of(row, at)));
            }
        }
        self.editors.retain(|key, _| keys.contains(key));
        self.stop_pointing_without_a_field(cx);
        self.live_ends_alone(window, cx);
        self.typed_in
            .take_if(|typed| is_another || !keys.contains(&typed.key));
        for key in keys {
            let Some(now) = self.now(&key, cx) else {
                continue;
            };
            match self.editors.get_mut(&key) {
                // The pointer is ahead of the scene.
                Some(_) if !is_another && self.live.as_ref().is_some_and(|it| it.is_for(&key)) => {}
                // The scene has the new colour in a moment.
                Some(_) if !is_another && self.painting.iter().any(|it| it.is_for(&key)) => {}
                Some(editor) if editor.is_for(&now) => {
                    if is_another || editor.typed(cx).is_none() {
                        editor.show(now, window, cx);
                    }
                }
                _ => {
                    let project = self.project.clone();
                    let editor = Self::editor(key.clone(), now, project, window, cx);
                    self.editors.insert(key, editor);
                }
            }
        }
    }

    fn editor(
        key: Key,
        now: Now,
        project: Entity<Project>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Editor {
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
                        InputEvent::Blur if this.stays_in_four(&key, window, cx) => {
                            this.typed_in.take_if(|typed| typed.key == key);
                            cx.notify();
                        }
                        InputEvent::PressEnter { .. } | InputEvent::Blur => {
                            let key = this.one_of_four(&key, cx);
                            this.send(&key, window, cx);
                        }
                        InputEvent::Change => this.is_changed(&key, cx),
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
                        if matches!(event, InputEvent::Change) {
                            this.is_changed(&key, cx);
                        }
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
                let at = all.iter().position(|choice| *choice.value() == now);
                let (at, items) = (at.map(IndexPath::new), all.clone());
                let select = cx.new(|cx| SelectState::new(items, at, window, cx));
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
            Now::File(lines, all) => {
                Self::file_editor(key, lines, all.unwrap_or_default(), window, cx)
            }
            Now::Thing(lines, all) => {
                Self::thing_editor(key, lines, all.unwrap_or_default(), window, cx)
            }
            Now::Colour(was) => Self::colour_editor(key, was, project, window, cx),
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
        self.typed_in.take_if(|typed| typed.key == *key);
        let is_typed = self.has_typed(key, cx);
        let Some((scene, _)) = shown_thing(&self.shows).filter(|_| is_typed) else {
            cx.notify();
            return;
        };
        self.refused = None;
        let beyond = self.beyond(key, cx);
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
                    words: why.words(),
                    is_taken: false,
                });
            }
            Err(why) => {
                self.refuse(key.clone(), why.words(), window, cx);
            }
        }
        if let Some(words) = beyond.filter(|_| self.refused.is_none()) {
            self.refused = Some(Refused {
                key: key.clone(),
                words,
                is_taken: true,
            });
        }
        cx.notify();
    }

    /// Says which limit the typed number went past.
    fn beyond(&self, key: &Key, cx: &App) -> Option<SharedString> {
        let row = self.row(key)?;
        let one = match &row.field {
            Field::Number(one) => one,
            Field::Numbers(all) => &all.get(key.at)?.1,
            Field::Range(ends) => ends.numbers.get(key.at)?,
            _ => return None,
        };
        let typed = self.editors.get(key)?.typed(cx)?;
        let typed = texts::plain(&typed, row.unit.as_deref())?;
        texts::beyond(&typed, one.number, of_one(row), &one.limits)
    }

    /// Returns the edit for a typed text, or nothing when the value stays the same.
    pub(super) fn edit(&mut self, key: &Key, cx: &App) -> Result<Option<SceneEdit>, NoValue> {
        // What the panel knows of the scene can be older than the last move of a drag.
        let is_live = self.live.as_ref().is_some_and(|live| live.is_for(key));
        let Shows::Thing(shown) = &self.shows else {
            return Ok(None);
        };
        let Some(typed) = self.editors.get(key).and_then(|editor| editor.typed(cx)) else {
            return Ok(None);
        };
        let thing = shown.thing;
        if key.is_name() {
            let typed = typed.trim();
            let name = (!typed.is_empty()).then(|| typed.into());
            let is_new = typed != shown.content.name;
            return Ok(is_new.then_some(SceneEdit::Rename { thing, name }));
        }
        let Some(row) = self.row(key) else {
            return Ok(None);
        };
        let read = |typed: &str, one: &OneNumber| {
            let typed = texts::plain(typed, row.unit.as_deref()).unwrap_or_default();
            texts::number_for_file(&typed, one.number, of_one(row), &one.limits)
        };
        let for_file = |one: &OneNumber| {
            read(&typed, one).map(|text| (is_live || text != one.text).then_some(text))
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
            Field::Range(ends) => {
                let mut new = Vec::new();
                for (at, one) in ends.numbers.iter().enumerate() {
                    let beside = Key { at, ..key.clone() };
                    // The other end can be on its way, and then only its field has it.
                    let shown = self.editors.get(&beside).and_then(|editor| editor.line(cx));
                    let shown = shown.filter(|shown| *shown != number(one, row));
                    new.push(shown.map_or_else(|| Ok(one.text.clone()), |it| read(&it, one))?);
                }
                if ends.is_share && !texts::is_share(&new) {
                    return Err(NoValue::Share);
                }
                let is_new = is_live || new.iter().ne(ends.numbers.iter().map(|one| &one.text));
                let sign = if ends.with_end { "..=" } else { ".." };
                (key.way.clone(), is_new.then(|| new.join(sign)))
            }
            Field::Turn(before) => {
                let before = before.clone();
                let turn = if self.is_four(key) {
                    self.typed_four(key, &before, cx)?
                } else {
                    self.typed_turn(key, &before, cx)?
                };
                let [x, y, z, w] = &turn;
                let value = format!("glam::Quat {{ x: {x}, y: {y}, z: {z}, w: {w} }}");
                let is_new = is_live || turn != before;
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
        let Field::Choice { choices, now, .. } = &row.field else {
            return;
        };
        let value = choices.iter().find(|(name, _)| name == choice);
        let Some((_, value)) = value.filter(|_| now != choice) else {
            return;
        };
        let value = value.clone();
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

    /// Switches a value that can be missing on or off.
    pub(super) fn switch(&mut self, key: &Key, window: &mut Window, cx: &mut Context<Self>) {
        let optional = self.row(key).and_then(|row| row.optional.clone());
        let Some(optional) = optional else {
            return;
        };
        let value = optional.begins.unwrap_or_else(|| "None".to_owned());
        let set = |thing| SceneEdit::SetValue {
            things: vec![thing],
            part: key.part.as_str().into(),
            field: optional.way.into(),
            value: value.into(),
        };
        self.change(key, set, window, cx);
    }

    /// Lets a value be what it starts with.
    pub(super) fn reset(&mut self, key: &Key, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.row(key) else {
            return;
        };
        // A part cannot be without a choice of its own.
        if let Field::Choice {
            start: Some(start), ..
        } = &row.field
            && key.way.is_empty()
        {
            let start = start.clone();
            return self.choose(key, &start, window, cx);
        }
        let way = row.whole_way().to_owned();
        if let Some(start) = row.start.clone() {
            return self.set(&Key { way, ..key.clone() }, start, window, cx);
        }
        let reset = |thing| SceneEdit::ResetValue {
            things: vec![thing],
            part: key.part.as_str().into(),
            field: way.into(),
        };
        self.change(key, reset, window, cx);
    }

    pub(super) fn change(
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

    /// Notes that the text of a field is on its way, so that leaving the field does not send it again. Undo is for
    /// the scene from here on.
    pub(super) fn hold(&mut self, key: &Key, window: &mut Window, cx: &mut App) {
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
        self.refused = Some(Refused {
            key,
            words,
            is_taken: false,
        });
        cx.notify();
    }

    pub(super) fn is_not_painted(&mut self, key: Key, words: SharedString, cx: &mut Context<Self>) {
        // The next look at the thing gives the field its old colour.
        self.asked = None;
        self.refused = Some(Refused {
            key,
            words,
            is_taken: false,
        });
        cx.notify();
    }

    /// Closes an open picker with the colour from before.
    pub(super) fn colour_stays(&mut self, key: &Key, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Editor::Colour {
            picker, was, chose, ..
        }) = self.editors.get_mut(key)
            && picker.read(cx).is_open(cx)
        {
            if picker.read(cx).takes_from_view {
                picker.update(cx, Chooser::turn_pipette);
                cx.stop_propagation();
                return;
            }
            *chose = false;
            self.refused.take_if(|refused| refused.key == *key);
            let was = *was;
            picker.update(cx, |picker, cx| {
                picker.show(was, window, cx);
                picker.set_open(false, cx);
            });
            cx.stop_propagation();
        }
    }

    /// Shows the value as it is again, and all four numbers of a rotation, because only together they are one. Returns
    /// whether somebody had typed something else.
    pub(super) fn put_back(
        &mut self,
        key: &Key,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut was_typed = false;
        for key in self.that_go_together(key) {
            let typed = self.editors.get(&key).and_then(|editor| editor.typed(cx));
            was_typed |= typed.is_some();
            self.typed_in.take_if(|typed| typed.key == key);
            // A new field gets the value as it is.
            let now = self.now(&key, cx);
            if let (Some(editor), Some(now)) = (self.editors.get_mut(&key), now) {
                editor.show(now, window, cx);
            }
        }
        was_typed
    }

    /// Returns what a field shows when nobody types in it.
    fn now(&self, key: &Key, cx: &App) -> Option<Now> {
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
            Field::Turn(turn) if self.is_four(key) => {
                let number = turn.get(key.at)?;
                Now::Line(texts::number_for_person(number, Number::Single, 1.))
            }
            Field::Turn(turn) => Now::Line(self.degrees(turn).get(key.at)?.clone()),
            Field::Text(text) => Now::Text(text.clone()),
            Field::Choice {
                of, choices, now, ..
            } => {
                let mut names: Vec<_> = choices.iter().map(|(name, _)| name).collect();
                names.sort_by_key(|name| curves::place(of, name));
                let all = names.into_iter().map(|name| Choice::new(of, name));
                Now::Choice(all.collect(), now.clone())
            }
            field @ Field::File { .. } => {
                let lines = self.lines_of(key, field, cx)?;
                let editor = self.editors.get(key);
                let is_same = editor.is_some_and(|it| it.lines() == Some(&lines));
                let all = (!is_same).then(|| self.file_choices(&lines));
                Now::File(lines, all)
            }
            field @ Field::Thing { .. } => {
                let lines = self.thing_lines_of(field)?;
                let editor = self.editors.get(key);
                let is_same = editor.is_some_and(|it| it.thing_lines() == Some(&lines));
                let all = (!is_same).then(|| self.thing_choices(lines));
                Now::Thing(lines, all)
            }
            Field::Colour(colour) => Now::Colour(*colour),
            Field::Range(ends) => Now::Line(number(ends.numbers.get(key.at)?, row)),
            Field::Heading | Field::NotSet | Field::Switch(_) | Field::Locked { .. } => {
                return None;
            }
        })
    }
}

pub(super) fn shown_thing(now: &Shows) -> Option<(PathInProject, ThingNumber)> {
    match now {
        Shows::Thing(one) => Some((one.scene.clone(), one.thing)),
        _ => None,
    }
}

pub(super) fn by_person(scene: PathInProject, edit: SceneEdit, gesture: Option<u64>) -> EditScene {
    all_by_person(scene, vec![edit], gesture)
}

/// Returns the question for several edits as one step to undo.
pub(super) fn all_by_person(
    scene: PathInProject,
    edits: Vec<SceneEdit>,
    gesture: Option<u64>,
) -> EditScene {
    let command = SceneCommand {
        name: None,
        author: SceneAuthor::Person,
        edits,
        gesture,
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
