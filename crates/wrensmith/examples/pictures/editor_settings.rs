// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The window with the editor settings, with the files that a person can have.

use std::fs;
use std::path::Path;

use gpui_kit::{px, size};
use wrensmith::EditorSettings;

use crate::messages::{Made, open};
use crate::{newest, picture, resize};

/// The name of a picture, the settings file, and whether the window is as small as it goes.
const FILES: [(&str, &str, bool); 7] = [
    ("nothing-chosen", "", false),
    ("dark", "theme = \"dark\"\n", false),
    (
        "light-wrong",
        "theme = \"light\"\ntext_size = \"huge\"\nlanguage = \"nl\"\n",
        false,
    ),
    (
        "dark-strong",
        "theme = \"dark\"\ncontrast = \"strong\"\n",
        false,
    ),
    (
        "light-strong",
        "theme = \"light\"\ncontrast = \"strong\"\n",
        false,
    ),
    ("dark-200", "theme = \"dark\"\ntext_size = 200\n", false),
    ("smallest-200", "theme = \"dark\"\ntext_size = 200\n", true),
];

#[expect(clippy::disallowed_methods, reason = "the sizes of windows are pixels")]
pub(crate) fn draw_all(to: &Path) -> Made {
    for (name, text, is_smallest) in FILES {
        let around = tempfile::tempdir()?;
        fs::create_dir_all(around.path().join("settings"))?;
        let text = format!("[interface]\n{text}");
        fs::write(around.path().join("settings/settings.toml"), text)?;
        let mut cx = open(around.path());
        newest(&mut cx, 1)?;
        cx.update(|cx| cx.dispatch_action(&EditorSettings));
        let window = newest(&mut cx, 2)?;
        if is_smallest {
            resize(&mut cx, window, size(px(640.), px(440.)))?;
        }
        picture(&mut cx, window, &to.join(format!("settings-{name}.png")))?;
    }
    Ok(())
}
