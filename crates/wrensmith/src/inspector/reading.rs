// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Finds out what is selected, and asks about it.

use std::time::Duration;

use gpui_kit::{AsyncWindowContext, Context, Task, WeakEntity, Window};
use wrensmith_link::app::AskError;
use wrensmith_link::message::{
    DescribeTypes, PathInProject, ReadThing, ReadValues, Refusal, ThingContent, ThingNumber,
    ThingValues,
};

use super::content::{self, Types};
use super::{Inspector, Shown, Shows};
use crate::scenes::open::Opened;

/// The engine can get an edit a moment after the desk made it.
const SOON: Duration = Duration::from_millis(50);

/// A view that takes longer than this is busy. Then the panel shows what the file says until it answers.
const BUSY: Duration = Duration::from_secs(1);

/// After these tries the panel shows what the file says. The next edit asks again.
const TRIES: u32 = 40;

/// What a question is about. The same one is never asked twice in a row.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Asked {
    scene: PathInProject,
    thing: ThingNumber,
    selected: usize,
    revision: u64,
    /// A scene in the scene can change without the scene itself.
    other_scenes_read: u64,
    has_engine: bool,
}

/// What came back about a thing.
struct Answer {
    content: ThingContent,
    values: Option<ThingValues>,
    types: Types,
}

impl Inspector {
    /// Looks at what is selected, and asks when that is new or has changed.
    pub(super) fn look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.look_for_a_reason(cx);
        let engine = self.project.read(cx).engine().read(cx);
        let scenes = engine.scenes().read(cx);
        self.turns
            .retain(|turn| matches!(scenes.get(&turn.scene), Some(Opened::IsOpen(_))));
        let scene = match (engine.scene_in_view(), &self.asked) {
            (Some(scene), _) => scene.clone(),
            // Nobody sees the scene now, such as behind another tab. What is here stays.
            (None, Some(asked)) => asked.scene.clone(),
            (None, None) => return self.show_nothing(Shows::NoScene, cx),
        };
        let Some(Opened::IsOpen(state)) = scenes.get(&scene) else {
            return self.show_nothing(Shows::NoScene, cx);
        };
        let has_engine = engine.has_in_view(&scene);
        let other_scenes_read = engine.other_scenes_read();
        let selected = engine.selected(&scene);
        let Some(&thing) = selected.last() else {
            return self.show_nothing(Shows::NothingSelected, cx);
        };
        let selected = selected.len();
        let asks = Asked {
            scene,
            thing,
            selected,
            revision: state.revision,
            other_scenes_read,
            has_engine,
        };
        if self.asked.as_ref() == Some(&asks) {
            return;
        }
        if !has_engine {
            self.types.clear();
            // Most fields go with the engine.
            drop(self.send_all(cx));
        }
        self.asked = Some(asks.clone());
        if !matches!(self.shows, Shows::Thing(_)) {
            self.shows = Shows::Reading;
            cx.notify();
        }
        self.reading = Some(cx.spawn_in(window, async move |this, cx| {
            let answer = read(&this, &asks, cx).await;
            drop(this.update_in(cx, |this, window, cx| match answer {
                Some(answer) => this.take(asks, answer, window, cx),
                None => this.show_nothing(Shows::NothingSelected, cx),
            }));
        }));
    }

    pub(super) fn look_for_a_reason(&mut self, cx: &mut Context<Self>) {
        let why = self.project.read(cx).why_no_scene(cx);
        if std::mem::replace(&mut self.why_no_scene, why) != why {
            cx.notify();
        }
    }

    fn show_nothing(&mut self, shows: Shows, cx: &mut Context<Self>) {
        if matches!(self.shows, Shows::Thing(_)) {
            drop(self.send_all(cx));
        }
        self.stop_pointing(cx);
        self.asked = None;
        self.reading = None;
        self.refused = None;
        self.editors.clear();
        self.live = None;
        self.typed_in = None;
        self.shows = shows;
        cx.notify();
    }

    fn take(&mut self, asked: Asked, answer: Answer, window: &mut Window, cx: &mut Context<Self>) {
        self.types.extend(answer.types);
        let content = content::content(&answer.content, answer.values.as_ref(), &self.types);
        let is_another = self.shown(&asked).is_none();
        if is_another {
            // What a person typed belongs to the thing before.
            drop(self.send_all(cx));
            self.stop_pointing(cx);
            self.refused = None;
        }
        self.shows = Shows::Thing(Shown {
            scene: asked.scene,
            thing: asked.thing,
            selected: asked.selected,
            has_engine: answer.values.is_some(),
            is_coming: false,
            content,
        });
        self.fill(is_another, window, cx);
        self.look_at_the_colour(cx);
        self.look_at_the_files(window, cx);
        self.look_at_the_things(window, cx);
        cx.notify();
    }

    /// Returns what is here of this thing.
    fn shown(&mut self, asked: &Asked) -> Option<&mut Shown> {
        match &mut self.shows {
            Shows::Thing(it) if (&it.scene, it.thing) == (&asked.scene, asked.thing) => Some(it),
            _ => None,
        }
    }

    /// Shows what the file says while the view is busy. The values of the same thing stay, with what a person types.
    fn show_coming(
        &mut self,
        asked: Asked,
        thing: &ThingContent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(shown) = self.shown(&asked) {
            shown.content.parts = content::coming(thing, Some(&shown.content)).parts;
            return cx.notify();
        }
        drop(self.send_all(cx));
        self.stop_pointing(cx);
        self.refused = None;
        self.shows = Shows::Thing(Shown {
            scene: asked.scene,
            thing: asked.thing,
            selected: asked.selected,
            has_engine: true,
            is_coming: true,
            content: content::coming(thing, None),
        });
        self.fill(true, window, cx);
        self.look_at_the_colour(cx);
        cx.notify();
    }
}

/// Asks the desk what the file says, and the engine what the values are. Returns nothing when the thing is gone.
async fn read(
    this: &WeakEntity<Inspector>,
    asks: &Asked,
    cx: &mut AsyncWindowContext,
) -> Option<Answer> {
    let (scene, thing) = (&asks.scene, asks.thing);
    // Dropping it ends it.
    let mut _coming = None;
    for tries in 1..=TRIES {
        let question = ReadThing {
            scene: scene.clone(),
            thing,
        };
        let content = this.read_with(cx, |this, cx| {
            let scenes = this.project.read(cx).engine().read(cx).scenes().read(cx);
            scenes.ask(question)
        });
        let content = content.ok()??.answer().await.ok()?;
        let in_file = |content| {
            Some(Answer {
                content,
                values: None,
                types: Types::new(),
            })
        };
        let Some(version) = content.version.filter(|_| asks.has_engine) else {
            return in_file(content);
        };
        if tries == 1 {
            _coming = Some(show_when_busy(this, asks, &content, cx));
        }
        let question = ReadValues {
            scene: scene.clone(),
            version,
            thing,
        };
        let values = this.read_with(cx, |this, cx| {
            let engine = this.project.read(cx).engine().read(cx);
            engine.ask_about(scene, question)
        });
        let Some(values) = values.ok()? else {
            return in_file(content);
        };
        match values.await {
            Ok(values) => {
                let types = describe(this, scene, &values, cx).await;
                return Some(Answer {
                    content,
                    values: Some(values),
                    types,
                });
            }
            Err(AskError::Refused(Refusal::OtherVersion | Refusal::NoSuchThing))
                if tries < TRIES =>
            {
                cx.background_executor().timer(SOON).await;
            }
            Err(error) => {
                tracing::warn!(%error, "the engine does not say what a thing has");
                return in_file(content);
            }
        }
    }
    None
}

/// Shows what the file says when nobody dropped this before.
fn show_when_busy(
    this: &WeakEntity<Inspector>,
    asks: &Asked,
    content: &ThingContent,
    cx: &AsyncWindowContext,
) -> Task<()> {
    let (this, asks, content) = (this.clone(), asks.clone(), content.clone());
    cx.spawn(async move |cx| {
        cx.background_executor().timer(BUSY).await;
        // Fails when the panel closed in the meantime.
        drop(this.update_in(cx, |this, window, cx| {
            this.show_coming(asks, &content, window, cx);
        }));
    })
}

/// Asks what the types are that nobody asked about before.
async fn describe(
    this: &WeakEntity<Inspector>,
    scene: &PathInProject,
    values: &ThingValues,
    cx: &AsyncWindowContext,
) -> Types {
    let asked = this.read_with(cx, |this, cx| {
        let types: Vec<_> = content::wanted(values, &this.types)
            .into_iter()
            .cloned()
            .collect();
        if types.is_empty() {
            return None;
        }
        let engine = this.project.read(cx).engine().read(cx);
        engine.ask_about(scene, DescribeTypes { types })
    });
    let Ok(Some(asked)) = asked else {
        return Types::new();
    };
    match asked.await {
        Ok(found) => {
            let types = found.types.into_iter();
            types
                .map(|one| (one.name.as_str().to_owned(), one))
                .collect()
        }
        Err(error) => {
            tracing::warn!(%error, "the engine does not say what the parts are");
            Types::new()
        }
    }
}
