// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The fields of a rotation: degrees around X, Y and Z, or the four numbers of Bevy.

use gpui_kit::{App, Context, Window};
use wrensmith_link::message::{PathInProject, ThingNumber};

use super::content::Field;
use super::editing::{Key, NoValue, shown_thing};
use super::texts::{self, Number};
use super::{Inspector, Shows};

/// Degrees that a person typed for a rotation. Several sets of degrees mean the same one.
pub(super) struct TypedTurn {
    pub(super) scene: PathInProject,
    thing: ThingNumber,
    /// The four numbers that the file got for it.
    turn: [String; 4],
    typed: [String; 3],
}

impl Inspector {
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
    pub(super) fn degrees(&self, turn: &[String; 4]) -> [String; 3] {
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

    /// Returns the rotation for the degrees in the fields, and remembers them as they were typed.
    pub(super) fn typed_turn(
        &mut self,
        key: &Key,
        before: &[String; 4],
        cx: &App,
    ) -> Result<[String; 4], NoValue> {
        let Some((scene, thing)) = shown_thing(&self.shows) else {
            return Ok(before.clone());
        };
        let unit = self.row(key).and_then(|row| row.unit.clone());
        let mut degrees = self.exact_degrees(before);
        let mut typed = self.degrees(before);
        for (at, (degrees, typed)) in degrees.iter_mut().zip(&mut typed).enumerate() {
            if let Some(new) = self.in_field_beside(key, at, typed, cx) {
                *typed = texts::plain(&new, unit.as_deref()).ok_or(NoValue::Number)?;
                *degrees = texts::read_number(typed).ok_or(NoValue::Number)?;
            }
        }
        let turn = texts::turn_for_file(degrees).ok_or(NoValue::Number)?;
        self.turns.push(TypedTurn {
            scene,
            thing,
            turn: turn.clone(),
            typed,
        });
        Ok(turn)
    }

    /// Returns the rotation for the four numbers in the fields.
    pub(super) fn typed_four(
        &self,
        key: &Key,
        before: &[String; 4],
        cx: &App,
    ) -> Result<[String; 4], NoValue> {
        let mut four = [0.; 4];
        for (at, (number, before)) in four.iter_mut().zip(before).enumerate() {
            let shown = texts::number_for_person(before, Number::Single, 1.);
            let new = self.in_field_beside(key, at, &shown, cx);
            let new = new.map(|new| texts::plain(&new, None).unwrap_or_default());
            let new = new.as_ref().unwrap_or(before);
            let typed = texts::read_number(new).ok_or(NoValue::Number)?;
            // The file could not hold it, and the other three would be nothing beside it.
            if typed.abs() > f64::from(f32::MAX) {
                return Err(NoValue::Number);
            }
            *number = typed;
        }
        texts::four_for_file(four).ok_or(NoValue::Turn)
    }

    /// Returns what stands in one of the fields beside each other, when that is not what the scene has. Another one can
    /// be on its way, and then only its field has it.
    fn in_field_beside(&self, key: &Key, at: usize, shown: &str, cx: &App) -> Option<String> {
        let beside = Key { at, ..key.clone() };
        let text = self.editors.get(&beside)?.line(cx)?;
        (text != shown).then_some(text)
    }

    /// Whether a rotation shows the four numbers of Bevy, and not degrees.
    pub(super) fn is_four(&self, key: &Key) -> bool {
        self.as_four.contains(&key.part)
    }

    /// Returns the fields that are a value only together, which are four for the numbers of a rotation.
    pub(super) fn that_go_together(&self, key: &Key) -> Vec<Key> {
        if !self.is_four(key) || !self.is_turn(key) {
            return vec![key.clone()];
        }
        (0..4).map(|at| Key { at, ..key.clone() }).collect()
    }

    /// Returns the field that speaks for the four numbers when a person is done with all of them. A text that is no
    /// number comes first, because its field says why.
    pub(super) fn one_of_four(&self, key: &Key, cx: &App) -> Key {
        if !self.is_four(key) || !self.is_turn(key) {
            return key.clone();
        }
        let all = self.that_go_together(key).into_iter();
        let typed: Vec<Key> = all.filter(|key| self.has_typed(key, cx)).collect();
        let is_wrong = |key: &&Key| {
            let text = self.editors.get(key).and_then(|editor| editor.line(cx));
            let text = text.and_then(|text| texts::plain(&text, None));
            text.is_none_or(|text| texts::read_number(&text).is_none())
        };
        let found = typed.iter().find(is_wrong).or_else(|| {
            let own = typed.iter().find(|typed| *typed == key);
            own.or(typed.first())
        });
        found.unwrap_or(key).clone()
    }

    /// Returns each field, and only one for four numbers that go together. So nobody hears of a right number that it is
    /// none.
    pub(super) fn each_that_speaks(&self, cx: &App) -> Vec<Key> {
        let mut all: Vec<Key> = Vec::new();
        for key in self.editors.keys() {
            let one = self.one_of_four(key, cx);
            let together = self.that_go_together(&one);
            if !all.iter().any(|known| together.contains(known)) {
                all.push(one);
            }
        }
        all
    }

    /// Whether the focus goes from one of the four numbers to another one. Only all four together are a rotation.
    pub(super) fn stays_in_four(&self, key: &Key, window: &Window, cx: &App) -> bool {
        self.is_four(key)
            && self.is_turn(key)
            && (0..4).any(|at| {
                let beside = self.editors.get(&Key { at, ..key.clone() });
                beside.is_some_and(|editor| editor.has_focus(window, cx))
            })
    }

    fn is_turn(&self, key: &Key) -> bool {
        let row = self.row(key);
        row.is_some_and(|row| matches!(row.field, Field::Turn(_)))
    }

    /// Goes from degrees to the four numbers of Bevy, and back, in one component.
    pub(super) fn change_unit(&mut self, part: &str, window: &mut Window, cx: &mut Context<Self>) {
        // What somebody typed means the unit that it stands beside.
        drop(self.send_each(window, cx));
        let refused = self.refused.as_ref();
        let refused = refused.filter(|refused| refused.key.part == part);
        if refused.is_some_and(|refused| self.is_turn(&refused.key)) {
            return;
        }
        if !self.as_four.remove(part) {
            self.as_four.insert(part.to_owned());
        }
        self.fill(false, window, cx);
        cx.notify();
    }
}
