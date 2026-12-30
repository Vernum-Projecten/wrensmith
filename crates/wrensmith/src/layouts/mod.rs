// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where the panels of each window are, now and the next time.
//!
//! Every project has its own layout, and so has the window without one. A person can also
//! save a layout under a name and use it in every project. The files are read and written in
//! the background. What a file cannot tell comes from the layout of the app.

mod commands;
mod files;
pub(crate) mod fit;
pub(crate) mod shape;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::notification::NotificationType;
use gpui_kit::{App, AppContext, Global, SharedString, Task, WeakEntity};
use wrensmith_project::layout::{Layout, LayoutOwner, NamedLayout};
use wrensmith_project::{ChangeError, Folders};

use crate::language::Text;
use crate::menus::{self, MenuName};
use crate::messages::{self, Message, Offer, Topic, words};
use crate::tasks;
use crate::workspace::Workspace;
use files::{Change, Files, Named};
use shape::Arrangement;

pub(crate) use commands::{
    Delete, Reset, Save, Use, add_items, ask_name, ask_to_delete, give_back,
};
pub(crate) use files::write;

/// The files, and what they said before the first window opened.
pub(crate) struct Before {
    files: Arc<Files>,
    named: Named,
}

impl Before {
    /// Reads the layouts with a name. Only the start may call it, because it waits for the disk.
    pub(crate) fn read(folders: &Folders) -> Self {
        let files = Arc::new(Files::new(folders));
        let named = files.read_named();
        Self { files, named }
    }
}

/// The layouts of the app while it runs.
#[derive(Default)]
struct Layouts {
    /// Nothing when the app keeps no files, and then the layouts last until it ends.
    files: Option<Arc<Files>>,
    /// The layouts that a person saved, in the order of their names.
    named: Vec<NamedLayout>,
    /// The names in the file that nobody is offered, or nothing when they are not known.
    unusable: Option<BTreeSet<String>>,
    open: Vec<WeakEntity<Workspace>>,
}

impl Global for Layouts {}

/// Lets windows open with the panels where they were. Call it before the first window opens.
pub(crate) fn connect(before: Before, cx: &mut App) {
    let this = cx.default_global::<Layouts>();
    this.files = Some(before.files);
    this.named = before.named.usable;
    this.unusable = before.named.unusable;
    list(cx);
}

/// Remembers a window, so that the end of the app saves its layout.
pub(crate) fn follow(window: WeakEntity<Workspace>, cx: &mut App) {
    let open = &mut cx.default_global::<Layouts>().open;
    open.retain(|window| window.upgrade().is_some());
    open.push(window);
}

/// Returns the windows that are open, the newest last.
#[cfg(test)]
pub(crate) fn open_windows(cx: &App) -> Vec<gpui_kit::Entity<Workspace>> {
    let layouts = cx.try_global::<Layouts>();
    let open = layouts.into_iter().flat_map(|layouts| &layouts.open);
    open.filter_map(WeakEntity::upgrade).collect()
}

/// What a window opens with: the name of a layout, and the panels.
pub(crate) type Known = Option<(Option<String>, Arrangement)>;

/// Reads the last layout of a project, or of the window without one.
pub(crate) fn read(owner: LayoutOwner, cx: &App) -> Task<Known> {
    let files = cx.try_global::<Layouts>().and_then(|it| it.files.clone());
    match files {
        Some(files) => cx.background_spawn(async move { files.read(&owner) }),
        None => Task::ready(None),
    }
}

/// Saves the layout of a window in the background.
pub(crate) fn save(owner: LayoutOwner, layout: Layout, cx: &App) {
    let files = cx.try_global::<Layouts>().and_then(|it| it.files.clone());
    if let Some(files) = files {
        files.add(owner, layout);
        cx.background_spawn(async move { files.work() }).detach();
    }
}

/// Saves every layout that did not settle yet. The end of the app waits for the task.
pub(crate) fn save_the_rest(cx: &mut App) -> Option<Task<()>> {
    let open = cx.try_global::<Layouts>()?.open.clone();
    for window in open.iter().filter_map(WeakEntity::upgrade) {
        window.update(cx, |window, cx| window.save_now(cx));
    }
    let files = cx.global::<Layouts>().files.clone()?;
    // It also waits for a job that is busy.
    Some(cx.background_spawn(async move { files.work() }))
}

/// Returns the names of the layouts that a person saved.
pub(crate) fn names(cx: &App) -> Vec<SharedString> {
    let layouts = cx.try_global::<Layouts>();
    let named = layouts.into_iter().flat_map(|layouts| &layouts.named);
    named.map(|layout| layout.name.clone().into()).collect()
}

/// Returns the panels of a layout with a name.
pub(crate) fn named(name: &str, cx: &App) -> Option<Arrangement> {
    let named = &cx.try_global::<Layouts>()?.named;
    let layout = named.iter().find(|layout| layout.name == name)?;
    files::parse(&layout.panels)
}

/// Whether a layout with this name is gone. One that could not be read still has its name.
pub(crate) fn is_deleted(name: &str, cx: &App) -> bool {
    let Some(layouts) = cx.try_global::<Layouts>() else {
        return true;
    };
    let others = layouts.unusable.as_ref();
    let is_known = layouts.named.iter().any(|layout| layout.name == name);
    !is_known && others.is_some_and(|others| !others.contains(name))
}

/// Keeps a layout under a name, in place of an earlier one with that name.
pub(crate) fn save_named(layout: NamedLayout, cx: &mut App) {
    let named = &mut cx.default_global::<Layouts>().named;
    named.retain(|other| other.name != layout.name);
    named.push(layout.clone());
    named.sort_by(|one, other| one.name.cmp(&other.name));
    list(cx);
    change(Change::Save(layout), cx);
}

/// Forgets a layout with a name, also in every window that uses it. Their panels stay.
pub(crate) fn remove_named(name: &SharedString, cx: &mut App) {
    let this = cx.default_global::<Layouts>();
    this.named.retain(|layout| layout.name != name.as_ref());
    if let Some(others) = &mut this.unusable {
        others.remove(name.as_ref());
    }
    let open = this.open.clone();
    for window in open.iter().filter_map(WeakEntity::upgrade) {
        window.update(cx, |window, cx| window.forget(name, cx));
    }
    list(cx);
    change(Change::Remove(name.to_string()), cx);
}

/// Changes the file in the background, and says so when that fails.
fn change(change: Change, cx: &mut App) {
    let Some(files) = cx.global::<Layouts>().files.clone() else {
        return;
    };
    let answer = files.change(change.clone());
    // The end of the app does this work itself when it comes first.
    cx.background_spawn(async move { files.work() }).detach();
    let task = cx.spawn(async move |cx| {
        let Ok(saved) = answer.recv().await else {
            return;
        };
        cx.update(|cx| match saved {
            Ok(()) => messages::withdraw(Topic::LayoutNotSaved, cx),
            Err(error) => messages::show(not_saved(&error, change), cx),
        });
    });
    tasks::keep(task, cx);
}

fn not_saved(error: &ChangeError, wanted: Change) -> Message {
    tracing::warn!("a layout with a name was not saved");
    let reason = match error {
        ChangeError::Newer { .. } => Text::new("layout.not_saved.newer"),
        _ => Text::new("layout.not_saved.what_to_do"),
    };
    // Only another version of the app can change a file of that version.
    let can_help = !matches!(error, ChangeError::Newer { .. });
    let again = Offer {
        id: "try-again",
        name: Text::new("message.try_again"),
        act: Rc::new(move |cx| {
            messages::withdraw(Topic::LayoutNotSaved, cx);
            change(wanted.clone(), cx);
        }),
    };
    Message {
        topic: Topic::LayoutNotSaved,
        kind: NotificationType::Error,
        title: words(Text::new("layout.not_saved.title")),
        lines: vec![
            words(reason),
            words(Text::new("layout.not_saved.until_the_end")),
        ],
        offers: can_help.then_some(again).into_iter().collect(),
        on_close: None,
    }
}

/// Puts the layouts with a name in the command palette.
pub(crate) fn list(cx: &mut App) {
    // Without panels there is nothing to arrange.
    if crate::panels::kinds(cx).is_empty() {
        return;
    }
    let names = names(cx);
    menus::add(cx, |menus| {
        menus.clear(MenuName::View, commands::NAMED);
        commands::add_named(menus, &names);
    });
}
