// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The pictures of the engine on their way to the tab that shows them.

use std::sync::Arc;

use gpui_kit::RenderImage;
use image::{Frame, RgbaImage};
use wrensmith_link::app::{Picture, PixelFormat};
use wrensmith_link::message::{InputNumber, PathInProject};

/// The newest picture of the scene in the view.
///
/// It is an entity of its own, so that a picture draws the tab again and wakes nobody else.
#[derive(Debug, Default)]
pub(crate) struct Screen {
    scene: Option<PathInProject>,
    /// Pictures before this input still show another scene, or nothing.
    from: Option<InputNumber>,
    picture: Option<Arc<RenderImage>>,
    is_live: bool,
}

impl Screen {
    /// Waits for the pictures of a scene, which begin with this input.
    pub(super) fn show(&mut self, scene: PathInProject, from: Option<InputNumber>) {
        *self = Self {
            scene: Some(scene),
            from,
            picture: None,
            is_live: false,
        };
    }

    /// Takes no picture until the next [`show`](Self::show).
    pub(super) fn clear(&mut self) {
        *self = Self::default();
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
        let number = picture.input().get();
        let Some(picture) = image(picture) else {
            tracing::error!("a picture of the engine has a form that the app does not know");
            return false;
        };
        // `pictures --speed` in the examples times these.
        tracing::trace!(number, "a picture came with this input");
        self.picture = Some(Arc::new(picture));
        self.is_live = true;
        true
    }

    /// Whether a picture of this scene arrived since it opened.
    pub(crate) fn shows(&self, scene: &PathInProject) -> bool {
        self.is_live && self.scene.as_ref() == Some(scene)
    }

    /// Hands over the newest picture when it shows this scene.
    pub(crate) fn picture_of(&mut self, scene: &PathInProject) -> Option<Arc<RenderImage>> {
        if self.scene.as_ref() != Some(scene) {
            return None;
        }
        self.picture.take()
    }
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
