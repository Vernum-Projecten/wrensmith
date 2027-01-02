// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A colour that a person chose, as a value of a part or as the material of a simple shape.

use async_channel::Receiver;
use gpui_kit::component::Colorize;
use gpui_kit::{App, AppContext, Context, Entity, Hsla, SharedString, Window};
use wrensmith_desk::DeskError;
use wrensmith_link::message::{SceneEdit, ThingNumber};
use wrensmith_project::colours::{self, ColourError, Found};
use wrensmith_project::scenes::ASSETS;

use super::chooser::{Chooser, Chose};
use super::content::MATERIAL;
use super::editing::{Editor, Key, NoValue, by_person, shown_thing};
use super::light::Light;
use super::live::Moves;
use super::{Inspector, Shows, texts};
use crate::language::Text;
use crate::project::Project;
use crate::scenes::reasons::not_changed;
use crate::scenes::report::{Change, Changes};
use crate::{tasks, tools};

/// The colour of a shape that is on its way into its file and its scene.
pub(super) struct Painting {
    key: Key,
    /// Closes when the scene has it or refused it.
    pub(super) ends: Receiver<()>,
}

/// Returns the colour that a picker stands for, also one that somebody typed without Enter.
pub(super) fn colour_in(picker: &Entity<Chooser>, cx: &App) -> Result<Option<Light>, NoValue> {
    let times = picker.read(cx).times();
    let is_of_shape = picker.read(cx).is_of_shape;
    let light = |colour: Option<Hsla>| {
        let colour = colour.map(|colour| if is_of_shape { opaque(colour) } else { colour });
        colour.map(|colour| Light { colour, times })
    };
    let picker = picker.read(cx).state.read(cx);
    let value = picker.value();
    let code = picker.hex_input().read(cx).value();
    // It is empty until the picker was open once.
    let is_same = |colour: Hsla| colour.to_hex().eq_ignore_ascii_case(&code);
    if code.is_empty() && !picker.is_open() || value.is_some_and(is_same) {
        return Ok(light(value));
    }
    let digits = code.strip_prefix('#').unwrap_or(&code);
    let is_code =
        matches!(digits.len(), 3 | 4 | 6 | 8) && digits.chars().all(|it| it.is_ascii_hexdigit());
    // Nothing else makes a preview in our own picker.
    is_code
        .then(|| light(picker.preview()))
        .ok_or(NoValue::Colour)
}

pub(super) fn opaque(colour: Hsla) -> Hsla {
    Hsla { a: 1., ..colour }
}

/// Returns what [`colour_in`] says, and nothing for another kind of field.
pub(super) fn colour_in_field(editor: &Editor, cx: &App) -> Result<Option<Light>, NoValue> {
    match editor {
        Editor::Colour { picker, .. } => colour_in(picker, cx),
        _ => Ok(None),
    }
}

impl Painting {
    pub(super) fn is_for(&self, key: &Key) -> bool {
        self.key == *key
    }
}

impl Inspector {
    pub(super) fn colour_editor(
        key: Key,
        was: Light,
        project: Entity<Project>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Editor {
        let is_of_shape = key.part == MATERIAL;
        let picker = cx.new(|cx| Chooser::new(was, is_of_shape, project, window, cx));
        let of_choice = key.clone();
        // It tells every move of a slider, and one step is what the person wants to undo.
        let mut was_open = false;
        let closes = cx.observe_in(&picker, window, move |this, picker, window, cx| {
            let is_open = picker.read(cx).is_open(cx);
            if was_open != is_open {
                was_open = is_open;
                // Another program can have changed it meanwhile.
                this.look_at_the_colour(cx);
            }
            this.colour_moves(&key, is_open, window, cx);
            cx.notify();
        });
        let choice = cx.subscribe(&picker, move |this, _, _: &Chose, cx| {
            this.chose_colour(&of_choice, cx);
        });
        Editor::Colour {
            picker,
            was,
            chose: false,
            _hears: [closes, choice],
        }
    }

    fn chose_colour(&mut self, key: &Key, cx: &mut Context<Self>) {
        if let Some(Editor::Colour { chose, .. }) = self.editors.get_mut(key) {
            *chose = true;
        }
        self.refused.take_if(|refused| refused.key == *key);
        cx.notify();
    }

    /// Sends each colour while the picker is open, and what they all come to when it closes. A simple shape gets its
    /// colour only then, because that makes a file.
    fn colour_moves(
        &mut self,
        key: &Key,
        is_open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor @ Editor::Colour { was, .. }) = self.editors.get(key) else {
            return;
        };
        let (was, now) = (*was, colour_in_field(editor, cx));
        let sent = self.live.as_ref().and_then(|live| live.colour_of(key));
        if key.part != MATERIAL
            && let Ok(Some(now)) = now
            && let Some((_, thing)) = shown_thing(&self.shows)
            && !now.looks_like(sent.unwrap_or(was))
        {
            self.refused = None;
            if sent.is_none() {
                self.live_begins(key.clone(), Moves::Colour(now), cx);
            }
            self.live_edit_of(now, Self::colour_edit(key, thing, now), window, cx);
        }
        if is_open {
            return;
        }
        let is_live = self
            .live
            .as_ref()
            .is_some_and(|live| live.colour_of(key).is_some());
        match now {
            Ok(Some(now)) if is_live && !now.looks_like(was) => {
                self.colour_is_sent(key, now, window, cx);
                self.live_ends(key, window, cx);
            }
            _ => {
                if is_live {
                    self.live_is_called_off(key, window, cx);
                }
                self.send(key, window, cx);
            }
        }
    }

    /// Sends the colour that somebody chose.
    pub(super) fn send_colour(
        &mut self,
        key: &Key,
        colour: Light,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.colour_is_sent(key, colour, window, cx);
        if key.part == MATERIAL {
            self.paint(key, colour, cx);
        } else {
            self.set(key, texts::colour_for_file(colour), window, cx);
        }
    }

    /// Notes that a colour is on its way, so that nothing sends it again.
    fn colour_is_sent(
        &mut self,
        key: &Key,
        colour: Light,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(Editor::Colour {
            picker, was, chose, ..
        }) = self.editors.get_mut(key)
        {
            (*was, *chose) = (colour, false);
            picker.update(cx, |picker, cx| picker.show(colour, window, cx));
        }
    }

    /// Returns the edit for a colour that is a value of a part.
    pub(super) fn colour_edit(key: &Key, thing: ThingNumber, colour: Light) -> SceneEdit {
        set_value(thing, key, texts::colour_for_file(colour))
    }

    /// Gives a shape a material of this colour. Its file has to be there before the scene names it.
    pub(super) fn paint(&mut self, key: &Key, colour: Light, cx: &mut Context<Self>) {
        self.refused = None;
        let project = self.project.read(cx);
        let root = project.trusted().map(|trusted| trusted.root().clone());
        let (Some(root), Some(game), Some(colour), Some((scene, thing))) = (
            root,
            project.game_folder(),
            texts::red_green_blue(colour.colour),
            shown_thing(&self.shows),
        ) else {
            return;
        };
        let scenes = project.engine().read(cx).scenes().clone();
        let change = Change::begin(&self.project.clone(), &scene, Changes::Colour, cx);
        let disk = tools::disk(cx);
        let bring = move || {
            disk.begins();
            colours::bring(&root, &game.join(ASSETS), colour)
        };
        let brought = tasks::on_own_thread("colour", bring, cx);
        let (until_then, ends) = async_channel::bounded::<()>(1);
        self.painting.push(Painting {
            key: key.clone(),
            ends,
        });
        let key = key.clone();
        cx.spawn(async move |this, cx| {
            let words = match brought.await {
                Ok(file) => {
                    let edit = set_value(thing, &key, texts::material_for_file(&file));
                    let question = by_person(scene.clone(), edit, None);
                    let asked = scenes.read_with(cx, |scenes, _| scenes.ask(question));
                    match asked {
                        Some(asked) => asked.answer().await.err().map(|error| not_changed(&error)),
                        // The scenes closed in this moment.
                        None => Some(not_changed(&DeskError::Closed)),
                    }
                }
                Err(error) => {
                    tracing::warn!(%error, "the colour did not get into the project");
                    Some(why_no_file(&error))
                }
            };
            drop(until_then);
            let went = words.clone().map_or(Ok(()), Err);
            cx.update(|cx| change.end(went, cx));
            drop(this.update(cx, |this, cx| {
                this.painting.retain(|painting| !painting.ends.is_closed());
                let is_shown = shown_thing(&this.shows) == Some((scene, thing));
                if let Some(words) = words.filter(|_| is_shown) {
                    this.is_not_painted(key, words, cx);
                }
                this.look_at_the_colour(cx);
                cx.notify();
            }));
        })
        .detach();
        cx.notify();
    }

    /// Looks whether the file with the colour of the shape is there and right. The scene only names it.
    pub(super) fn look_at_the_colour(&mut self, cx: &mut Context<Self>) {
        let Shows::Thing(shown) = &self.shows else {
            return;
        };
        let mut rows = shown.content.parts.iter().flat_map(|part| &part.rows);
        let colour = rows.find_map(|row| colours::colour_of(row.file.as_deref()?));
        let project = self.project.read(cx);
        let root = project.trusted().map(|trusted| trusted.root().clone());
        let (Some(colour), Some(root), Some(game)) = (colour, root, project.game_folder()) else {
            self.colour_file = None;
            return;
        };
        let look = async move { colours::look(&root, &game.join(ASSETS), colour) };
        let look = cx.background_executor().spawn(look);
        self.colour_look = Some(cx.spawn(async move |this, cx| {
            let found = look.await;
            drop(this.update(cx, |this, cx| {
                let wrong = (found != Found::Right).then(|| (colours::file(colour), found));
                if this.colour_file != wrong {
                    this.colour_file = wrong;
                    cx.notify();
                }
            }));
        }));
    }

    /// Says what is wrong with the file of a colour, for the line below the field.
    pub(super) fn colour_trouble(&self, file: Option<&str>) -> Option<SharedString> {
        let (wrong, found) = self.colour_file.as_ref()?;
        if Some(wrong.as_str()) != file {
            return None;
        }
        let words = match found {
            Found::Nothing => Text::new("inspector.colour_file.gone"),
            _ => Text::new("inspector.colour_file.another"),
        };
        Some(words.with(&[("file", wrong)]))
    }
}

fn set_value(thing: ThingNumber, key: &Key, value: String) -> SceneEdit {
    SceneEdit::SetValue {
        things: vec![thing],
        part: key.part.as_str().into(),
        field: key.way.as_str().into(),
        value: value.into(),
    }
}

fn why_no_file(error: &ColourError) -> SharedString {
    match error {
        ColourError::Taken(file) => Text::new("inspector.refused.taken").with(&[("file", file)]),
        _ => Text::new("inspector.refused.no_file").into(),
    }
}
