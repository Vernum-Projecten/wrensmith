// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a start of the app was asked to open.
//!
//! This is the one place where the paths of the first start and of later ones arrive.

use std::path::PathBuf;

use gpui_kit::App;
use wrensmith_desktop::start::{Request, Wish};

use crate::home::{self, Page};
use crate::{opening, projects};

/// GPUI gives this to an item of the jump list, with the number of the item behind it.
const FROM_THE_JUMP_LIST: &str = "--dock-action";

/// Makes the request of this process from its arguments.
pub(super) fn request(arguments: impl Iterator<Item = PathBuf>) -> Request {
    let arguments: Vec<_> = arguments.collect();
    if let Some(wish) = wish(&arguments) {
        return Request::begin_with(wish);
    }
    // NOTE: no specification governs this: our own design. Without paths the app still comes
    // to the front, which is the rest of what a start asks for.
    Request::open(arguments).unwrap_or_default()
}

fn wish(arguments: &[PathBuf]) -> Option<Wish> {
    let (option, rest) = arguments.split_first()?;
    if option.as_os_str() != FROM_THE_JUMP_LIST {
        return None;
    }
    // An item that this version does not have brings the app to the front. Its words are no paths.
    let number = match rest {
        [number] => number.to_str().and_then(|number| number.parse().ok()),
        _ => None,
    };
    let wish = number.and_then(|number: usize| projects::WISHES.get(number));
    Some(wish.copied().unwrap_or(Wish::Unknown))
}

/// Opens what a start asked for. A path that is no project says so in the window.
pub(super) fn open(request: &Request, cx: &mut App) {
    if let Some(wish) = request.wish() {
        begin(wish, cx);
    }
    let paths: Vec<_> = request.paths().map(ToOwned::to_owned).collect();
    if paths.is_empty() {
        return;
    }
    // The number only: a path can hold the name of a project or a person.
    tracing::info!(count = paths.len(), "a start asked to open something");
    opening::open_known(paths, cx);
}

fn begin(wish: Wish, cx: &mut App) {
    tracing::info!(?wish, "a start asked to begin with something");
    match wish {
        Wish::NewProject => home::show(Page::New, cx),
        // The dialog of the system belongs to a window, and the first start has none yet.
        Wish::OpenProject if cx.windows().is_empty() => {
            home::show_then(Page::Projects, opening::choose_folder, cx);
        }
        Wish::OpenProject => opening::choose_folder(cx),
        _ => {}
    }
}
