// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tells something when the app has no window to tell it in.
//!
//! macOS and Windows have a message box of their own, which needs nothing of GPUI. Linux has
//! none that every desktop shares, so there it is a notification.

use gpui_kit::AsyncApp;

/// Shows a title and a text, and waits until the person has seen it where the system can tell.
#[cfg(target_os = "macos")]
#[expect(clippy::unused_async, reason = "Linux has to wait")]
pub(super) async fn show(title: &str, text: &str, _: &AsyncApp) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSAlert, NSAlertStyle};
    use objc2_foundation::NSString;

    // GPUI runs its tasks on the main thread.
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    let alert = NSAlert::new(main);
    alert.setAlertStyle(NSAlertStyle::Critical);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(text));
    alert.runModal();
}

/// Shows a title and a text, and waits until the person has seen it where the system can tell.
#[cfg(windows)]
#[expect(clippy::unused_async, reason = "Linux has to wait")]
pub(super) async fn show(title: &str, text: &str, _: &AsyncApp) {
    use winsafe::{HWND, co, prelude::Handle as _};

    // NOTE: Microsoft, MessageBoxW; it only fails when there is no desktop to show it on, and
    // then the log has to be enough.
    match HWND::NULL.MessageBox(text, title, co::MB::ICONERROR | co::MB::SETFOREGROUND) {
        Ok(_) | Err(_) => {}
    }
}

/// Shows a title and a text, and waits until the person has seen it where the system can tell.
#[cfg(not(any(target_os = "macos", windows)))]
pub(super) async fn show(title: &str, text: &str, cx: &AsyncApp) {
    use std::time::Duration;

    use gpui_kit::SystemNotification;

    /// GPUI does not tell when it passed the notification on.
    const PASSED_ON: Duration = Duration::from_secs(2);

    let notification = SystemNotification {
        tag: "cannot-start".into(),
        title: title.to_owned().into(),
        body: text.to_owned().into(),
        actions: Vec::new(),
    };
    cx.update(|cx| cx.show_system_notification(notification));
    cx.background_executor().timer(PASSED_ON).await;
}
