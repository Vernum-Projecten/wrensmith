// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person chooses about the look of the app.

/// How the app looks: its brightness, its contrast and its size.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Look {
    /// Light, dark, or as the system has it.
    pub brightness: Brightness,
    /// The normal colours, or those with a strong contrast.
    pub contrast: Contrast,
    /// The size of the whole interface.
    pub size: InterfaceSize,
}

/// Whether the app is light or dark.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Brightness {
    /// As the system has it, and changes with it.
    #[default]
    System,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

/// How far the colours of text and edges are from what is behind them.
///
/// GPUI does not tell which contrast the system asks for, so the person chooses it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Contrast {
    /// Text has a contrast of at least 4.5 to 1.
    #[default]
    Normal,
    /// Text has a contrast of at least 7 to 1, and every edge is clearly visible.
    Strong,
}

/// The size of the whole interface in percent, from 75 to 200.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct InterfaceSize(u16);

impl Default for InterfaceSize {
    fn default() -> Self {
        Self::NORMAL
    }
}

impl InterfaceSize {
    /// The size of the designs.
    pub const NORMAL: Self = Self(100);
    /// The smallest size, for a person who wants to see more at once.
    pub const SMALLEST: Self = Self(75);
    /// The largest size, at which the smallest window still works.
    pub const LARGEST: Self = Self(200);

    /// The sizes that [`larger`](Self::larger) and [`smaller`](Self::smaller) stop at.
    pub const STEPS: [Self; 8] = [
        Self::SMALLEST,
        Self(90),
        Self::NORMAL,
        Self(110),
        Self(125),
        Self(150),
        Self(175),
        Self::LARGEST,
    ];

    /// Returns the size of so many percent, or the nearest one that the app offers.
    #[must_use]
    pub fn new(percent: u16) -> Self {
        Self(percent).clamp(Self::SMALLEST, Self::LARGEST)
    }

    /// Returns the size in percent.
    #[must_use]
    pub fn percent(self) -> u16 {
        self.0
    }

    /// Returns the next larger step, or the largest size.
    #[must_use]
    pub fn larger(self) -> Self {
        let mut steps = Self::STEPS.into_iter();
        steps.find(|step| *step > self).unwrap_or(Self::LARGEST)
    }

    /// Returns the next smaller step, or the smallest size.
    #[must_use]
    pub fn smaller(self) -> Self {
        let mut steps = Self::STEPS.into_iter().rev();
        steps.find(|step| *step < self).unwrap_or(Self::SMALLEST)
    }
}

#[cfg(test)]
mod tests {
    use super::InterfaceSize;

    #[test]
    fn a_size_outside_the_limits_becomes_the_nearest_one() {
        for (asked, given) in [
            (0, 75),
            (74, 75),
            (75, 75),
            (133, 133),
            (200, 200),
            (900, 200),
        ] {
            assert_eq!(InterfaceSize::new(asked).percent(), given);
        }
    }

    #[test]
    fn the_steps_go_up_and_down_and_stop_at_the_ends() {
        let mut size = InterfaceSize::SMALLEST;
        for step in InterfaceSize::STEPS {
            assert_eq!(size, step);
            size = size.larger();
        }
        assert_eq!(size, InterfaceSize::LARGEST);
        for step in InterfaceSize::STEPS.into_iter().rev() {
            assert_eq!(size, step);
            size = size.smaller();
        }
        assert_eq!(size, InterfaceSize::SMALLEST);
    }

    #[test]
    fn a_size_between_two_steps_goes_to_the_nearest_step_on_each_side() {
        let between = InterfaceSize::new(133);
        assert_eq!(between.larger().percent(), 150);
        assert_eq!(between.smaller().percent(), 125);
    }
}
