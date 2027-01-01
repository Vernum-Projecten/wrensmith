// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Counts the starts without a window, and helps after two of them. A version that cannot show a window
//! cannot offer a newer one there.

use wrensmith_process::Programs;
use wrensmith_project::Folders;
use wrensmith_project::settings::{CHECK_FOR_UPDATES, TEST_VERSIONS};
use wrensmith_update::{Help, Source, Starts};

use super::words::VERSION;
use crate::preferences::Before;
use crate::tools::Outside;

/// This start of the app, until its window shows. A start that is not the only one is not counted.
#[derive(Default)]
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
        starts.help(source(folders), &programs) == Help::Start
    }

    #[cfg(test)]
    pub(crate) fn goes_on_without_help(&self) -> bool {
        self.0.as_ref().is_some_and(|starts| !starts.need_help())
    }

    /// Says that a window shows.
    pub(crate) fn opened(&self) {
        if let Some(starts) = &self.0 {
            starts.opened();
        }
    }
}

/// Returns where to ask for the newest version, or nothing when the person turned that off.
fn source(folders: &Folders) -> Option<Source> {
    let settings = Before::read(folders);
    settings
        .says(&CHECK_FOR_UPDATES)
        .then(|| Source::of_wrensmith(settings.says(&TEST_VERSIONS)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::tests::folders;

    #[test]
    fn the_help_asks_the_internet_only_when_the_person_lets_it() {
        let around = tempfile::tempdir().unwrap();
        let folders = folders(around.path());
        assert!(source(&folders).is_some());
        let settings = folders.settings();
        std::fs::create_dir_all(settings).unwrap();
        std::fs::write(settings.join("settings.toml"), "updates.check = false\n").unwrap();
        assert!(source(&folders).is_none());
    }
}
