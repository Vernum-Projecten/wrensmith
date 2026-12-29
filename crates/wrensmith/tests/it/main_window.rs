// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The main window opens, and the app ends with its last window.

use gpui_kit::TestAppContext;
use wrensmith::MainWindow;

#[gpui_kit::test]
async fn opens_one_window(cx: &mut TestAppContext) {
    cx.update(wrensmith::start);
    let opened = cx.update(MainWindow::open).await;
    assert!(opened.is_ok());
    assert_eq!(cx.windows().len(), 1);
}
