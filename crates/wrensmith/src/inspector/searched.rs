// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The lines of a list with a search, which can get new lines while somebody searches.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::base::actions::SelectDown;
use gpui_kit::component::IndexPath;
use gpui_kit::component::searchable_list::{
    SearchableListDelegate, SearchableListItem, SearchableVec,
};
use gpui_kit::component::select::SelectState;
use gpui_kit::{App, Entity, FocusHandle, Focusable, Task, Window};

/// The lines of a list, with what somebody searches there.
///
/// NOTE: gpui-component 1.2.0, `SelectState`: new lines stand there without the search, and `set_selected_value`
/// empties it.
pub(super) struct Searched<T> {
    lines: SearchableVec<T>,
    search: Rc<RefCell<String>>,
}

impl<T: SearchableListItem + 'static> Searched<T> {
    /// Makes the lines, and leaves out what does not fit the search.
    pub(super) fn new(
        all: Vec<T>,
        search: &Rc<RefCell<String>>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let mut lines = SearchableVec::new(all);
        let words = search.borrow().clone();
        // It is done when this returns.
        drop(lines.perform_search(&words, window, cx));
        Self {
            lines,
            search: search.clone(),
        }
    }
}

impl<T: SearchableListItem + 'static> SearchableListDelegate for Searched<T> {
    type Item = T;

    fn items_count(&self, section: usize) -> usize {
        self.lines.items_count(section)
    }

    fn item(&self, ix: IndexPath) -> Option<&T> {
        self.lines.item(ix)
    }

    fn position<V>(&self, value: &V) -> Option<IndexPath>
    where
        T: SearchableListItem<Value = V>,
        V: PartialEq,
    {
        self.lines.position(value)
    }

    fn perform_search(&mut self, words: &str, window: &mut Window, cx: &mut App) -> Task<()> {
        words.clone_into(&mut self.search.borrow_mut());
        self.lines.perform_search(words, window, cx)
    }
}

/// A field with such a list.
pub(super) struct List<T: SearchableListItem + 'static> {
    pub(super) select: Entity<SelectState<Searched<T>>>,
    /// Has the keyboard while the list is closed.
    pub(super) closed: FocusHandle,
    pub(super) search: Rc<RefCell<String>>,
}

impl<T: SearchableListItem + 'static> List<T>
where
    T::Value: PartialEq,
{
    pub(super) fn is_open(&self, cx: &App) -> bool {
        self.select.focus_handle(cx) != self.closed
    }

    /// Gives the list new lines when there are some, and the value of now while nobody has it open.
    pub(super) fn show(
        &self,
        all: Option<Vec<T>>,
        now: &T::Value,
        window: &mut Window,
        cx: &mut App,
    ) {
        let is_open = self.is_open(cx);
        if let Some(all) = all {
            let list = Searched::new(all, &self.search, window, cx);
            self.select
                .update(cx, |select, cx| select.set_items(list, window, cx));
            // Without a search, the first line can be "Nothing", and nobody asked for that.
            if is_open && !self.search.borrow().is_empty() {
                self.choose_the_first(window, cx);
            }
        }
        if !is_open && self.select.read(cx).selected_value() != Some(now) {
            self.select.update(cx, |select, cx| {
                select.set_selected_value(now, window, cx);
            });
        }
    }

    /// Marks the first of the new lines when none is marked, so that Enter takes it. A search does that by itself.
    fn choose_the_first(&self, window: &mut Window, cx: &mut App) {
        if self.select.read(cx).selected_index(cx).is_none() {
            window.dispatch_action(Box::new(SelectDown), cx);
        }
    }
}
