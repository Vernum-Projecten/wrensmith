// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Counts the starts without a window, and helps after two of them. A version that cannot show a window
//! cannot offer a newer one there.

use wrensmith_process::Programs;
use wrensmith_project::Folders;
use wrensmith_project::settings::CHECK_FOR_UPDATES;
use wrensmith_update::{Help, Source, Starts};

use super::words::VERSION;
use crate::preferences::Before;
use crate::tools::Outside;

/// This start of the app, until its window shows.
pub(crate) struct ThisStart(Option<Starts>);

impl ThisStart {
    /// Counts it. Nothing is counted when the system does not say where the folders of the app are.
    pub(crate) fn begin(folders: Option<&Folders>) -> Self {
        let version = VERSION.parse().ok();
        let starts = folders.zip(version);
        Self(starts.map(|(folders, version)| Starts::begin(folders.data(), version)))
    }

    /// Asks the person with a message of the system when the last starts showed no window, and waits for the
    /// answer. Returns whether the app goes on. Call it before the app has an interface.
    pub(crate) fn goes_on(&self, folders: Option<&Folders>) -> bool {
        let needs_help = self.0.as_ref().filter(|starts| starts.need_help());
        let Some((starts, folders)) = needs_help.zip(folders) else {
            return true;
        };
        let Ok(mut outside) = Outside::usual(folders) else {
            return true;
        };
        // The app reads its own list later, and tells what an earlier run left behind.
        outside.setup.records = outside.setup.records.join("help");
        // The shell of the person can take long, and only programs of the system start here.
        outside.setup.asks_the_system = false;
        let Ok(programs) = Programs::open(outside.setup) else {
            return true;
        };
        let version = VERSION.parse().ok();
        let source = version.filter(|_| Before::read(folders).says(&CHECK_FOR_UPDATES));
        let source = source.map(|version| Source::of_wrensmith(&version));
        starts.help(source, &programs) == Help::Start
    }

    /// Says that a window shows, or that the app that runs already took over.
    pub(crate) fn opened(&self) {
        if let Some(starts) = &self.0 {
            starts.opened();
        }
    }
}
