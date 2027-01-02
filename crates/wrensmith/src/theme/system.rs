// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the system asks for, as far as GPUI does not know it: contrast, text size and motion.
//!
//! Only the real app listens, with [`follow`]. A test and a picture have to look the same on every computer.

use gpui_kit::base::{
    ReduceMotionPreference, apply_system_reduce_motion, set_reduce_motion_preference,
};
use gpui_kit::{App, Global};
use wrensmith_desktop::look::{self, Following, Motion, SystemLook};

use super::told;

/// Is there while the app listens.
struct Listening {
    /// Nothing once the app ends.
    following: Option<Following>,
    motion: Option<Motion>,
    /// Whether the log says last that the app moves less.
    logged: Option<bool>,
}

impl Global for Listening {}

/// Follows the system from now on.
pub(crate) fn follow(cx: &mut App) {
    let (sender, changes) = async_channel::unbounded();
    let following = look::follow(move |look| {
        // NOTE: async-channel; it only fails when the app ends.
        let _ended = sender.try_send(look);
    });
    let following = following
        .inspect_err(|error| tracing::warn!(%error, "no change of the system is heard"))
        .ok();
    hold(following, cx);
    ask_again(cx);
    cx.spawn(async move |cx| {
        while let Ok(look) = changes.recv().await {
            cx.update(|cx| take(look, cx));
        }
    })
    .detach();
}

/// Keeps the listener until the app ends.
fn hold(following: Option<Following>, cx: &mut App) {
    cx.set_global(Listening {
        following,
        motion: None,
        logged: None,
    });
    // NOTE: gpui_platform_windows 0.3.0, `Drop for WindowsPlatform`: it ends COM before the globals go, and an
    // object of Windows has to be given back before that.
    cx.on_app_quit(|cx| {
        let _given_back = cx.global_mut::<Listening>().following.take();
        async {}
    })
    .detach();
}

/// Asks the system once more, because not every change is told.
pub(super) fn ask_again(cx: &mut App) {
    if !cx.has_global::<Listening>() {
        return;
    }
    if let Some(look) = look::at_once() {
        take(look, cx);
    }
    // GPUI Kit hears this by itself on Linux only.
    apply_system_reduce_motion(cx);
    log_motion(cx);
}

/// Says in the log whether the app moves less, when that is new. The check of the whole app reads it.
fn log_motion(cx: &mut App) {
    let less = cx.reduce_motion();
    let listening = cx.global_mut::<Listening>();
    if listening.logged.replace(less) != Some(less) {
        tracing::info!(less, "motion as the system asks");
    }
}

fn take(look: SystemLook, cx: &mut App) {
    let listening = cx.global_mut::<Listening>();
    if listening.motion != look.motion {
        listening.motion = look.motion;
        let preference = match look.motion {
            Some(Motion::Reduced) => ReduceMotionPreference::Reduce,
            Some(Motion::Usual) => ReduceMotionPreference::Allow,
            None => ReduceMotionPreference::System,
        };
        set_reduce_motion_preference(preference, cx);
        log_motion(cx);
    }
    told(look, cx);
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;

    /// NOTE: gpui-base 1.2.0, `apply_system_reduce_motion`: it asks macOS and Windows itself, and never in a test.
    #[gpui_kit::test]
    fn the_app_moves_as_the_system_asks(cx: &mut TestAppContext) {
        cx.update(crate::start);
        cx.update(|cx| hold(None, cx));
        let says = |motion, cx: &mut TestAppContext| {
            let look = SystemLook {
                motion: Some(motion),
                ..SystemLook::default()
            };
            cx.update(|cx| {
                take(look, cx);
                cx.reduce_motion()
            })
        };
        assert!(says(Motion::Reduced, cx));
        assert!(!says(Motion::Usual, cx));
    }

    /// Windows ends the app in the middle when an object of it is given back after COM.
    #[gpui_kit::test]
    fn the_listener_is_given_back_before_the_app_is_gone(cx: &mut TestAppContext) {
        cx.update(crate::start);
        // It tells the app nothing, because the desktop of Linux answers in a thread that a test does not allow.
        let following = look::follow(|_look| {}).expect("a listener");
        cx.update(|cx| hold(Some(following), cx));
        let listens =
            |cx: &mut TestAppContext| cx.update(|cx| cx.global::<Listening>().following.is_some());
        assert!(listens(cx), "nothing listens");
        // GPUI lets go of the platform, and that one of COM, only after this.
        cx.update(App::shutdown);
        assert!(!listens(cx), "the listener is still there");
    }
}
