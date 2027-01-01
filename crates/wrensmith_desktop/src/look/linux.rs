// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::thread;

use ashpd::desktop::settings::{self, ReducedMotion, Setting, Settings};
use async_channel::{Receiver, Sender};
use futures_lite::future::{block_on, or};
use futures_lite::{Stream, StreamExt as _};

use super::{Contrast, Motion, SystemLook};

/// Ends the thread that listens when it is dropped.
pub(super) type Held = Sender<()>;

const GNOME: &str = "org.gnome.desktop.interface";
const GNOME_ACCESSIBILITY: &str = "org.gnome.desktop.a11y.interface";

/// The desktop answers over D-Bus, and that can take a moment.
pub(super) fn at_once() -> Option<SystemLook> {
    None
}

/// Listens in a thread of its own, so a desktop that does not answer holds up nothing.
pub(super) fn follow(tell: impl Fn(SystemLook) + Send + Sync + 'static) -> io::Result<Held> {
    let (held, dropped) = async_channel::bounded::<()>(1);
    thread::Builder::new()
        .name("look of the desktop".into())
        .spawn(move || {
            if let Err(error) = block_on(or(listen(&tell), until_dropped(&dropped))) {
                tracing::debug!(%error, "the desktop does not say how it looks");
                // That is an answer too.
                tell(SystemLook::default());
            }
        })?;
    Ok(held)
}

async fn until_dropped(dropped: &Receiver<()>) -> ashpd::Result<()> {
    // Nobody sends anything, so this waits until the other end is gone.
    let _gone = dropped.recv().await;
    Ok(())
}

async fn listen(tell: &impl Fn(SystemLook)) -> ashpd::Result<()> {
    let desktop = Settings::new().await?;
    // It listens before it asks, so no change is lost between the two.
    let changes = desktop.receive_setting_changed().await?;
    tell_each(&desktop, changes, tell).await;
    Ok(())
}

async fn tell_each(
    desktop: &Settings,
    changes: impl Stream<Item = Setting>,
    tell: &impl Fn(SystemLook),
) {
    let mut changes = std::pin::pin!(changes);
    let mut last = look(desktop).await;
    tell(last);
    while let Some(change) = changes.next().await {
        if !is_ours(change.namespace(), change.key()) {
            continue;
        }
        let now = look(desktop).await;
        if now != last {
            last = now;
            tell(now);
        }
    }
}

fn is_ours(namespace: &str, key: &str) -> bool {
    matches!(
        (namespace, key),
        (
            settings::APPEARANCE_NAMESPACE,
            "contrast" | "reduced-motion"
        ) | (GNOME_ACCESSIBILITY, "high-contrast")
            | (GNOME, "enable-animations")
    )
}

/// Asks the values that every desktop can have, and then those of GNOME that older portals pass on.
///
/// <https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Settings.html>
async fn look(desktop: &Settings) -> SystemLook {
    let contrast = match desktop.contrast().await {
        Ok(settings::Contrast::High) => Some(true),
        Ok(settings::Contrast::NoPreference) => Some(false),
        Err(_) => desktop
            .read::<bool>(GNOME_ACCESSIBILITY, "high-contrast")
            .await
            .ok(),
    };
    let motion = match desktop.reduced_motion().await {
        // GPUI Kit asks for this one by itself.
        Ok(ReducedMotion::NoPreference | ReducedMotion::ReducedMotion) => None,
        Err(_) => desktop.read::<bool>(GNOME, "enable-animations").await.ok(),
    };
    SystemLook {
        contrast: match contrast {
            Some(true) => Contrast::Strong,
            Some(false) => Contrast::Normal,
            None => Contrast::Unknown,
        },
        brightness: None,
        text_size: None,
        motion: motion.map(|moves| {
            if moves {
                Motion::Usual
            } else {
                Motion::Reduced
            }
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changes_of_the_look_are_read() {
        for (namespace, key, expected) in [
            ("org.freedesktop.appearance", "contrast", true),
            ("org.freedesktop.appearance", "color-scheme", false),
            ("org.gnome.desktop.a11y.interface", "high-contrast", true),
            ("org.gnome.desktop.interface", "enable-animations", true),
            ("org.gnome.desktop.interface", "clock-format", false),
        ] {
            assert_eq!(is_ours(namespace, key), expected, "{namespace} {key}");
        }
    }

    /// It has to end at once, whether the desktop answers or not.
    #[test]
    fn the_thread_ends_when_nobody_listens() {
        let (ended, end) = std::sync::mpsc::channel::<()>();
        let held = follow(move |_look| {
            let _still_there = &ended;
        });
        drop(held.expect("a thread"));
        let gone = end.recv_timeout(std::time::Duration::from_mins(1));
        assert_eq!(gone, Err(std::sync::mpsc::RecvTimeoutError::Disconnected));
    }
}
