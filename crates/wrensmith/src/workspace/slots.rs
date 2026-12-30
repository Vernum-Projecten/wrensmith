// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::dock::{BasePanelView, DockArea, PanelId, PanelState, panel_handle};
use gpui_kit::{App, AppContext, Entity, SharedString, WeakEntity, Window};

use super::Workspace;
use super::slot::{Slot, What};
use crate::layouts::shape;
use crate::panels::{PanelKind, documents};

/// The places for panels of one window, by the name of the panel.
///
/// The window and its skin share them, so a panel keeps its view when another layout is used.
#[derive(Clone)]
pub(super) struct Slots(Rc<Inner>);

struct Inner {
    kinds: Vec<PanelKind>,
    workspace: WeakEntity<Workspace>,
    known: RefCell<BTreeMap<String, Entity<Slot>>>,
}

impl Slots {
    pub(super) fn new(kinds: Vec<PanelKind>, workspace: WeakEntity<Workspace>) -> Self {
        Self(Rc::new(Inner {
            kinds,
            workspace,
            known: RefCell::default(),
        }))
    }

    pub(super) fn kinds(&self) -> &[PanelKind] {
        &self.0.kinds
    }

    pub(super) fn get(&self, name: &str) -> Option<Entity<Slot>> {
        self.0.known.borrow().get(name).cloned()
    }

    pub(super) fn find(&self, id: PanelId) -> Option<Entity<Slot>> {
        let known = self.0.known.borrow();
        known.values().find(|slot| self::id(slot) == id).cloned()
    }

    pub(super) fn all(&self) -> Vec<Entity<Slot>> {
        self.0.known.borrow().values().cloned().collect()
    }

    /// Returns the names of the open files.
    pub(super) fn documents(&self, cx: &App) -> Vec<SharedString> {
        let all = self.all();
        let documents = all.iter().map(|slot| slot.read(cx));
        let documents = documents.filter(|slot| slot.is_document());
        documents.map(Slot::name).collect()
    }

    /// Forgets the files whose tab a person closed.
    pub(super) fn forget_closed(&self, area: &DockArea, cx: &App) {
        let mut known = self.0.known.borrow_mut();
        known.retain(|_, slot| !slot.read(cx).is_document() || area.panel(id(slot)).is_some());
    }

    /// Returns the place that a layout asks for, shown or hidden as the layout says.
    pub(super) fn build(
        &self,
        state: &PanelState,
        window: &mut Window,
        cx: &mut App,
    ) -> Arc<dyn BasePanelView> {
        let name = state.panel_name.as_str();
        let slot = self.get(name).unwrap_or_else(|| {
            let kind = self.0.kinds.iter().find(|kind| kind.name() == name);
            let what = kind.map(|kind| What::Panel(kind.clone()));
            let what = what.or_else(|| documents::find(name, cx).map(What::Document));
            let what = what.unwrap_or_else(|| What::Gone(state.clone()));
            let slot = cx.new(|cx| Slot::new(what, self.0.workspace.clone(), cx));
            let mut known = self.0.known.borrow_mut();
            known.insert(name.to_owned(), slot.clone());
            slot
        });
        let is_shown = shape::is_shown(state);
        slot.update(cx, |slot, cx| slot.show(is_shown, window, cx));
        panel_handle(slot)
    }
}

pub(super) fn id(slot: &Entity<Slot>) -> PanelId {
    PanelId::from(slot.entity_id())
}
