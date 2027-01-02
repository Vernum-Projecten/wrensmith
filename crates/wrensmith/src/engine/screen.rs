// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The pictures of the engine on their way to the tab that shows them.

use std::collections::VecDeque;
use std::sync::Arc;

use gpui_kit::{Bounds, DevicePixels, Hitbox, Pixels, Point, RenderImage, Window};
use image::{Frame, RgbaImage};
use wrensmith_link::app::{Picture, PixelFormat};
use wrensmith_link::message::{InputNumber, PathInProject, PixelArea};

/// The newest picture of the scene in the view.
///
/// It is an entity of its own, so that a picture draws the tab again and wakes nobody else.
#[derive(Debug, Default)]
pub(crate) struct Screen {
    scene: Option<PathInProject>,
    /// Pictures before this input still show another scene, or nothing.
    from: Option<InputNumber>,
    picture: Option<NewPicture>,
    /// Where the small picture of a camera goes, from each of these inputs on.
    small: VecDeque<(InputNumber, Option<PixelArea>)>,
    is_live: bool,
    seen: Option<Seen>,
}

/// What the view painted last.
#[derive(Debug)]
pub(crate) struct Seen {
    pub(crate) picture: Arc<RenderImage>,
    /// Where all of the picture stands in the window, also what is outside of the view.
    pub(crate) place: Bounds<Pixels>,
    /// The view itself, which knows what of ours is over it.
    pub(crate) view: Hitbox,
}

/// A picture of the view, and where in it the small one of a camera is.
pub(crate) type NewPicture = (Arc<RenderImage>, Option<PixelArea>);

impl Screen {
    /// Waits for the pictures of a scene, which begin with this input.
    pub(super) fn show(&mut self, scene: PathInProject, from: Option<InputNumber>) {
        *self = Self {
            scene: Some(scene),
            from,
            picture: None,
            small: std::mem::take(&mut self.small),
            is_live: false,
            seen: None,
        };
    }

    /// Takes no picture until the next [`show`](Self::show).
    pub(super) fn clear(&mut self) {
        *self = Self {
            small: std::mem::take(&mut self.small),
            ..Self::default()
        };
    }

    /// Notes where the small picture of a camera goes from this input on. Another engine counts from the start.
    pub(super) fn note_small(&mut self, from: InputNumber, at: Option<PixelArea>) {
        self.small.retain(|(number, _)| *number < from);
        if self.small.back().map(|(_, last)| *last) != Some(at) {
            self.small.push_back((from, at));
        }
    }

    /// Returns where a picture with this input has it. What only older ones had is not needed any more.
    fn small_in(&mut self, input: InputNumber) -> Option<PixelArea> {
        while self.small.get(1).is_some_and(|(from, _)| *from <= input) {
            self.small.pop_front();
        }
        let (from, at) = self.small.front()?;
        at.filter(|_| *from <= input)
    }

    /// Notes an input of the view. A scene that opened before the view had a size begins with it.
    pub(super) fn begin_with(&mut self, input: InputNumber) {
        if self.scene.is_some() {
            self.from.get_or_insert(input);
        }
    }

    /// Keeps a picture, and says whether it is one of the scene.
    pub(super) fn take(&mut self, picture: Picture) -> bool {
        if self.from.is_none_or(|from| picture.input() < from) {
            return false;
        }
        let input = picture.input();
        let number = input.get();
        let Some(picture) = image(picture) else {
            tracing::error!("a picture of the engine has a form that the app does not know");
            return false;
        };
        // `pictures --speed` in the examples times these.
        tracing::trace!(number, "a picture came with this input");
        self.picture = Some((Arc::new(picture), self.small_in(input)));
        self.is_live = true;
        true
    }

    pub(crate) fn is_seen(&mut self, seen: Seen) {
        self.seen = Some(seen);
    }

    /// Returns red, green and blue at a place of the window, as the view shows them. There is no colour where a bar or
    /// a menu is over the view.
    pub(super) fn colour_at(&self, at: Point<Pixels>, window: &Window) -> Option<[u8; 3]> {
        let Seen {
            picture,
            place,
            view,
        } = self.seen.as_ref()?;
        if !place.contains(&at) || !view.is_hovered_at(at, window) {
            return None;
        }
        let size = picture.size(0);
        let way = at - place.origin;
        let column = pixel(way.x / place.size.width, size.width)?;
        let row = pixel(way.y / place.size.height, size.height)?;
        let width = usize::try_from(i32::from(size.width)).ok()?;
        let first = row
            .checked_mul(width)?
            .checked_add(column)?
            .checked_mul(4)?;
        let &[blue, green, red, _] = picture.as_bytes(0)?.get(first..first.checked_add(4)?)? else {
            return None;
        };
        Some([red, green, blue])
    }

    /// Whether a picture of this scene arrived since it opened.
    pub(crate) fn shows(&self, scene: &PathInProject) -> bool {
        self.is_live && self.scene.as_ref() == Some(scene)
    }

    /// Hands over the newest picture when it shows this scene.
    pub(crate) fn picture_of(&mut self, scene: &PathInProject) -> Option<NewPicture> {
        if self.scene.as_ref() != Some(scene) {
            return None;
        }
        self.picture.take()
    }
}

/// Returns which of so many pixels is at a part of the way.
fn pixel(part: f32, count: DevicePixels) -> Option<usize> {
    let count = i32::from(count);
    let at = (f64::from(part) * f64::from(count)).floor();
    let at = at.clamp(0., f64::from(count.checked_sub(1)?));
    format!("{at:.0}").parse().ok()
}

/// Gives the pixels to GPUI without a copy.
///
/// NOTE: gpui 0.3.0, `RenderImage`: its frames hold blue, green, red and alpha in this order,
/// which is also what the engine sends. The type only has another name.
fn image(picture: Picture) -> Option<RenderImage> {
    if picture.format() != PixelFormat::Bgra8Srgb {
        return None;
    }
    let size = picture.size();
    let pixels = RgbaImage::from_raw(size.width(), size.height(), picture.into_pixels())?;
    Some(RenderImage::new(vec![Frame::new(pixels)]))
}
