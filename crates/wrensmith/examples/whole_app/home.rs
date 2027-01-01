// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A home folder for the app that is gone after the checks.
//!
//! One file stays outside it on macOS: `~/Library/Preferences/whole_app.plist`. macOS itself
//! writes it for every program with a window, through a service that knows the real home folder
//! of the user and does not look at `HOME`.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Instant;

use crate::{APP, LIMIT, STEP};

pub(crate) struct Home(tempfile::TempDir);

impl Home {
    pub(crate) fn new() -> Result<Self, Box<dyn Error>> {
        Ok(Self(tempfile::tempdir()?))
    }

    pub(crate) fn folder(&self) -> &Path {
        self.0.path()
    }

    /// Prepares a process of the app that has all its files in this folder.
    pub(crate) fn app(&self) -> Command {
        self.app_as("run")
    }

    /// Prepares a process of this program that plays a part in a check.
    pub(crate) fn app_as(&self, part: &str) -> Command {
        let program = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("whole_app"));
        let mut app = Command::new(program);
        app.env(APP, part);
        for name in ["HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA"] {
            app.env(name, self.0.path());
        }
        for name in [
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "XDG_STATE_HOME",
            "XDG_CACHE_HOME",
            "XDG_RUNTIME_DIR",
        ] {
            app.env_remove(name);
        }
        // Wayland looks for its socket in one of the folders that are gone now.
        if let (Some(folder), Some(screen)) = (
            std::env::var_os("XDG_RUNTIME_DIR"),
            std::env::var_os("WAYLAND_DISPLAY"),
        ) {
            app.env("WAYLAND_DISPLAY", Path::new(&folder).join(screen));
        }
        app
    }

    /// Returns the files with a certain end, in every folder of the app.
    fn files(&self, end: &str) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut folders = vec![self.0.path().to_owned()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                let path = entry.path();
                if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                    folders.push(path);
                } else if path.to_string_lossy().ends_with(end) {
                    found.push(path);
                }
            }
        }
        found
    }

    /// Counts the lines of the logs with a text.
    pub(crate) fn logged(&self, text: &str) -> usize {
        let read = |path: PathBuf| fs::read_to_string(path).unwrap_or_default();
        let logs = self.files(".log").into_iter().map(read);
        logs.map(|log| log.matches(text).count()).sum()
    }

    /// Returns the numbers that stand behind a text in the logs.
    pub(crate) fn numbers(&self, text: &str) -> Vec<u64> {
        let read = |path: PathBuf| fs::read_to_string(path).unwrap_or_default();
        let logs: String = self.files(".log").into_iter().map(read).collect();
        let number = |rest: &str| {
            let digits = rest.chars().take_while(char::is_ascii_digit);
            digits.collect::<String>().parse().ok()
        };
        logs.split(text).skip(1).filter_map(number).collect()
    }

    /// Waits until the logs have a text so many times.
    pub(crate) fn until_logged(&self, text: &str, times: usize) -> Result<(), Box<dyn Error>> {
        let start = Instant::now();
        while start.elapsed() < LIMIT {
            if self.logged(text) >= times {
                return Ok(());
            }
            thread::sleep(STEP);
        }
        Err(format!("no log says after {LIMIT:?}: {text}").into())
    }

    /// Waits until the app says that its window showed. Otherwise a later start asks whether it needs help.
    pub(crate) fn until_no_start_counts(&self) -> Result<(), Box<dyn Error>> {
        let start = Instant::now();
        while start.elapsed() < LIMIT {
            let mut counts = self.files("starts.json").into_iter();
            let is_none = |file| {
                let count = fs::read_to_string(file).unwrap_or_default();
                count.contains("\"without_a_window\":0")
            };
            if counts.any(is_none) {
                return Ok(());
            }
            thread::sleep(STEP);
        }
        Err("a start with a window counts as one without".into())
    }

    /// Counts the runs that did not come to their end.
    pub(crate) fn unfinished_runs(&self) -> usize {
        self.files(".running").len()
    }
}
