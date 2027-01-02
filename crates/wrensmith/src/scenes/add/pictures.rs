// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The small pictures of what a person can add. Those of our shapes are in the app, and the engine makes those of the
//! models of the project, for what is in sight.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, LazyLock};

use gpui_kit::{Context, RenderImage, SharedString, Task, WeakEntity};

use super::Chosen;
use super::browse::Browser;
use super::files::File;
use super::things::Thing;
use crate::engine::{Engine, NoPicture, picture_from};
use crate::language::Text;
use crate::scenes::reasons;

type Picture = Arc<RenderImage>;

macro_rules! shapes {
    ($($thing:ident $file:literal)*) => {
        /// Returns the picture of one of our shapes.
        pub(super) fn of_shape(thing: Thing) -> Option<Picture> {
            match thing {
                $(Thing::$thing => {
                    static PICTURE: LazyLock<Option<Picture>> = LazyLock::new(|| {
                        picture_from(include_bytes!(concat!("../../../shapes/", $file, ".png")))
                    });
                    PICTURE.clone()
                })*
                _ => None,
            }
        }
    };
}

shapes! {
    Cube "cube"
    Ball "ball"
    Capsule "capsule"
    Cylinder "cylinder"
    Cone "cone"
    Ring "ring"
    Floor "floor"
    Stairs "stairs"
}

/// What is known about the picture of a file.
enum Known {
    /// Dropping it calls the picture off.
    Comes(#[expect(dead_code, reason = "it only has to live")] Task<()>),
    Here(Picture),
    /// There is none. The words say why, when the file is the reason.
    Not(Option<SharedString>),
}

/// The pictures of the files, as long as the window is open.
pub(super) struct Pictures {
    engine: WeakEntity<Engine>,
    known: BTreeMap<File, Known>,
    /// The files that were drawn since the last look.
    in_sight: BTreeSet<File>,
}

impl Pictures {
    pub(super) const fn new(engine: WeakEntity<Engine>) -> Self {
        Self {
            engine,
            known: BTreeMap::new(),
            in_sight: BTreeSet::new(),
        }
    }

    pub(super) fn of(&self, chosen: &Chosen) -> Option<Picture> {
        match chosen {
            Chosen::Thing(thing) => of_shape(*thing),
            Chosen::File(file) => match self.known.get(file)? {
                Known::Here(picture) => Some(Arc::clone(picture)),
                _ => None,
            },
            _ => None,
        }
    }

    /// Says why a file has no picture, when the file is the reason.
    pub(super) fn why_not(&self, chosen: &Chosen) -> Option<SharedString> {
        let Chosen::File(file) = chosen else {
            return None;
        };
        match self.known.get(file)? {
            Known::Not(why) => why.clone(),
            _ => None,
        }
    }

    /// Calls off what went out of sight. The window calls this each time before it is drawn.
    pub(super) fn look_again(&mut self) {
        let in_sight = std::mem::take(&mut self.in_sight);
        self.known
            .retain(|file, known| !matches!(known, Known::Comes(_)) || in_sight.contains(file));
    }

    /// Returns the pictures that the graphics card has to forget.
    pub(super) fn take_all(&mut self) -> impl Iterator<Item = Picture> + use<> {
        let known = std::mem::take(&mut self.known).into_values();
        known.filter_map(|known| match known {
            Known::Here(picture) => Some(picture),
            _ => None,
        })
    }
}

impl Browser {
    /// Asks for the picture of something that is in sight now.
    pub(super) fn want_picture(&mut self, chosen: &Chosen, cx: &Context<Self>) {
        let Chosen::File(file) = chosen else {
            return;
        };
        if !file.is_model() {
            return;
        }
        self.pictures.in_sight.insert(file.clone());
        if self.pictures.known.contains_key(file) {
            return;
        }
        let (Some(path), engine) = (file.in_project(), self.pictures.engine.clone()) else {
            return;
        };
        let of = file.clone();
        let comes = cx.spawn(async move |this, cx| {
            // Fails when the project closed in the meantime.
            let Ok(made) = engine.update(cx, |engine, cx| engine.small_picture(path, cx)) else {
                return;
            };
            let known = match made.await {
                Ok(picture) => Known::Here(picture),
                Err(NoPicture::NotNow) => Known::Not(None),
                Err(NoPicture::Because(problem)) => Known::Not(Some(reasons::told(&problem))),
                Err(NoPicture::EndedTheEngine) => {
                    Known::Not(Some(Text::new("add.ended_the_engine").into()))
                }
            };
            // Fails when the window closed in the meantime.
            drop(this.update(cx, |this, cx| {
                this.pictures.known.insert(of, known);
                cx.notify();
            }));
        });
        let comes = Known::Comes(comes);
        self.pictures.known.insert(file.clone(), comes);
    }
}
