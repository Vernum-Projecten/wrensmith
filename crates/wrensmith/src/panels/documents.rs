// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tabs that show one file of the project each, such as a scene.
//!
//! They stand among the panels and move like them, and a person closes them. The layout of a
//! project keeps them, so they open again with it. A layout with a name has none, because it
//! serves every project.

use std::rc::Rc;

use gpui_kit::{
    Action, App, Context, Entity, Focusable, Global, Render, SharedString, Subscription, Window,
};
use schemars::JsonSchema;
use serde::Deserialize;
use wrensmith_project::Foreign;

use super::Content;

/// The key context of such a tab and its content.
pub(crate) const DOCUMENT_CONTEXT: &str = "Document";

/// Stands between the kind and the file in the name of a tab. No name of a panel has it.
const BETWEEN: char = ':';

/// Goes to a tab, and opens the one of a file when it is not there.
#[expect(
    clippy::unsafe_derive_deserialize,
    reason = "GPUI derives an unsafe method, which does not depend on the values"
)]
#[derive(Action, Clone, Debug, Deserialize, Eq, JsonSchema, PartialEq)]
#[action(namespace = panel)]
pub(crate) struct Open {
    /// The name of a panel, or of a file as [`name`] makes it.
    pub(crate) tab: SharedString,
}

/// Closes the tab of a file, also when another one is in front.
#[expect(
    clippy::unsafe_derive_deserialize,
    reason = "GPUI derives an unsafe method, which does not depend on the values"
)]
#[derive(Action, Clone, Debug, Deserialize, Eq, JsonSchema, PartialEq)]
#[action(namespace = panel)]
pub(crate) struct Close {
    /// The name of the file, as [`name`] makes it.
    pub(crate) tab: SharedString,
}

/// Takes the tab of a file away, and opens that of another one for it. Without such a tab it does nothing.
///
/// It asks nothing, so the work has to be safe before.
#[expect(
    clippy::unsafe_derive_deserialize,
    reason = "GPUI derives an unsafe method, which does not depend on the values"
)]
#[derive(Action, Clone, Debug, Deserialize, Eq, JsonSchema, PartialEq)]
#[action(namespace = panel)]
pub(crate) struct Replace {
    pub(crate) tab: SharedString,
    pub(crate) by: Option<SharedString>,
}

/// Returns the name of the tab for a file. The path has `/` between its parts.
pub(crate) fn name(kind: &str, file: &str) -> SharedString {
    format!("{kind}{BETWEEN}{file}").into()
}

/// Returns the name of the panel about such a file, which is that of its kind.
pub(crate) fn panel_about(name: &str) -> Option<&str> {
    Some(name.split_once(BETWEEN)?.0)
}

/// Whether a name in a layout is that of a file, also of a kind that this app does not know.
pub(crate) fn is_one(name: &str) -> bool {
    name.contains(BETWEEN)
}

/// What the tab of a file can show.
pub(crate) trait Document: Render + Focusable {
    /// Hears whether the tab is the one that a person sees, each time when that changes.
    fn set_seen(&mut self, is_seen: bool, window: &mut Window, cx: &mut Context<Self>);

    /// Whether the file does not have everything that a person did.
    fn is_unsaved(&self, cx: &App) -> bool;

    /// Asks what becomes of unsaved work, and then calls `then`, unless the person stays.
    fn before_close(&mut self, then: Then, window: &mut Window, cx: &mut Context<Self>);
}

/// What closes the tab.
pub(crate) type Then = Box<dyn FnOnce(&mut Window, &mut App)>;

/// The content of the tab, and who hears whether it is seen.
#[derive(Clone)]
pub(crate) struct Shown {
    pub(crate) content: Content,
    pub(crate) set_seen: SetSeen,
    pub(crate) is_unsaved: Rc<dyn Fn(&App) -> bool>,
    pub(crate) before_close: BeforeClose,
    /// Calls back when the content changed.
    pub(crate) follow: Follow,
}

pub(crate) type BeforeClose = Rc<dyn Fn(Then, &mut Window, &mut App)>;

pub(crate) type Changed = Rc<dyn Fn(&mut App)>;

pub(crate) type Follow = Rc<dyn Fn(Changed, &mut App) -> Subscription>;

pub(crate) type SetSeen = Rc<dyn Fn(bool, &mut Window, &mut App)>;

type Build = Rc<dyn Fn(&str, &mut Window, &mut App) -> Option<Shown>>;

/// The tab of one file.
#[derive(Clone)]
pub(crate) struct Tab {
    pub(crate) name: SharedString,
    /// The name of the file without its folders, for the screen.
    pub(crate) title: SharedString,
    build: Build,
}

impl Tab {
    pub(crate) fn build(&self, window: &mut Window, cx: &mut App) -> Option<Shown> {
        let (_, file) = self.name.split_once(BETWEEN)?;
        (self.build)(file, window, cx)
    }
}

#[derive(Default)]
struct Kinds(Vec<(&'static str, Build)>);

impl Global for Kinds {}

/// Lets every main window open one kind of file in a tab.
///
/// `kind` stands in the files of people, so it never changes. `build` gets the path of the
/// file, and returns nothing when this cannot be one.
pub(crate) fn add<V: Document>(
    kind: &'static str,
    build: impl Fn(&str, &mut Window, &mut App) -> Option<Entity<V>> + 'static,
    cx: &mut App,
) {
    let build = move |file: &str, window: &mut Window, cx: &mut App| {
        let view = build(file, window, cx)?;
        let hears = view.downgrade();
        let [unsaved, closing, followed] = std::array::from_fn(|_| view.downgrade());
        Some(Shown {
            content: Content::new(view, cx),
            is_unsaved: Rc::new(move |cx| {
                let view = unsaved.upgrade();
                view.is_some_and(|view| view.read(cx).is_unsaved(cx))
            }),
            before_close: Rc::new(move |then, window, cx| {
                if let Some(view) = closing.upgrade() {
                    view.update(cx, |view, cx| view.before_close(then, window, cx));
                }
            }),
            follow: Rc::new(move |changed, cx| match followed.upgrade() {
                Some(view) => cx.observe(&view, move |_, cx| changed(cx)),
                None => Subscription::new(|| {}),
            }),
            set_seen: Rc::new(move |is_seen, window, cx| {
                // Fails when the tab is closing.
                drop(hears.update(cx, |view, cx| view.set_seen(is_seen, window, cx)));
            }),
        })
    };
    cx.default_global::<Kinds>().0.push((kind, Rc::new(build)));
}

/// Finds out how to show the file behind a name, when this app knows such files.
pub(crate) fn find(name: &str, cx: &App) -> Option<Tab> {
    let (kind, file) = name.split_once(BETWEEN)?;
    let kinds = &cx.try_global::<Kinds>()?.0;
    let (_, build) = kinds.iter().find(|(known, _)| *known == kind)?;
    Some(Tab {
        name: name.to_owned().into(),
        title: Foreign::<String>::from(file.rsplit('/').next()?)
            .to_string()
            .into(),
        build: Rc::clone(build),
    })
}
