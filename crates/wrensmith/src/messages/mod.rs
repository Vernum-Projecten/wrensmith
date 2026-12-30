// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Messages of the app itself, one at a time.
//!
//! Each [`Topic`] has at most one message. The most important one stands in the main window,
//! and the next one comes when a person closes it, so a bad start never becomes a wall of
//! messages. A message stays until it is closed or no longer true.

mod card;
#[cfg(test)]
pub(crate) mod tests;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::component::WindowExt;
use gpui_kit::component::notification::NotificationType;
use gpui_kit::{
    AnyWindowHandle, App, AppContext, Context, FocusHandle, Global, SharedString, Subscription,
    WeakFocusHandle, Window,
};

use crate::language::Text;
use crate::tasks;

pub(crate) use card::{add_items, button};

/// What a message is about, the most important first.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Topic {
    /// A choice of the person could not be saved.
    NotSaved,
    LayoutNotSaved,
    /// A part of the app stopped, and the rest goes on.
    PartStopped,
    /// Something in a settings file does not count.
    Settings,
    /// A part of the app could not start.
    Start,
    /// The app stopped unexpectedly before this start.
    Stopped,
}

/// Makes words while they are drawn, so that they follow the language.
pub(crate) type Words = Rc<dyn Fn() -> SharedString>;

/// Makes [`Words`] of a text without values.
pub(crate) fn words(text: Text) -> Words {
    Rc::new(move || text.into())
}

/// Something that a button does.
pub(crate) type Act = Rc<dyn Fn(&mut App)>;

/// A button of a message, beside the one that closes it.
pub(crate) struct Offer {
    /// The permanent name of the button.
    pub(crate) id: &'static str,
    pub(crate) name: Text,
    pub(crate) act: Act,
}

/// One message: what happened, and what a person can do.
pub(crate) struct Message {
    pub(crate) topic: Topic,
    pub(crate) kind: NotificationType,
    pub(crate) title: Words,
    pub(crate) lines: Vec<Words>,
    pub(crate) offers: Vec<Offer>,
    /// Runs when a person closes the message, and not when it is no longer true.
    pub(crate) on_close: Option<Act>,
}

/// The messages that nobody closed yet.
#[derive(Default)]
struct Board {
    /// The window that shows them.
    window: Option<AnyWindowHandle>,
    /// Has the focus inside it while a person uses the card with the keyboard.
    card: Option<FocusHandle>,
    /// What had the focus before the card.
    work: Option<WeakFocusHandle>,
    open: BTreeMap<Topic, Rc<Message>>,
    shown: Option<Rc<Message>>,
    /// Whether the list around the card is out of the order of the Tab key.
    list_is_skipped: bool,
}

impl Global for Board {}

/// The one card that shows the first message.
struct Card;

/// Lets a window show the messages, also those from before it opened.
///
/// `home` is around everything in the window. A closed message gives the focus back to the
/// part of it that had it.
pub(crate) fn show_in<V: 'static>(
    home: &FocusHandle,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Subscription {
    let card = cx.focus_handle();
    let board = cx.default_global::<Board>();
    board.window = Some(window.window_handle());
    board.list_is_skipped = false;
    board.card = Some(card);
    board.work = Some(home.downgrade());
    // The window is still being made.
    cx.defer(refresh);
    cx.on_focus_out(home, window, |_, left, _, cx| {
        cx.default_global::<Board>().work = Some(left.blurred);
    })
}

/// Shows a message, in place of an earlier one about the same topic.
pub(crate) fn show(message: Message, cx: &mut App) {
    let board = cx.default_global::<Board>();
    board.open.insert(message.topic, Rc::new(message));
    cx.defer(refresh);
}

/// Takes away a message that is no longer true.
pub(crate) fn withdraw(topic: Topic, cx: &mut App) {
    if cx.default_global::<Board>().open.remove(&topic).is_some() {
        cx.defer(refresh);
    }
}

/// Closes a message, as a person asked.
fn close(message: &Rc<Message>, cx: &mut App) {
    let open = &mut cx.default_global::<Board>().open;
    // Its place may have a newer message already.
    if open
        .get(&message.topic)
        .is_some_and(|current| Rc::ptr_eq(current, message))
    {
        open.remove(&message.topic);
        if let Some(on_close) = &message.on_close {
            on_close(cx);
        }
        cx.defer(refresh);
    }
}

/// Returns how many messages wait behind the first one.
fn waiting(cx: &App) -> usize {
    let open = cx.try_global::<Board>().map_or(0, |board| board.open.len());
    open.saturating_sub(1)
}

/// Brings the window up to date with the board.
fn refresh(cx: &mut App) {
    let board = cx.default_global::<Board>();
    let Some(window) = board.window else {
        return;
    };
    let first = board.open.values().next().cloned();
    let same = match (&first, &board.shown) {
        (None, None) => return,
        (Some(first), Some(shown)) => Rc::ptr_eq(first, shown),
        (Some(_), None) | (None, Some(_)) => false,
    };
    board.shown.clone_from(&first);
    let (card, work) = (board.card.clone(), board.work.clone());
    // NOTE: no specification governs this: our own design. When the main window is gone, the
    // app is ending and nobody is left to tell.
    drop(window.update(cx, |_, window, cx| {
        if !same
            && card.is_some_and(|card| card.contains_focused(window, cx))
            && let Some(work) = work.and_then(|work| work.upgrade())
        {
            work.focus(window, cx);
        }
        match first {
            // Only the number of the waiting ones changed.
            Some(_) if same => window.refresh(),
            Some(message) => window.push_notification(card::card(message), cx),
            None => window.remove_notification::<Card>(cx),
        }
    }));
}

/// Takes the list around the card out of the order of the Tab key.
///
/// GPUI Kit makes the list a stop, to spread several notifications out. Here it has one card,
/// so a person would only see the focus disappear. It keeps its handle to itself, but it is
/// the stop before the buttons of the card. Call it after the card was drawn. No frame is
/// drawn while the focus goes there and back.
fn skip_the_list(window: &mut Window, cx: &mut App) {
    let board = cx.default_global::<Board>();
    let Some(card) = board.card.clone() else {
        return;
    };
    if board.list_is_skipped || !card.is_rendered(window) {
        return;
    }
    board.list_is_skipped = true;
    let before = window.focused(cx);
    card.focus(window, cx);
    window.focus_prev(cx);
    let found = window.focused(cx);
    match before {
        Some(before) => before.focus(window, cx),
        None => window.blur(cx),
    }
    if let Some(found) = found.filter(|found| *found != card && found.contains(&card, window)) {
        // Every handle of the list shares this.
        drop(found.tab_stop(false));
        window.refresh();
    }
}

/// Shows a path in the file manager.
type ShowFile = Rc<dyn Fn(&Path, &mut App)>;

/// Stands in for the file manager of the system, which a test cannot open.
struct FileManager(ShowFile);

impl Global for FileManager {}

/// Shows a file in the file manager, or its folder when it is gone.
pub(crate) fn show_file(file: PathBuf, cx: &mut App) {
    let found = cx.background_spawn(async move {
        file.ancestors()
            .find(|place| place.exists())
            .map(Path::to_owned)
    });
    let task = cx.spawn(async move |cx| {
        if let Some(place) = found.await {
            cx.update(|cx| {
                let manager = cx
                    .try_global::<FileManager>()
                    .map(|manager| Rc::clone(&manager.0));
                match manager {
                    Some(show) => show(&place, cx),
                    None => cx.reveal_path(&place),
                }
            });
        }
    });
    tasks::keep(task, cx);
}
