// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A text system that remembers every text that a window draws, however it is drawn.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use gpui_kit::{
    Bounds, DevicePixels, Font, FontId, FontMetrics, FontRun, GlyphId, LineLayout, NoopTextSystem,
    Pixels, PlatformTextSystem, RenderGlyphParams, Result, Size, TestAppContext, TestDispatcher,
    TextRenderingMode,
};

pub(crate) struct Drawn {
    texts: Mutex<BTreeSet<String>>,
    /// Makes each letter 0.6 times as wide as the text size, which is wider than most fonts.
    system: NoopTextSystem,
}

impl Drawn {
    /// Returns an app for a test, and what it draws.
    pub(crate) fn context() -> (TestAppContext, Arc<Self>) {
        let drawn = Arc::new(Self {
            texts: Mutex::default(),
            system: NoopTextSystem::new(),
        });
        let dispatcher = TestDispatcher::new(0);
        let cx = TestAppContext::build_with_text_system(dispatcher, None, drawn.clone());
        (cx, drawn)
    }

    /// Returns the texts since the last call.
    pub(crate) fn take(&self) -> BTreeSet<String> {
        std::mem::take(&mut self.texts.lock().unwrap())
    }
}

impl PlatformTextSystem for Drawn {
    fn layout_line(&self, text: &str, size: Pixels, runs: &[FontRun]) -> LineLayout {
        self.texts.lock().unwrap().insert(text.to_owned());
        self.system.layout_line(text, size, runs)
    }

    fn add_fonts(&self, fonts: Vec<Cow<'static, [u8]>>) -> Result<()> {
        self.system.add_fonts(fonts)
    }

    fn all_font_names(&self) -> Vec<String> {
        self.system.all_font_names()
    }

    fn font_id(&self, font: &Font) -> Result<FontId> {
        self.system.font_id(font)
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
