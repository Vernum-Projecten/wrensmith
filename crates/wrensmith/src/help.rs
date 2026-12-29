// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The pages outside the app that help a person.

use gpui_kit::{App, actions};

use crate::language::Text;
use crate::menus::{MenuName, Menus, Place};

actions!(
    wrensmith,
    [
        /// Opens the website.
        OpenWebsite,
        /// Opens the guide.
        OpenGuide,
        /// Opens the list of known problems.
        ReportProblem,
        /// Opens the source code.
        OpenSource,
        /// Opens the licence.
        OpenLicence,
    ]
);

const WEBSITE: &str = env!("CARGO_PKG_HOMEPAGE");
const GUIDE: &str = concat!(env!("CARGO_PKG_HOMEPAGE"), "/docs/");
const SOURCE: &str = env!("CARGO_PKG_REPOSITORY");
const LICENCE: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "#licence");
const ISSUES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/issues");

pub(crate) fn connect(cx: &mut App) {
    cx.on_action(|_: &OpenWebsite, cx| cx.open_url(WEBSITE));
    cx.on_action(|_: &OpenGuide, cx| cx.open_url(GUIDE));
    cx.on_action(|_: &ReportProblem, cx| cx.open_url(ISSUES));
    cx.on_action(|_: &OpenSource, cx| cx.open_url(SOURCE));
    cx.on_action(|_: &OpenLicence, cx| cx.open_url(LICENCE));
}

pub(crate) fn add_items(menus: &mut Menus) {
    let place = |group, order| Place(MenuName::Help, group, order);
    menus.item(place(10, 10), Text::new("menu.help.guide"), OpenGuide);
    menus.item(
        place(10, 20),
        Text::new("menu.help.report_problem"),
        ReportProblem,
    );
    menus.item(place(10, 30), Text::new("menu.help.website"), OpenWebsite);
}
