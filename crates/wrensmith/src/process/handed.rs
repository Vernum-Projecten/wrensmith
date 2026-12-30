// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Folders that macOS hands to the app, from the Finder, the Dock or `open`.
//!
//! macOS starts no second process for them. The first ones can come before the app has a window,
//! so they wait here until the start is done.

use std::path::PathBuf;

use async_channel::{Receiver, Sender};
use gpui_kit::{App, Application};
use url::Url;

use super::end::is_quitting;
use super::{asked, later};
use crate::tasks;

/// Hears what macOS hands over. The other systems start the app once more.
pub(super) fn hear(application: &Application, sender: Sender<Vec<String>>) {
    application.on_open_urls(move |urls| {
        if sender.try_send(urls).is_err() {
            // It is full or the app ends. The person sees that nothing opens, and can try again.
            tracing::warn!("the app did not take what macOS handed over");
        }
    });
}

/// Opens it, one after the other, on the interface thread.
pub(super) fn listen(handed: Receiver<Vec<String>>, cx: &mut App) {
    let task = cx.spawn(async move |cx| {
        while let Ok(urls) = handed.recv().await {
            if cx.update(|cx| is_quitting(cx)) {
                // Nothing may begin in it any more. The person sees that nothing opens.
                tracing::warn!("macOS handed something over while the app ends");
                return;
            }
            let folders: Vec<_> = urls.iter().filter_map(|url| folder(url)).collect();
            if !folders.is_empty() {
                let request = asked::request(folders.into_iter());
                cx.update(|cx| later::open(&request, cx));
            }
        }
    });
    tasks::keep(task, cx);
}

/// Returns the path of a file URL. Another program can send any text, and the rest is nothing.
fn folder(url: &str) -> Option<PathBuf> {
    let url = Url::parse(url).ok()?;
    let is_file = url.scheme() == "file";
    is_file.then(|| url.to_file_path().ok()).flatten()
}

#[cfg(all(test, unix))]
mod tests {
    use std::path::PathBuf;

    use super::folder;

    #[test]
    fn only_a_file_of_this_computer_has_a_folder() {
        for (url, path) in [
            ("file:///Users/ann/My%20game/", Some("/Users/ann/My game/")),
            ("file:///Users/ann/caf%C3%A9", Some("/Users/ann/café")),
            ("file://localhost/games", Some("/games")),
            ("file://elsewhere/games", None),
            ("https://example.org/games", None),
            ("wrensmith:///games", None),
            ("/games", None),
            ("", None),
        ] {
            assert_eq!(folder(url), path.map(PathBuf::from), "{url}");
        }
    }
}
