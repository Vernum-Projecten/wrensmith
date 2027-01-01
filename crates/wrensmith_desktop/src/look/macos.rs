// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;

use objc2::MainThreadMarker;
use objc2_app_kit::{NSAppearance, NSApplication, NSWorkspace};
use objc2_foundation::{NSArray, NSString};

use super::{Brightness, Contrast, SystemLook};

/// macOS has nothing to hold, because GPUI tells about its changes.
pub(super) type Held = ();

const LIGHT: &str = "NSAppearanceNameAqua";
const DARK: &str = "NSAppearanceNameDarkAqua";

#[expect(clippy::unnecessary_wraps, reason = "Linux has no answer at once")]
pub(super) fn at_once() -> Option<SystemLook> {
    let is_strong = NSWorkspace::sharedWorkspace().accessibilityDisplayShouldIncreaseContrast();
    let main = MainThreadMarker::new();
    Some(SystemLook {
        contrast: if is_strong {
            Contrast::Strong
        } else {
            Contrast::Normal
        },
        brightness: main
            .map(|main| NSApplication::sharedApplication(main).effectiveAppearance())
            .map(|appearance| brightness(&appearance)),
        text_size: None,
        motion: None,
    })
}

#[expect(clippy::unnecessary_wraps, reason = "Linux and Windows can fail")]
pub(super) fn follow(_tell: impl Fn(SystemLook) + Send + Sync + 'static) -> io::Result<Held> {
    Ok(())
}

/// Finds out whether an appearance is a light or a dark one.
///
/// macOS has more appearances than two, such as those for more contrast, and can get new ones. So Apple
/// says to ask for the nearest one, and never to compare names.
/// <https://developer.apple.com/documentation/appkit/nsappearance/bestmatch(from:)>
fn brightness(appearance: &NSAppearance) -> Brightness {
    let dark = NSString::from_str(DARK);
    let both = NSArray::from_retained_slice(&[NSString::from_str(LIGHT), dark.clone()]);
    match appearance.bestMatchFromAppearancesWithNames(&both) {
        Some(nearest) if nearest == dark => Brightness::Dark,
        _ => Brightness::Light,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dark_look_stays_dark_with_more_contrast() {
        for (name, expected) in [
            (LIGHT, Brightness::Light),
            (DARK, Brightness::Dark),
            ("NSAppearanceNameVibrantLight", Brightness::Light),
            ("NSAppearanceNameVibrantDark", Brightness::Dark),
            ("NSAppearanceNameAccessibilityAqua", Brightness::Light),
            ("NSAppearanceNameAccessibilityDarkAqua", Brightness::Dark),
            ("NSAppearanceNameAccessibilityVibrantDark", Brightness::Dark),
        ] {
            let appearance = NSAppearance::appearanceNamed(&NSString::from_str(name));
            let appearance = appearance.expect("an appearance of macOS");
            assert_eq!(brightness(&appearance), expected, "{name}");
        }
    }

    #[test]
    fn this_mac_says_which_contrast_it_has() {
        let look = at_once().expect("an answer");
        assert_ne!(look.contrast, Contrast::Unknown);
    }
}
