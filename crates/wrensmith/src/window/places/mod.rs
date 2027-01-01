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

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::{
    App, AppContext, Global, Pixels, Size, Task, WeakEntity, WindowBounds, WindowOptions,
};
use wrensmith_project::window_place::{
    WindowFile, WindowFileError, WindowLimits, WindowMode, WindowOwner, WindowPlace, WindowPlaces,
};
use wrensmith_project::{Folders, ProjectRoot};

use crate::saving::Inbox;
use crate::tasks::LastWork;
use crate::theme::title_bar_height;

pub(crate) use remembered::Remembered;

/// Which window of the app it is.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) enum Which {
    /// The start screen.
    Main,
    About,
    Settings,
    Project(ProjectRoot),
}

impl Which {
    fn owner(&self) -> WindowOwner<'_> {
        match self {
            Self::Main => WindowOwner::App,
            Self::About => WindowOwner::About,
            Self::Settings => WindowOwner::Settings,
            Self::Project(root) => WindowOwner::Project(root),
        }
    }

    /// Says for the log which one it is, without the name of a project.
    fn kind(&self) -> &'static str {
        match self {
            Self::Main => "start screen",
            Self::About => "about",
            Self::Settings => "settings",
            Self::Project(_) => "project",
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
            let mut newest: Vec<(Which, WindowPlace)> = Vec::new();
            for (which, place) in wanted {
                newest.retain(|(earlier, _)| *earlier != which);
                newest.push((which, place));
            }
            for (which, place) in newest {
                // NOTE: no specification governs this: our own design. A window that opens
                // somewhere else next time is no reason to disturb a person.
                if self.file.save(which.owner(), &place).is_err() {
                    tracing::warn!(which = which.kind(), "the place of a window was not saved");
                }
            }
        });
    }
}

struct Places {
    file: Arc<File>,
    /// What the file said at the start.
    before: WindowPlaces,
    /// What changed since then.
    known: HashMap<Which, WindowPlace>,
    open: Vec<WeakEntity<Remembered>>,
}

impl Global for Places {}

/// Lets windows open where they were. Call it before the first window opens.
pub(crate) fn connect(before: Before, cx: &mut App) {
    let known = before.read.unwrap_or_else(|_| {
        tracing::warn!("the places of the windows cannot be used");
        WindowPlaces::default()
    });
    cx.set_global(Places {
        file: before.file,
        before: known,
        known: HashMap::new(),
        open: Vec::new(),
    });
}

/// Returns the last place of a window on the screens that are there now.
///
/// A project that never had a window gets the place of the start screen.
fn known(which: &Which, smallest: Size<Pixels>, cx: &App) -> Option<WindowPlace> {
    let places = cx.try_global::<Places>()?;
    let of = |which: &Which| {
        let now = places.known.get(which);
        now.or_else(|| places.before.get(which.owner()))
    };
    let place = match which {
        Which::Project(_) => of(which).or_else(|| of(&Which::Main)),
        Which::Main | Which::About | Which::Settings => of(which),
    }?;
    let limits = WindowLimits {
        title_bar_height: title_bar_height(cx).into(),
        smallest_width: smallest.width.into(),
        smallest_height: smallest.height.into(),
    };
    place.fit(&screens::all(cx), limits)
}

/// Whether the window opens where it was.
pub(crate) fn is_known(which: &Which, options: &WindowOptions, cx: &App) -> bool {
    known(which, options.window_min_size.unwrap_or_default(), cx).is_some()
}

/// Opens the window where it was, or as the options say when that is not known.
pub(crate) fn restore(which: &Which, options: WindowOptions, cx: &App) -> WindowOptions {
    let smallest = options.window_min_size.unwrap_or_default();
    let Some(place) = known(which, smallest, cx) else {
        return options;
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

/// Notes that the app itself gave a window another size, which is no choice of the person.
pub(crate) fn grew(which: &Which, size: Size<Pixels>, cx: &mut App) {
    let open = cx.try_global::<Places>().map(|places| places.open.clone());
    for window in open.iter().flatten().filter_map(WeakEntity::upgrade) {
        window.update(cx, |window, _| window.grew(which, size));
    }
}

/// Saves a place in the background.
fn save(which: Which, place: WindowPlace, cx: &mut App) -> Option<Task<()>> {
    if !cx.has_global::<Places>() {
        return None;
    }
    let this = cx.global_mut::<Places>();
    this.known.insert(which.clone(), place.clone());
    this.file.wanted.add((which, place));
    let file = Arc::clone(&this.file);
    Some(cx.background_spawn(async move { file.work() }))
}

/// Returns what saves every place that did not settle yet, for the end of the app.
pub(crate) fn save_the_rest(cx: &mut App) -> Option<LastWork> {
    let open = cx.try_global::<Places>()?.open.clone();
    for window in open.iter().filter_map(WeakEntity::upgrade) {
        window.update(cx, |window, cx| window.save_now(cx));
    }
    let file = Arc::clone(&cx.global::<Places>().file);
    // It also waits for a job that is busy.
    Some(Box::new(move || file.work()))
}
