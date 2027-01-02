// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The pages outside the app that help a person.

use gpui_kit::{App, actions};
use wrensmith_ui_open::open_page;

use crate::language::Text;
use crate::menus::{MenuName, Menus, Place};

actions!(
    wrensmith,
    [
        /// Opens the website.
        OpenWebsite,
        /// Opens the guide.
        OpenGuide,
        /// Opens the page that leads from a new project to a saved scene.
        OpenFirstScene,
        /// Opens the list of known problems.
        ReportProblem,
        /// Opens the source code.
        OpenSource,
        /// Opens the licence.
        OpenLicence,
        /// Opens the licences of everything that the app is made with.
        OpenLicences,
    ]
);

const WEBSITE: &str = env!("CARGO_PKG_HOMEPAGE");
const GUIDE: &str = concat!(env!("CARGO_PKG_HOMEPAGE"), "/docs/");
const FIRST_SCENE: &str = concat!(env!("CARGO_PKG_HOMEPAGE"), "/docs/guide/first-scene.html");
const SOURCE: &str = env!("CARGO_PKG_REPOSITORY");
const LICENCE: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "#licence");
/// `scripts/site/build.sh` makes this page.
const LICENCES: &str = concat!(env!("CARGO_PKG_HOMEPAGE"), "/licences/");
const ISSUES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/issues");

pub(crate) fn connect(cx: &mut App) {
    cx.on_action(|_: &OpenWebsite, cx| open_page(WEBSITE, cx));
    cx.on_action(|_: &OpenGuide, cx| open_page(GUIDE, cx));
    cx.on_action(|_: &OpenFirstScene, cx| open_page(FIRST_SCENE, cx));
    cx.on_action(|_: &ReportProblem, cx| open_page(ISSUES, cx));
    cx.on_action(|_: &OpenSource, cx| open_page(SOURCE, cx));
    cx.on_action(|_: &OpenLicence, cx| open_page(LICENCE, cx));
    cx.on_action(|_: &OpenLicences, cx| open_page(LICENCES, cx));
}

pub(crate) fn add_items(menus: &mut Menus) {
    let place = |group, order| Place(MenuName::Help, group, order);
    menus.item(place(10, 10), Text::new("menu.help.guide"), OpenGuide);
    menus.item(
        place(10, 11),
        Text::new("menu.help.first_scene"),
        OpenFirstScene,
    );
    menus.item(
        place(10, 20),
        Text::new("menu.help.report_problem"),
        ReportProblem,
    );
    menus.item(place(10, 30), Text::new("menu.help.website"), OpenWebsite);
}
