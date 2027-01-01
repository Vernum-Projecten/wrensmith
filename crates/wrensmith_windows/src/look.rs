// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::sync::Arc;

use windows::Foundation::TypedEventHandler;
use windows::UI::Color;
use windows::UI::ViewManagement::{AccessibilitySettings, UIColorType, UIElementType, UISettings};
use windows::core::Result;

/// Is how Windows looks now.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowsLook {
    /// The colours of the contrast theme, when one is on.
    pub contrast: Option<ContrastColours>,
    /// Whether light text stands on a dark background.
    pub is_dark: bool,
    /// The "Text size" under Accessibility, from 1 to 2.25.
    pub text_size: f64,
}

/// Holds the colours that a person chose for a contrast theme, each as red, green and blue.
///
/// They come in pairs, and only the two of a pair are sure to be readable together.
/// <https://learn.microsoft.com/en-us/windows/apps/design/accessibility/high-contrast-themes>
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContrastColours {
    /// Behind text, links and what is off.
    pub background: [u8; 3],
    /// Text and borders on the background.
    pub text: [u8; 3],
    /// Links on the background, and nothing else.
    pub link: [u8; 3],
    /// What is off, on the background. It is not for text of less importance.
    pub disabled: [u8; 3],
    /// Behind what is selected, under the mouse, pressed or in progress.
    pub selection: [u8; 3],
    /// Text on a selection.
    pub selected_text: [u8; 3],
    /// Behind the text of a button, and of anything else that a person can use.
    pub button: [u8; 3],
    /// Text of a button.
    pub button_text: [u8; 3],
}

/// Asks Windows how it looks now. It takes less than a millisecond.
///
/// # Errors
///
/// Returns the error of Windows.
pub fn windows_look() -> io::Result<WindowsLook> {
    Ok(read(&UISettings::new()?)?)
}

fn read(settings: &UISettings) -> Result<WindowsLook> {
    let contrast = AccessibilitySettings::new()?.HighContrast()?;
    Ok(WindowsLook {
        contrast: contrast.then(|| colours(settings)).transpose()?,
        is_dark: is_light(settings.GetColorValue(UIColorType::Foreground)?),
        text_size: settings.TextScaleFactor()?,
    })
}

/// <https://learn.microsoft.com/en-us/uwp/api/windows.ui.viewmanagement.uisettings.uielementcolor>
fn colours(settings: &UISettings) -> Result<ContrastColours> {
    let colour = |part| {
        let Color { R, G, B, .. } = settings.UIElementColor(part)?;
        Ok::<_, windows::core::Error>([R, G, B])
    };
    Ok(ContrastColours {
        background: colour(UIElementType::Window)?,
        text: colour(UIElementType::WindowText)?,
        link: colour(UIElementType::Hotlight)?,
        disabled: colour(UIElementType::GrayText)?,
        selection: colour(UIElementType::Highlight)?,
        selected_text: colour(UIElementType::HighlightText)?,
        button: colour(UIElementType::ButtonFace)?,
        button_text: colour(UIElementType::ButtonText)?,
    })
}

/// Weighs the parts of a colour as Microsoft does for the same question.
///
/// <https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/ui/apply-windows-themes>
fn is_light(colour: Color) -> bool {
    let [red, green, blue] = [colour.R, colour.G, colour.B].map(u32::from);
    5 * green + 2 * red + blue > 8 * 128
}

/// Hears each change of [`WindowsLook`] until it is dropped.
#[derive(Debug)]
pub struct WindowsLookChanges {
    settings: UISettings,
    colours: i64,
    text_size: i64,
}

impl WindowsLookChanges {
    /// Calls `tell` in a thread of Windows, a few times for one change.
    ///
    /// The event for contrast itself does not work in an app like ours. A contrast theme changes the
    /// colours, and that event does.
    ///
    /// # Errors
    ///
    /// Returns the error of Windows.
    pub fn hear(tell: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        let tell = Arc::new(tell);
        let handler = || {
            let tell = Arc::clone(&tell);
            TypedEventHandler::new(move |_, _| {
                tell();
                Ok(())
            })
        };
        let settings = UISettings::new()?;
        let colours = settings.ColorValuesChanged(&handler())?;
        let text_size = settings.TextScaleFactorChanged(&handler())?;
        Ok(Self {
            settings,
            colours,
            text_size,
        })
    }
}

impl Drop for WindowsLookChanges {
    fn drop(&mut self) {
        // NOTE: Windows forgets the rest with the settings, and nobody can do anything about an error.
        let _gone = self.settings.RemoveColorValuesChanged(self.colours);
        let _gone = self.settings.RemoveTextScaleFactorChanged(self.text_size);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_says_how_it_looks() {
        let look = windows_look().expect("an answer");
        assert!((1.0..=2.25).contains(&look.text_size), "{look:?}");
        let _changes = WindowsLookChanges::hear(|| {}).expect("a listener");
    }

    #[test]
    fn the_colours_have_values_also_without_a_contrast_theme() {
        let colours = colours(&UISettings::new().expect("settings")).expect("colours");
        assert_ne!(colours.background, colours.text);
        assert_ne!(colours.selection, colours.selected_text);
    }

    #[test]
    fn light_colours_are_told_from_dark_ones() {
        for ([red, green, blue], expected) in [
            ([255, 255, 255], true),
            ([255, 255, 0], true),
            ([0, 0, 0], false),
            ([32, 32, 32], false),
            ([0, 0, 255], false),
        ] {
            let colour = Color {
                A: 255,
                R: red,
                G: green,
                B: blue,
            };
            assert_eq!(is_light(colour), expected, "{colour:?}");
        }
    }
}
