// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where each window was, so that it opens there again.
//!
//! The file is read once at the start. A window that moved is measured when it stands still,
//! and its place is saved in the background. The end of the app and closing the window save a
//! place that did not settle yet.

mod remembered;
mod screens;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::sync::Arc;

use gpui_kit::{
    App, AppContext, Bounds, Global, Pixels, Size, Task, WeakEntity, WindowBounds, WindowOptions,
};
use wrensmith_project::Folders;
use wrensmith_project::window_place::{
    Screen, WindowFile, WindowFileError, WindowLimits, WindowMode, WindowOwner, WindowPlace,
    WindowPlaces,
};

use crate::saving::Inbox;
use crate::theme::title_bar_height;

pub(crate) use remembered::Remembered;

/// Which window of the app it is.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Which {
    // TODO(#88): a window with a project has the place of that project.
    Main,
    About,
}

impl Which {
    const ALL: [Self; 2] = [Self::Main, Self::About];

    fn owner(self) -> WindowOwner<'static> {
        match self {
            Self::Main => WindowOwner::App,
            Self::About => WindowOwner::About,
        }
    }
}

/// The file, and what it said before the first window opened.
pub(crate) struct Before {
    file: Arc<File>,
    read: Result<WindowPlaces, WindowFileError>,
}

struct File {
    file: WindowFile,
    wanted: Inbox<(Which, WindowPlace)>,
}

impl Before {
    /// Reads the file. Only the start may call it, because it waits for the disk.
    pub(crate) fn read(folders: &Folders) -> Self {
        let file = WindowFile::new(folders);
        let read = file.read();
        let file = Arc::new(File {
            file,
            wanted: Inbox::new(),
        });
        Self { file, read }
    }

    /// Whether the places cannot be read or changed, so that windows forget where they were.
    pub(crate) fn are_lost(&self) -> bool {
        match &self.read {
            // The next change puts a broken file aside and starts a new one.
            Ok(_) | Err(WindowFileError::Broken { .. }) => false,
            Err(_) => true,
        }
    }
}

impl File {
    /// Saves the places that wait.
    fn work(&self) {
        self.wanted.empty(|wanted| {
            let newest: BTreeMap<_, _> = wanted.into_iter().collect();
            for (which, place) in newest {
                // NOTE: no specification governs this: our own design. A window that opens
                // somewhere else next time is no reason to disturb a person.
                if self.file.save(which.owner(), &place).is_err() {
                    tracing::warn!(?which, "the place of a window was not saved");
                }
            }
        });
    }
}

struct Places {
    file: Arc<File>,
    known: BTreeMap<Which, WindowPlace>,
    open: Vec<WeakEntity<Remembered>>,
}

impl Global for Places {}

/// Lets windows open where they were. Call it before the first window opens.
pub(crate) fn connect(before: Before, cx: &mut App) {
    let known = if let Ok(places) = &before.read {
        let owned = |which: Which| Some((which, places.get(which.owner())?.clone()));
        Which::ALL.into_iter().filter_map(owned).collect()
    } else {
        tracing::warn!("the places of the windows cannot be used");
        BTreeMap::new()
    };
    cx.set_global(Places {
        file: before.file,
        known,
        open: Vec::new(),
    });
}

/// Returns the last place of a window on the screens that are there now.
fn known(which: Which, smallest: Size<Pixels>, cx: &App) -> Option<WindowPlace> {
    let place = cx.try_global::<Places>()?.known.get(&which)?;
    let limits = WindowLimits {
        title_bar_height: title_bar_height(cx).into(),
        smallest_width: smallest.width.into(),
        smallest_height: smallest.height.into(),
    };
    place.fit(&screens::all(cx), limits)
}

/// Opens the window where it was. When that is not known, it opens in the middle of the main
/// screen as the options say, and no larger than there is room.
pub(crate) fn restore(which: Which, options: WindowOptions, cx: &App) -> WindowOptions {
    let smallest = options.window_min_size.unwrap_or_default();
    let Some(place) = known(which, smallest, cx) else {
        return WindowOptions {
            window_bounds: options
                .window_bounds
                .map(|wanted| in_the_middle(wanted, screens::all(cx).first())),
            ..options
        };
    };
    let bounds = screens::bounds(&place.bounds);
    WindowOptions {
        window_bounds: Some(match place.mode {
            WindowMode::Normal => WindowBounds::Windowed(bounds),
            WindowMode::Maximized => WindowBounds::Maximized(bounds),
            WindowMode::FullScreen => WindowBounds::Fullscreen(bounds),
        }),
        display_id: screens::display(&place, cx),
        ..options
    }
}

/// A window that is larger than the screen can have its title bar out of reach.
fn in_the_middle(wanted: WindowBounds, screen: Option<&Screen>) -> WindowBounds {
    let (WindowBounds::Windowed(bounds), Some(screen)) = (wanted, screen) else {
        return wanted;
    };
    let room = screens::bounds(&screen.usable);
    let size = bounds.size.min(&room.size);
    WindowBounds::Windowed(Bounds::centered_at(room.center(), size))
}

/// Saves a place in the background.
fn save(which: Which, place: WindowPlace, cx: &mut App) -> Option<Task<()>> {
    if !cx.has_global::<Places>() {
        return None;
    }
    let this = cx.global_mut::<Places>();
    this.known.insert(which, place.clone());
    this.file.wanted.add((which, place));
    let file = Arc::clone(&this.file);
    Some(cx.background_spawn(async move { file.work() }))
}

/// Saves every place that did not settle yet. The end of the app waits for the task.
pub(crate) fn save_the_rest(cx: &mut App) -> Option<Task<()>> {
    let open = cx.try_global::<Places>()?.open.clone();
    for window in open.iter().filter_map(WeakEntity::upgrade) {
        window.update(cx, |window, cx| window.save_now(cx));
    }
    let file = Arc::clone(&cx.global::<Places>().file);
    // It also waits for a job that is busy.
    Some(cx.background_spawn(async move { file.work() }))
}
