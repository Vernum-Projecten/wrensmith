// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What stands in the fields and is in no scene yet. A save and a close take it along.

use gpui_kit::{App, Context, SharedString, Task, Window};
use wrensmith_link::message::{PathInProject, SceneEdit};
use wrensmith_project::Foreign;

use super::colour::colour_in_field;
use super::content::{Field, MATERIAL};
use super::editing::{Editor, Key, NoValue, Refused, by_person, shown_thing};
use super::light::Light;
use super::{CONTEXT, Inspector, Shows, texts};
use crate::language::Text;
use crate::scenes::open::{Sent, until_done};
use crate::scenes::reasons::not_changed;

/// The typing in one field. GPUI Kit does not say whether a field has something to redo, so this counts.
pub(super) struct TypedIn {
    pub(super) key: Key,
    /// How often undo took typing back that redo can bring again.
    undone: usize,
    way: Option<Way>,
}

/// Where undo and redo go in the typing.
#[derive(Clone, Copy)]
pub(super) enum Way {
    Back,
    On,
}

impl TypedIn {
    /// Counts a change of the text.
    fn changes(&mut self) {
        self.undone = match self.way {
            Some(Way::Back) => self.undone.saturating_add(1),
            Some(Way::On) => self.undone.saturating_sub(1),
            None => 0,
        };
    }
}

impl Inspector {
    /// Tells the scenes whether a text is still in a field, because there is something to save then.
    pub(super) fn tell_typed(&mut self, cx: &mut Context<Self>) {
        let mut keys = self.editors.keys();
        let has_text = !self.painting.is_empty() || keys.any(|key| self.has_typed(key, cx));
        let scene = match &self.shows {
            Shows::Thing(shown) if has_text => Some(shown.scene.clone()),
            _ => None,
        };
        let scenes = self.project.read(cx).engine().read(cx).scenes().clone();
        scenes.update(cx, |scenes, cx| {
            scenes.is_typed_for(CONTEXT, scene, cx);
            let typed_in = self.typed_in.as_ref();
            scenes.can_redo_in(CONTEXT, typed_in.is_some_and(|it| it.undone > 0), cx);
        });
    }

    /// Asks the desk for an edit. With a field, a refusal is said under it.
    pub(super) fn ask_for(
        &mut self,
        scene: PathInProject,
        edit: SceneEdit,
        field: Option<(Key, &mut Window)>,
        cx: &mut Context<Self>,
    ) {
        let question = by_person(scene.clone(), edit, None);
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
                scenes.update(cx, |scenes, _| scenes.did_not_take(scene, lost));
            }
            drop(this.update_in(cx, |this, window, cx| {
                if shown_thing(&this.shows) == thing {
                    this.refuse(key, not_changed(&error), window, cx);
                }
            }));
        })
        .detach();
    }

    /// Notes that a person typed in this field.
    pub(super) fn is_changed(&mut self, key: &Key, cx: &mut Context<Self>) {
        let has_typed = self.has_typed(key, cx);
        match &mut self.typed_in {
            Some(typed) if typed.key == *key => typed.changes(),
            _ if has_typed => {
                self.typed_in = Some(TypedIn {
                    key: key.clone(),
                    undone: 0,
                    way: None,
                });
            }
            _ => {}
        }
        cx.notify();
    }

    /// Notes that undo or redo goes to the field with the focus. The change that the field tells after it is no typing.
    pub(super) fn goes_through_typing(
        &mut self,
        way: Way,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(typed) = &mut self.typed_in else {
            return;
        };
        typed.way = Some(way);
        let own = cx.weak_entity();
        // What the field tells comes between these two.
        window.defer(cx, move |_, cx| {
            cx.defer(move |cx| {
                // Fails when the panel is gone.
                drop(own.update(cx, |this, _| {
                    if let Some(typed) = &mut this.typed_in {
                        typed.way = None;
                    }
                }));
            });
        });
    }

    /// Whether a field has something that the scene does not have yet.
    pub(super) fn has_typed(&self, key: &Key, cx: &App) -> bool {
        let editor = self.editors.get(key);
        editor.is_some_and(|editor| match editor {
            Editor::Colour { .. } => !matches!(self.new_colour(key, cx), Ok(None)),
            _ => editor.typed(cx).is_some(),
        })
    }

    pub(super) fn new_colour(&self, key: &Key, cx: &App) -> Result<Option<Light>, NoValue> {
        let Some(editor) = self.editors.get(key) else {
            return Ok(None);
        };
        if let Editor::Colour { picker, .. } = editor
            && let Some((_, why)) = picker.read(cx).no_number(cx)
        {
            return Err(why);
        }
        // The scene has what the last move of the pointer sent.
        if let Some(sent) = self.live.as_ref().and_then(|live| live.colour_of(key)) {
            return Ok(colour_in_field(editor, cx)?.filter(|now| !now.looks_like(sent)));
        }
        let file = self.row(key).and_then(|row| row.file.as_deref());
        editor.colour(self.colour_trouble(file).is_some(), cx)
    }

    /// Sends what a person typed or chose in any field. A text that is no value stays in its field.
    pub(super) fn send_all(&mut self, cx: &mut Context<Self>) -> Sent {
        self.live_sends_all(cx);
        let mut typed = self.each_that_speaks(cx);
        typed.retain(|key| self.has_typed(key, cx));
        let Some((scene, thing)) = shown_thing(&self.shows) else {
            return Sent {
                wait: self.until_painted(cx),
                no_value: Vec::new(),
            };
        };
        let scenes = self.project.read(cx).engine().read(cx).scenes().clone();
        let mut no_value = Vec::new();
        for key in typed {
            let edit = match self.new_colour(&key, cx) {
                Ok(Some(colour)) if key.part == MATERIAL => {
                    self.is_sent(&key, cx);
                    self.paint(&key, colour, cx);
                    continue;
                }
                Ok(Some(colour)) => Ok(Some(Self::colour_edit(&key, thing, colour))),
                Ok(None) => self.edit(&key, cx),
                Err(why) => Err(why),
            };
            match edit {
                Ok(Some(edit)) => {
                    let question = by_person(scene.clone(), edit, None);
                    scenes.update(cx, |scenes, cx| scenes.change(question, cx));
                    self.is_sent(&key, cx);
                }
                // The four numbers are the same rotation as before, and none of them may go by itself later.
                Ok(None) if self.that_go_together(&key).len() > 1 => self.is_sent(&key, cx),
                Ok(None) => {}
                Err(_) => no_value.extend(self.says_no_value(&key, cx)),
            }
        }
        cx.notify();
        Sent {
            // The edits stand in the row of the desk, and a colour does not before its file is there.
            wait: self.until_painted(cx),
            no_value,
        }
    }

    /// Notes that what stands in a field is on its way, so that leaving the field sends it no second time.
    fn is_sent(&mut self, key: &Key, cx: &App) {
        for editor in self.beside(key) {
            if let Ok(Some(colour)) = editor.colour(true, cx)
                && let Editor::Colour { was, chose, .. } = editor
            {
                (*was, *chose) = (colour, false);
            } else if let Some(typed) = editor.typed(cx)
                && let Editor::Line { was, .. } | Editor::Text { was, .. } = editor
            {
                *was = typed;
            }
        }
    }

    fn until_painted(&self, cx: &App) -> Option<Task<()>> {
        let all = self.painting.iter().map(|it| it.ends.clone()).collect();
        until_done(all, cx)
    }

    /// Says which text cannot be saved, for the question before something closes.
    fn says_no_value(&self, key: &Key, cx: &App) -> Option<SharedString> {
        self.says_of(key, Text::new("inspector.no_value_for"), cx)
    }

    /// Says something about the text in a field that is in no scene yet.
    pub(super) fn says_of(&self, key: &Key, words: Text, cx: &App) -> Option<SharedString> {
        let text = match self.editors.get(key)? {
            Editor::Colour { picker, .. } => {
                let picker = picker.read(cx);
                let wrong = picker.no_number(cx).map(|(text, _)| text);
                wrong.unwrap_or_else(|| picker.code(cx).read(cx).value())
            }
            editor => editor.typed(cx)?.into(),
        };
        let row = self.row(key)?;
        let letter = match &row.field {
            Field::Numbers(all) => texts::letter_of(&all.get(key.at)?.0, row.unit.as_deref()),
            Field::Range(..) => {
                let ends = [Text::new("inspector.from"), Text::new("inspector.to")];
                SharedString::from(*ends.get(key.at)?).to_string()
            }
            Field::Turn(_) => ["X", "Y", "Z", "W"].get(key.at)?.to_string(),
            _ => String::new(),
        };
        let name = if row.label.is_empty() {
            &self.part(key)?.title
        } else {
            &row.label
        };
        let name = Foreign::from(format!("{name} {letter}").trim_end().to_owned()).to_string();
        let text = Foreign::from(text.to_string()).to_string();
        Some(words.with(&[("text", &text), ("name", &name)]))
    }

    /// Does the same, and says under a field why its text is no value.
    pub(super) fn send_each(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Sent {
        self.live_sends_all(cx);
        let keys = self.each_that_speaks(cx);
        let mut wrong = Vec::new();
        for key in keys {
            match self.why_no_value(&key, cx) {
                Some(why) => wrong.push((key, why)),
                None => self.send(&key, window, cx),
            }
        }
        let mut no_value = Vec::new();
        for (key, why) in wrong {
            no_value.extend(self.says_no_value(&key, cx));
            self.refused = Some(Refused {
                key,
                words: why.words(),
                is_taken: false,
            });
        }
        Sent {
            // The edits stand in the row of the desk, and a colour does not before its file is there.
            wait: self.until_painted(cx),
            no_value,
        }
    }

    fn why_no_value(&mut self, key: &Key, cx: &App) -> Option<NoValue> {
        if !self.has_typed(key, cx) {
            return None;
        }
        match self.new_colour(key, cx) {
            Ok(Some(_)) => None,
            Ok(None) => self.edit(key, cx).err(),
            Err(why) => Some(why),
        }
    }
}
