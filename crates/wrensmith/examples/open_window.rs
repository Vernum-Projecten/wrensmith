// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Opens the real main window and the About window, waits until both have drawn, changes the
//! language and the look, checks the fonts, and closes the About window.
//!
//! CI runs this on Windows, macOS and Linux. It fails when a step takes longer than thirty
//! seconds, or when closing the About window ends the app.

use std::cell::Cell;
use std::process;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::ActiveTheme;
use gpui_kit::{
    AnyWindowHandle, App, AsyncApp, Font, FontWeight, GlyphId, application, assets::Assets, font,
};
use wrensmith::theme::{Brightness, Contrast, InterfaceSize, Look, set_look};
use wrensmith::{About, CloseWindow, MainWindow};

const LIMIT: Duration = Duration::from_secs(30);
const STEP: Duration = Duration::from_millis(50);
const FRAMES: u32 = 3;

/// A few letters of each writing that the app has to show.
const WRITINGS: [&str; 9] = [
    "Wrensmith",
    "Αποθηκεύτηκε",
    "Сохранено",
    "场景已保存",
    "保存しました",
    "저장되었습니다",
    "تم حفظ المشهد",
    "הסצנה נשמרה",
    "🐦🔨",
];

fn main() {
    application().with_assets(Assets).run(|cx| {
        wrensmith::start(cx);
        // Quitting would end the process with success on macOS, whatever was drawn.
        cx.on_app_quit(|_| {
            process::exit(2);
            #[expect(unreachable_code, reason = "GPUI wants a future here")]
            async {}
        })
        .detach();
        MainWindow::open(cx).detach();
        cx.spawn(async move |cx| {
            process::exit(i32::from(!both_windows_work(cx).await));
        })
        .detach();
    });
}

async fn both_windows_work(cx: &mut AsyncApp) -> bool {
    if !until(cx, |cx| cx.windows().len() == 1).await {
        return false;
    }
    let Some(main) = cx.update(|cx| cx.windows().first().copied()) else {
        return false;
    };
    if !draws(cx, main).await {
        return false;
    }
    cx.update(|cx| cx.dispatch_action(&About));
    if !until(cx, |cx| cx.windows().len() == 2).await {
        return false;
    }
    let about = cx.update(|cx| cx.windows().into_iter().find(|window| *window != main));
    let Some(about) = about else {
        return false;
    };
    if !draws(cx, about).await {
        return false;
    }
    // A release has no test language, and changes to the one it has.
    let language = if cfg!(debug_assertions) {
        "en-XA"
    } else {
        "en"
    };
    let changed = cx.update(|cx| wrensmith::set_language(language, cx));
    if changed.is_err() || !draws(cx, main).await || !draws(cx, about).await {
        return false;
    }
    if !cx.update(|cx| fonts_are_there(cx)) || !every_writing_is_readable(cx, main) {
        return false;
    }
    // The system itself draws the title bars, so this needs a real window.
    for (brightness, contrast, percent) in [
        (Brightness::Dark, Contrast::Normal, 200),
        (Brightness::Light, Contrast::Strong, 75),
        (Brightness::System, Contrast::Normal, 100),
    ] {
        let size = InterfaceSize::new(percent);
        let look = Look {
            brightness,
            contrast,
            size,
        };
        cx.update(|cx| set_look(look, cx));
        if !draws(cx, main).await || !draws(cx, about).await {
            return false;
        }
        let wrong = cx.update(|cx| match brightness {
            Brightness::System => false,
            Brightness::Light => cx.theme().is_dark(),
            Brightness::Dark => !cx.theme().is_dark(),
        });
        if wrong {
            return false;
        }
    }
    let asked = about.update(cx, |_, window, cx| {
        window.dispatch_action(Box::new(CloseWindow), cx);
    });
    asked.is_ok() && until(cx, |cx| cx.windows() == [main]).await && draws(cx, main).await
}

/// Says whether the system took the fonts of the app, with each weight and style.
fn fonts_are_there(cx: &App) -> bool {
    let fonts = cx.text_system();
    // What is not there becomes the same font as a name that nobody uses.
    let missing = fonts.resolve_font(&font("a font that is not installed"));
    let theme = cx.theme();
    let interface = font(theme.font_family.clone());
    let code = font(theme.mono_font_family.clone());
    let named = [&interface, &code];
    if named.iter().any(|font| fonts.resolve_font(font) == missing) {
        return false;
    }
    // A system that loses a weight draws its text in the normal one, without a message.
    let families = [
        [
            interface.clone(),
            interface.clone().italic(),
            with_weight(&interface, FontWeight::MEDIUM),
            with_weight(&interface, FontWeight::SEMIBOLD),
        ],
        [
            code.clone(),
            code.clone().italic(),
            code.clone().bold(),
            code.bold().italic(),
        ],
    ];
    families.iter().all(|family| {
        let (mut ids, mut shapes) = (Vec::new(), Vec::new());
        family.iter().all(|font| {
            let id = fonts.resolve_font(font);
            if cfg!(target_os = "linux") {
                // GPUI knows only the width of a letter there, which is the same in all of a
                // code font. It gives each file one id.
                let is_new = !ids.contains(&id);
                ids.push(id);
                return is_new;
            }
            let shape = fonts.typographic_bounds(id, theme.font_size * 100., 'm');
            shape.is_ok_and(|shape| {
                let is_new = !shapes.contains(&shape);
                shapes.push(shape);
                is_new
            })
        })
    })
}

fn with_weight(font: &Font, weight: FontWeight) -> Font {
    Font {
        weight,
        ..font.clone()
    }
}

/// Says whether each writing has its letters, in the font of the interface and of code.
///
/// A letter without a font is the first glyph on Windows and Linux. macOS has a font for
/// every letter, so there this proves only that the text can be drawn.
fn every_writing_is_readable(cx: &mut AsyncApp, window: AnyWindowHandle) -> bool {
    let checked = window.update(cx, |_, window, cx| {
        let theme = cx.theme();
        let names = [theme.font_family.clone(), theme.mono_font_family.clone()];
        let size = theme.font_size;
        let mut style = window.text_style();
        names.into_iter().all(|name| {
            style.font_family = name;
            WRITINGS.into_iter().all(|text| {
                let run = style.to_run(text.len());
                let line = window.text_system().layout_line(text, size, &[run], None);
                let mut glyphs = line.runs.iter().flat_map(|run| &run.glyphs);
                !line.runs.is_empty() && glyphs.all(|glyph| glyph.id != GlyphId(0))
            })
        })
    });
    checked.unwrap_or(false)
}

/// Waits until a window has drawn a few more frames.
async fn draws(cx: &mut AsyncApp, window: AnyWindowHandle) -> bool {
    let count = Rc::new(Cell::new(0));
    until(cx, |cx| {
        let next = Rc::clone(&count);
        let asked = window.update(cx, |_, window, _| {
            window.on_next_frame(move |_, _| next.set(next.get() + 1));
        });
        asked.is_ok() && count.get() >= FRAMES
    })
    .await
}

async fn until(cx: &mut AsyncApp, mut done: impl FnMut(&mut App) -> bool) -> bool {
    let mut waited = Duration::ZERO;
    while waited < LIMIT {
        if cx.update(&mut done) {
            return true;
        }
        cx.background_executor().timer(STEP).await;
        waited += STEP;
    }
    false
}
