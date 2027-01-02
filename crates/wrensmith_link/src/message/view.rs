// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde::{Deserialize, Serialize};

/// The most pixels at each side of the view. Graphics cards promise a picture of this size.
pub const MOST_PIXELS: u32 = 8192;

/// How many pixels a picture has at each side.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "RawSize")]
pub struct PixelSize {
    width: u32,
    height: u32,
}

/// A part of the view, in whole pixels from the left and from the top. It can lie over an edge.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[non_exhaustive]
pub struct PixelArea {
    /// How many pixels of the view are left of it.
    pub left: u32,
    /// How many are above it.
    pub top: u32,
    /// How large it is.
    pub size: PixelSize,
}

impl PixelArea {
    /// Returns the area with this corner at the upper left.
    #[must_use]
    pub const fn new(left: u32, top: u32, size: PixelSize) -> Self {
        Self { left, top, size }
    }

    /// Whether all of it lies in a picture of this size.
    #[must_use]
    pub fn is_in(self, picture: PixelSize) -> bool {
        let fits =
            |from: u32, length, whole| from.checked_add(length).is_some_and(|end| end <= whole);
        fits(self.left, self.size.width, picture.width)
            && fits(self.top, self.size.height, picture.height)
    }
}

/// The view in the window of the app.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(try_from = "RawView")]
pub struct ViewSize {
    /// How many pixels it has.
    pixels: PixelSize,
    /// How many pixels of the screen are one unit of the interface, such as 2 on a fine screen.
    scale: f32,
    /// Where the small picture of the selected camera goes, when there is room for it.
    camera: Option<PixelArea>,
}

/// A place in the view, or a distance in it, in pixels from the left and from the top.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(try_from = "RawPoint")]
pub struct Point {
    x: f32,
    y: f32,
}

impl PixelSize {
    /// Returns the size, or nothing when a side is 0 or longer than [`MOST_PIXELS`].
    #[must_use]
    pub fn new(width: u32, height: u32) -> Option<Self> {
        let fits = |side| (1..=MOST_PIXELS).contains(&side);
        (fits(width) && fits(height)).then_some(Self { width, height })
    }

    /// Returns the pixels in one row.
    #[must_use]
    pub const fn width(self) -> u32 {
        self.width
    }

    /// Returns the number of rows.
    #[must_use]
    pub const fn height(self) -> u32 {
        self.height
    }
}

impl ViewSize {
    /// Returns the size, or nothing when the scale is not between 0.1 and 16.
    #[must_use]
    pub fn new(pixels: PixelSize, scale: f32) -> Option<Self> {
        (0.1..=16.0).contains(&scale).then_some(Self {
            pixels,
            scale,
            camera: None,
        })
    }

    /// Returns the same view with a small picture of what the selected camera sees, or without one.
    ///
    /// The engine draws it over that part of the view while one camera is selected, and only when it lies in the view.
    #[must_use]
    pub const fn with_camera(mut self, camera: Option<PixelArea>) -> Self {
        self.camera = camera;
        self
    }

    /// Returns where the small picture of the selected camera goes.
    #[must_use]
    pub const fn camera(self) -> Option<PixelArea> {
        self.camera
    }

    /// Returns how many pixels the next pictures should have.
    #[must_use]
    pub const fn pixels(self) -> PixelSize {
        self.pixels
    }

    /// Returns how many pixels of the screen are one unit of the interface.
    #[must_use]
    pub const fn scale(self) -> f32 {
        self.scale
    }
}

impl Point {
    /// Returns the point, or nothing when a number is infinite or no number.
    ///
    /// It can lie outside the view, as while the user drags out of it.
    #[must_use]
    pub fn new(x: f32, y: f32) -> Option<Self> {
        (x.is_finite() && y.is_finite()).then_some(Self { x, y })
    }

    /// Returns the pixels from the left.
    #[must_use]
    pub const fn x(self) -> f32 {
        self.x
    }

    /// Returns the pixels from the top.
    #[must_use]
    pub const fn y(self) -> f32 {
        self.y
    }
}

#[derive(Deserialize)]
struct RawSize {
    width: u32,
    height: u32,
}

#[derive(Deserialize)]
struct RawView {
    pixels: PixelSize,
    scale: f32,
    #[serde(default)]
    camera: Option<PixelArea>,
}

#[derive(Deserialize)]
struct RawPoint {
    x: f32,
    y: f32,
}

impl TryFrom<RawSize> for PixelSize {
    type Error = &'static str;

    fn try_from(raw: RawSize) -> Result<Self, Self::Error> {
        Self::new(raw.width, raw.height).ok_or("no size of a picture")
    }
}

impl TryFrom<RawView> for ViewSize {
    type Error = &'static str;

    fn try_from(raw: RawView) -> Result<Self, Self::Error> {
        let view = Self::new(raw.pixels, raw.scale).ok_or("no scale of a screen")?;
        Ok(view.with_camera(raw.camera))
    }
}

impl TryFrom<RawPoint> for Point {
    type Error = &'static str;

    fn try_from(raw: RawPoint) -> Result<Self, Self::Error> {
        Self::new(raw.x, raw.y).ok_or("no place in the view")
    }
}
