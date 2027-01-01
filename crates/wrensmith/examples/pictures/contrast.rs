// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The app as the system asks for it: strong contrast, and the colours of a contrast theme of Windows.

use std::error::Error;
use std::path::Path;

use gpui_kit::test::{TestEventExt, TestQueryExt, TestWindowExt};
use gpui_kit::{AnyWindowHandle, HeadlessAppContext, MouseButton, Pixels, Role, Size, px, size};
use wrensmith::EditorSettings;
use wrensmith::theme::{Brightness, InterfaceSize, Look, set_look, told};
use wrensmith_desktop::look::{ChosenColours, Contrast, SystemLook};

use crate::messages::{Made, open};
use crate::scenes::{self, game, show, wait_for_the_picture};
use crate::{newest, picture, resize};

/// "Aquatic" and "Desert", from their files on Windows Server 2025.
const AQUATIC: ChosenColours = ChosenColours {
    background: [32, 32, 32],
    text: [255, 255, 255],
    link: [117, 233, 252],
    disabled: [166, 166, 166],
    selection: [142, 227, 240],
    selected_text: [38, 59, 80],
    button: [32, 32, 32],
    button_text: [255, 255, 255],
};
const DESERT: ChosenColours = ChosenColours {
    background: [255, 250, 239],
    text: [61, 61, 61],
    link: [28, 94, 117],
    disabled: [103, 103, 103],
    selection: [144, 57, 9],
    selected_text: [255, 245, 227],
    button: [255, 250, 239],
    button_text: [32, 32, 32],
};
/// A theme that a person made, in which no colour can stand in for another one.
const OWN: ChosenColours = ChosenColours {
    background: [0, 0, 0],
    text: [255, 255, 255],
    link: [112, 235, 222],
    disabled: [166, 166, 166],
    selection: [255, 215, 0],
    selected_text: [32, 0, 64],
    button: [255, 255, 255],
    button_text: [0, 0, 0],
};

/// The name of a picture, what the system says, whether it is dark, and the size in percent.
const SYSTEMS: [(&str, Contrast, bool, u16); 8] = [
    ("strong-dark", Contrast::Strong, true, 100),
    ("strong-light", Contrast::Strong, false, 100),
    ("strong-dark-200", Contrast::Strong, true, 200),
    ("aquatic", Contrast::Chosen(AQUATIC), true, 100),
    ("desert", Contrast::Chosen(DESERT), false, 100),
    ("own", Contrast::Chosen(OWN), true, 100),
    ("aquatic-200", Contrast::Chosen(AQUATIC), true, 200),
    ("unknown", Contrast::Unknown, true, 100),
];

#[expect(clippy::disallowed_methods, reason = "the sizes of windows are pixels")]
pub(crate) fn draw_all(to: &Path) -> Made {
    let around = tempfile::tempdir()?;
    let mut cx = open(around.path());
    let home = newest(&mut cx, 1)?;
    draw_each(&mut cx, home, "home", to)?;
    cx.update(|cx| cx.dispatch_action(&EditorSettings));
    let settings = newest(&mut cx, 2)?;
    draw_each(&mut cx, settings, "settings", to)?;
    cx.update_window(settings, |_, window, cx| {
        window.render_frame(cx);
        window.click("contrasts", cx);
        window.render_frame(cx);
        window.press("down", cx);
    })?;
    draw_each(&mut cx, settings, "list", to)?;
    cx.update_window(settings, |_, window, cx| window.press("escape", cx))?;
    draw_largest(&mut cx, home, size(px(800.), px(500.)), "home", to)?;
    draw_largest(&mut cx, settings, size(px(640.), px(440.)), "settings", to)?;
    drop(cx);

    let (desk, folder) = game(
        "wrensmith_stand_in",
        &[("island.bsn", ""), ("creatures/herd.bsn", "")],
    )?;
    let mut scene = scenes::open(desk, &folder)?;
    show(&mut scene, "creatures/herd.bsn")?;
    show(&mut scene, "island.bsn")?;
    wait_for_the_picture(&mut scene)?;
    let window = scene.window().ok_or("no window")?;
    // A click chooses a row, so that the picture has one.
    scene.cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let rows = window.find_all_by_role(Role::ListItem);
        let row = rows.iter().find(|row| row.label() == Some("island.bsn"));
        let row = row.ok_or("no row")?.bounds().center();
        window.pointer_down(row, MouseButton::Left, cx);
        window.pointer_up(row, MouseButton::Left, cx);
        Ok::<_, Box<dyn Error>>(())
    })??;
    scene.cx.run_until_parked();
    draw_each(&mut scene.cx, window, "project", to)?;
    scene.run("palette::OpenPalette", None)?;
    scene.cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.press("down", cx);
    })?;
    draw_each(&mut scene.cx, window, "palette", to)
}

/// Draws the smallest windows as large as the setting and Windows together can make them.
fn draw_largest(
    cx: &mut HeadlessAppContext,
    window: AnyWindowHandle,
    smallest: Size<Pixels>,
    name: &str,
    to: &Path,
) -> Made {
    let (_, contrast, _, _) = SYSTEMS[3];
    cx.update(|cx| {
        set_look(Look::default(), cx);
        let now = SystemLook {
            contrast,
            text_size: Some(2.25),
            ..SystemLook::default()
        };
        told(now, cx);
    });
    resize(cx, window, smallest)?;
    picture(
        cx,
        window,
        &to.join(format!("contrast-{name}-smallest-225.png")),
    )
}

fn draw_each(cx: &mut HeadlessAppContext, window: AnyWindowHandle, name: &str, to: &Path) -> Made {
    for (system, contrast, is_dark, percent) in SYSTEMS {
        cx.update(|cx| {
            let look = Look {
                brightness: if is_dark {
                    Brightness::Dark
                } else {
                    Brightness::Light
                },
                size: InterfaceSize::new(percent),
                ..Look::default()
            };
            set_look(look, cx);
            let now = SystemLook {
                contrast,
                ..SystemLook::default()
            };
            told(now, cx);
        });
        picture(
            cx,
            window,
            &to.join(format!("contrast-{name}-{system}.png")),
        )?;
    }
    Ok(())
}
