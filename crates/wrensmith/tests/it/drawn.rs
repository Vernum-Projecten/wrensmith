// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A text system that remembers every text that a window draws, however it is drawn.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use gpui_kit::{
    Bounds, DevicePixels, Font, FontId, FontMetrics, FontRun, GlyphId, LineLayout, NoopTextSystem,
    Pixels, PlatformTextSystem, Point, RenderGlyphParams, Result, Size, TestAppContext,
    TestDispatcher, TextRenderingMode,
};

pub(crate) struct Drawn {
    texts: Mutex<BTreeSet<String>>,
    /// Each text with its size in pixels and its font.
    sizes: Mutex<Vec<(String, f32, String)>>,
    fonts: Mutex<Vec<String>>,
    /// Whether each letter takes a pixel, so that it is in the picture with its colour.
    has_letters: bool,
    /// Makes each letter 0.6 times as wide as the text size, which is wider than most fonts.
    system: NoopTextSystem,
}

impl Drawn {
    /// Returns an app for a test, and what it draws.
    pub(crate) fn context() -> (TestAppContext, Arc<Self>) {
        let drawn = Arc::new(Self::new(false));
        let dispatcher = TestDispatcher::new(0);
        let cx = TestAppContext::build_with_text_system(dispatcher, None, drawn.clone());
        (cx, drawn)
    }

    pub(crate) fn new(has_letters: bool) -> Self {
        Self {
            texts: Mutex::default(),
            sizes: Mutex::default(),
            fonts: Mutex::default(),
            has_letters,
            system: NoopTextSystem::new(),
        }
    }

    /// Returns the texts since the last call.
    pub(crate) fn take(&self) -> BTreeSet<String> {
        std::mem::take(&mut self.texts.lock().unwrap())
    }

    /// Returns the texts since the last call, with the size in pixels and the font of each.
    pub(crate) fn take_sizes(&self) -> Vec<(String, f32, String)> {
        std::mem::take(&mut self.sizes.lock().unwrap())
    }
}

impl PlatformTextSystem for Drawn {
    fn layout_line(&self, text: &str, size: Pixels, runs: &[FontRun]) -> LineLayout {
        self.texts.lock().unwrap().insert(text.to_owned());
        let fonts = self.fonts.lock().unwrap();
        for run in runs {
            let font = fonts.get(run.font_id.0).cloned().unwrap_or_default();
            let mut sizes = self.sizes.lock().unwrap();
            sizes.push((text.to_owned(), size.into(), font));
        }
        drop(fonts);
        self.system.layout_line(text, size, runs)
    }

    fn add_fonts(&self, fonts: Vec<Cow<'static, [u8]>>) -> Result<()> {
        self.system.add_fonts(fonts)
    }

    fn all_font_names(&self) -> Vec<String> {
        self.system.all_font_names()
    }

    fn font_id(&self, font: &Font) -> Result<FontId> {
        // Each family gets its own number, which the text system for tests does not do.
        let mut fonts = self.fonts.lock().unwrap();
        let known = fonts
            .iter()
            .position(|known| *known == font.family.as_ref());
        Ok(FontId(known.unwrap_or_else(|| {
            fonts.push(font.family.to_string());
            fonts.len() - 1
        })))
    }

    fn font_metrics(&self, font: FontId) -> FontMetrics {
        self.system.font_metrics(font)
    }

    fn typographic_bounds(&self, font: FontId, glyph: GlyphId) -> Result<Bounds<f32>> {
        self.system.typographic_bounds(font, glyph)
    }

    fn advance(&self, font: FontId, glyph: GlyphId) -> Result<Size<f32>> {
        self.system.advance(font, glyph)
    }

    fn glyph_for_char(&self, font: FontId, letter: char) -> Option<GlyphId> {
        self.system.glyph_for_char(font, letter)
    }

    fn glyph_raster_bounds(&self, glyph: &RenderGlyphParams) -> Result<Bounds<DevicePixels>> {
        if self.has_letters {
            let one = DevicePixels(1);
            return Ok(Bounds::new(Point::default(), Size::new(one, one)));
        }
        self.system.glyph_raster_bounds(glyph)
    }

    fn rasterize_glyph(
        &self,
        glyph: &RenderGlyphParams,
        bounds: Bounds<DevicePixels>,
    ) -> Result<(Size<DevicePixels>, Vec<u8>)> {
        self.system.rasterize_glyph(glyph, bounds)
    }

    fn recommended_rendering_mode(&self, font: FontId, size: Pixels) -> TextRenderingMode {
        self.system.recommended_rendering_mode(font, size)
    }
}
