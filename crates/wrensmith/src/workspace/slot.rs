// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::rc::Rc;

use gpui_kit::base::LogicalStyledExt;
use gpui_kit::base::TestSupportExt;
use gpui_kit::component::button::Button;
use gpui_kit::component::dock::{BasePanel, Panel, PanelControl, PanelEvent, PanelState};
use gpui_kit::component::menu::ShowContextMenu;
use gpui_kit::component::native_menu::NativeMenu;
use gpui_kit::component::{ActiveTheme, Icon, IconName, Selectable, h_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Action, App, Axis, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Pixels, Point, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, WeakEntity, Window, div,
};

use super::Workspace;
use super::tree::Abilities;
use crate::kinds::Kind;
use crate::language::Text;
use crate::layouts::shape;
use crate::panels::documents::{BeforeClose, DOCUMENT_CONTEXT, SetSeen, Shown, Tab};
use crate::panels::{
    CloseTab, Content, FillWindow, Hide, MoveDown, MoveLeft, MoveRight, MoveToMiddle, Narrower,
    NextTab, PanelKind, PreviousTab, Shorter, Side, Taller, Wider,
};
use crate::pieces::{Flat, WithIcon, WithTip};

/// What stands in a place for a panel.
pub(super) enum What {
    Panel(PanelKind),
    /// A file, which a person can close.
    Document(Tab),
    /// A panel that this app does not have. It keeps its place, and nobody sees it.
    Gone(PanelState),
}

/// The place of one panel in a window. It stays when the panel is hidden or moves.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is so or not by itself"
)]
pub(super) struct Slot {
    what: What,
    /// Built when the panel is shown for the first time.
    content: Option<Content>,
    /// Hears whether a person sees the content.
    set_seen: Option<SetSeen>,
    before_close: Option<BeforeClose>,
    /// The file does not have everything that a person did.
    is_unsaved: bool,
    follows: Option<Subscription>,
    is_seen: bool,
    is_shown: bool,
    /// There is room for the part that it is in.
    fits: bool,
    /// What the window says about it. A slot cannot ask that while it is drawn.
    abilities: Abilities,
    /// Has the focus while there is no content.
    focus: FocusHandle,
    /// Is around the tabs while this panel is the one in front.
    tabs: FocusHandle,
    /// Below the start of its tabs or its title.
    menu_at: Point<Pixels>,
    own: WeakEntity<Self>,
    workspace: WeakEntity<Workspace>,
}

impl Slot {
    pub(super) fn new(
        what: What,
        workspace: WeakEntity<Workspace>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            what,
            content: None,
            set_seen: None,
            before_close: None,
            is_unsaved: false,
            follows: None,
            is_seen: false,
            is_shown: false,
            fits: true,
            abilities: Abilities::default(),
            focus: cx.focus_handle(),
            tabs: cx.focus_handle(),
            menu_at: Point::default(),
            own: cx.weak_entity(),
            workspace,
        }
    }

    /// Whether the panel or its tabs have the focus.
    pub(super) fn has_focus(&self, window: &Window, cx: &App) -> bool {
        self.focus_handle(cx).contains_focused(window, cx) || self.tabs.contains_focused(window, cx)
    }

    pub(super) fn tabs(&self) -> &FocusHandle {
        &self.tabs
    }

    pub(super) fn is_shown(&self) -> bool {
        self.is_shown && !matches!(self.what, What::Gone(_))
    }

    /// Whether the panel or its tab is in the window.
    pub(super) fn is_there(&self) -> bool {
        self.is_shown() && self.fits
    }

    pub(super) fn set_fits(&mut self, fits: bool, cx: &mut Context<Self>) {
        if self.fits != fits {
            self.fits = fits;
            cx.notify();
        }
    }

    /// Shows the panel in its place, or hides it. Its view stays.
    pub(super) fn show(&mut self, is_shown: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.is_shown = is_shown;
        if is_shown && self.content.is_none() {
            match &self.what {
                What::Panel(kind) => self.content = kind.build(window, cx),
                What::Document(tab) => {
                    if let Some(shown) = tab.build(window, cx) {
                        self.take(shown, cx);
                    }
                }
                What::Gone(_) => {}
            }
        }
        cx.notify();
    }

    fn take(&mut self, shown: Shown, cx: &mut Context<Self>) {
        let Shown {
            content,
            set_seen,
            is_unsaved,
            before_close,
            follow,
        } = shown;
        self.is_unsaved = is_unsaved(cx);
        self.content = Some(content);
        self.set_seen = Some(set_seen);
        self.before_close = Some(before_close);
        let slot = cx.weak_entity();
        let changed = move |cx: &mut App| {
            let is_unsaved = is_unsaved(cx);
            // Fails when the tab is closing.
            drop(slot.update(cx, |slot, cx| {
                if slot.is_unsaved != is_unsaved {
                    slot.is_unsaved = is_unsaved;
                    cx.notify();
                }
            }));
        };
        self.follows = Some(follow(Rc::new(changed), cx));
    }

    /// Returns who asks before unsaved work goes with this tab. Some of it can still be on its way.
    pub(super) fn before_close(&self) -> Option<BeforeClose> {
        self.before_close.clone()
    }

    /// Notes whether the panel is the one in front of its tabs, and in a part that is open.
    pub(super) fn set_seen(&mut self, is_seen: bool, window: &mut Window, cx: &mut App) {
        if self.is_seen != is_seen {
            self.is_seen = is_seen;
            if let Some(set_seen) = &self.set_seen {
                set_seen(is_seen, window, cx);
            }
        }
    }

    /// Takes over what can be done with the panel now.
    pub(super) fn set_abilities(&mut self, abilities: Abilities, cx: &mut Context<Self>) {
        if self.abilities != abilities {
            self.abilities = abilities;
            cx.notify();
        }
    }

    pub(super) fn name(&self) -> SharedString {
        match &self.what {
            What::Panel(kind) => kind.name().into(),
            What::Document(tab) => tab.name.clone(),
            What::Gone(state) => state.panel_name.clone().into(),
        }
    }

    pub(super) const fn is_document(&self) -> bool {
        matches!(self.what, What::Document(_))
    }

    pub(super) const fn has_title(&self) -> bool {
        self.abilities.has_title
    }

    pub(super) fn icon(&self, cx: &App) -> Option<Icon> {
        match &self.what {
            What::Panel(kind) => Some(kind.its_icon().into()),
            // Only scenes open in tabs until there is an editor for code.
            What::Document(_) => Some(Kind::Scene.icon(cx)),
            What::Gone(_) => None,
        }
    }

    /// Returns what the x in the tab of a file does. A panel has none.
    pub(super) fn words_to_close(&self) -> Option<SharedString> {
        match &self.what {
            What::Document(tab) => {
                Some(Text::new("panel.close_name").with(&[("name", &tab.title)]))
            }
            What::Panel(_) | What::Gone(_) => None,
        }
    }

    pub(super) fn title_in_tabs(&self) -> Option<SharedString> {
        match &self.what {
            What::Panel(kind) => Some(kind.title().into()),
            What::Document(tab) if self.is_unsaved => {
                Some(Text::new("panel.unsaved").with(&[("name", &tab.title)]))
            }
            What::Document(tab) => Some(tab.title.clone()),
            What::Gone(_) => None,
        }
    }
}

impl EventEmitter<PanelEvent> for Slot {}

impl Focusable for Slot {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        let content = self.content.as_ref();
        content.map_or(&self.focus, |it| &it.focus).clone()
    }
}

impl BasePanel for Slot {
    /// GPUI Kit takes only names that never change. Ours go through [`dump`](Self::dump).
    fn panel_name(&self) -> &'static str {
        "slot"
    }

    fn visible(&self, _: &App) -> bool {
        self.is_there()
    }

    fn dump(&self, _: &App) -> PanelState {
        match &self.what {
            What::Gone(state) => state.clone(),
            What::Panel(_) | What::Document(_) => shape::panel(&self.name(), self.is_shown),
        }
    }
}

impl Panel for Slot {
    /// Our buttons take the place of this one, because its name is not that of our command.
    fn zoom_control(&self, _: &App) -> Option<PanelControl> {
        None
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }

    /// The buttons at the end of the tabs or the title.
    fn title_suffix(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let name = self.name();
        let title = self.title_in_tabs()?;
        let is_filling = self.abilities.is_filling;
        // The middle has a button for this, as in the designs. The menu has it for every panel.
        let tools = self.content.as_ref().and_then(|it| it.tools.as_ref());
        let tools = tools.filter(|tools| (tools.is_needed)(cx));
        let tools = tools.map(|tools| tools.view.clone());
        let is_in_the_middle = self.abilities.side == Some(Side::Middle);
        let has_fill = is_filling || is_in_the_middle || tools.is_some();
        let workspace = self.workspace.clone();
        let fill = has_fill.then(|| {
            let text = Text::new("panel.fill_window");
            Button::new("fill")
                .only_icon(if is_filling {
                    IconName::Minimize
                } else {
                    IconName::Maximize
                })
                .accessibility_label(text)
                .with_tip_and_keys(text, &FillWindow, "Panel")
                .selected(is_filling)
                .on_click(move |_, window, cx| {
                    // Fails when the window is closing.
                    drop(workspace.update(cx, |it, cx| it.fill(&name, window, cx)));
                })
        });
        let hide = self.has_title().then(|| {
            let (workspace, name) = (self.workspace.clone(), self.name());
            Button::new("hide-panel")
                .only_icon(IconName::Minus)
                .accessibility_label(Text::new("panel.hide_name").with(&[("name", &title)]))
                .with_tip(Text::new("panel.hide_tip"))
                .on_click(move |_, window, cx| {
                    drop(workspace.update(cx, |it, cx| it.hide(&name, window, cx)));
                })
        });
        // The palette has the same commands, so the Tab key does not stop here.
        let look = |button: Button| button.flat(cx).tab_stop(false);
        Some(
            h_flex()
                .flex_row_dir(cx)
                .gap_1()
                .children(tools)
                .children(fill.map(look))
                .children(hide.map(look)),
        )
    }
}

impl Slot {
    /// Opens the menu with what can be done with the panel: that of the system on macOS and Windows. Its commands go to
    /// the part with the focus, so the panel gets that first.
    pub(super) fn open_menu(
        slot: &Entity<Self>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        Self::go_to(slot, window, cx);
        slot.read(cx).menu().show(at, window, cx);
    }

    /// Puts the focus in the panel after a press of the mouse.
    pub(super) fn go_to(slot: &Entity<Self>, window: &mut Window, cx: &mut App) {
        // The press would give the focus to what is around the title and the tabs.
        window.prevent_default();
        let focus = slot.focus_handle(cx);
        if !focus.contains_focused(window, cx) {
            focus.focus(window, cx);
        }
    }

    /// Where the keys open the menu.
    pub(super) const fn set_menu_at(&mut self, at: Point<Pixels>) {
        self.menu_at = at;
    }

    /// Closes the tab of a file, after a question when it has unsaved work.
    pub(super) fn close(slot: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let slot = slot.read(cx);
        let (workspace, name) = (slot.workspace.clone(), slot.name());
        // Fails when the window is closing.
        drop(workspace.update(cx, |it, cx| it.close(&name, window, cx)));
    }

    fn menu(&self) -> NativeMenu {
        let menu = NativeMenu::new()
            .menu_with_check(
                Text::new("panel.fill_window"),
                self.abilities.is_filling,
                Box::new(FillWindow),
            )
            .separator();
        let moves: [(Side, Text, Box<dyn Action>); 4] = [
            (Side::Left, Text::new("panel.move_left"), Box::new(MoveLeft)),
            (
                Side::Right,
                Text::new("panel.move_right"),
                Box::new(MoveRight),
            ),
            (
                Side::Bottom,
                Text::new("panel.move_down"),
                Box::new(MoveDown),
            ),
            (
                Side::Middle,
                Text::new("panel.move_to_middle"),
                Box::new(MoveToMiddle),
            ),
        ];
        let moves = moves
            .into_iter()
            .filter(|(to, ..)| Some(*to) != self.abilities.side);
        let menu = moves
            .fold(menu, |menu, (_, text, action)| menu.menu(text, action))
            .separator();
        if self.is_document() {
            menu.menu(Text::new("menu.file.close_tab"), Box::new(CloseTab))
        } else {
            menu.menu(Text::new("panel.hide"), Box::new(Hide))
        }
    }
}

impl Slot {
    /// Lets an element run the commands of this panel. Its content and its tabs both can.
    ///
    /// An action without a handler shows as not available in every menu.
    pub(super) fn handle<E: InteractiveElement + FluentBuilder>(&self, element: E) -> E {
        if matches!(self.what, What::Gone(_)) {
            return element;
        }
        let name = self.name();
        let abilities = self.abilities;
        // The handlers do not borrow the slot, because the workspace reads it.
        let on = |act: fn(&mut Workspace, &str, &mut Window, &mut Context<Workspace>)| {
            let (workspace, name) = (self.workspace.clone(), name.clone());
            move |window: &mut Window, cx: &mut App| {
                // Fails when the window is closing.
                drop(workspace.update(cx, |workspace, cx| act(workspace, &name, window, cx)));
            }
        };
        let to = |side: Side| {
            let (workspace, name) = (self.workspace.clone(), name.clone());
            move |window: &mut Window, cx: &mut App| {
                drop(workspace.update(cx, |it, cx| it.move_to(&name, side, window, cx)));
            }
        };
        let resize = |axis: Axis, grows: bool| {
            let (workspace, name) = (self.workspace.clone(), name.clone());
            move |window: &mut Window, cx: &mut App| {
                drop(workspace.update(cx, |it, cx| it.resize(&name, axis, grows, window, cx)));
            }
        };
        let side = abilities.side;
        let (width, height) = abilities.can_change;
        let hide = on(Workspace::hide);
        let close = on(Workspace::close);
        let fill = on(Workspace::fill);
        let next = on(|it, name, window, cx| it.turn(name, true, window, cx));
        let previous = on(|it, name, window, cx| it.turn(name, false, window, cx));
        let (left, right) = (to(Side::Left), to(Side::Right));
        let (down, middle) = (to(Side::Bottom), to(Side::Middle));
        let wider = resize(Axis::Horizontal, true);
        let narrower = resize(Axis::Horizontal, false);
        let taller = resize(Axis::Vertical, true);
        let shorter = resize(Axis::Vertical, false);
        let is_document = self.is_document();
        let own = self.own.clone();
        element
            .key_context("Panel")
            .on_action(move |_: &ShowContextMenu, window, cx| {
                if let Some(slot) = own.upgrade() {
                    let at = slot.read(cx).menu_at;
                    Self::open_menu(&slot, at, window, cx);
                }
            })
            .when(is_document, |this| {
                this.key_context(DOCUMENT_CONTEXT)
                    .on_action(move |_: &CloseTab, window, cx| close(window, cx))
            })
            .when(!is_document, |this| {
                this.on_action(move |_: &Hide, window, cx| hide(window, cx))
            })
            .on_action(move |_: &FillWindow, window, cx| fill(window, cx))
            .when(abilities.has_neighbours, |this| {
                this.on_action(move |_: &NextTab, window, cx| next(window, cx))
                    .on_action(move |_: &PreviousTab, window, cx| previous(window, cx))
            })
            .when(side != Some(Side::Left), |this| {
                this.on_action(move |_: &MoveLeft, window, cx| left(window, cx))
            })
            .when(side != Some(Side::Right), |this| {
                this.on_action(move |_: &MoveRight, window, cx| right(window, cx))
            })
            .when(side != Some(Side::Bottom), |this| {
                this.on_action(move |_: &MoveDown, window, cx| down(window, cx))
            })
            .when(side != Some(Side::Middle), |this| {
                this.on_action(move |_: &MoveToMiddle, window, cx| middle(window, cx))
            })
            .when(width, |this| {
                this.on_action(move |_: &Wider, window, cx| wider(window, cx))
                    .on_action(move |_: &Narrower, window, cx| narrower(window, cx))
            })
            .when(height, |this| {
                this.on_action(move |_: &Taller, window, cx| taller(window, cx))
                    .on_action(move |_: &Shorter, window, cx| shorter(window, cx))
            })
    }
}

impl Render for Slot {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focus = self.focus_handle(cx);
        let base = div()
            .id("panel")
            .test_support()
            .size_full()
            .track_focus(&focus)
            .bg(cx.theme().background)
            .children(self.content.as_ref().map(|content| content.view.clone()));
        let Some(title) = self.title_in_tabs() else {
            return base;
        };
        self.handle(base)
            .role(Role::TabPanel)
            .aria_label(title)
            .border_1()
            .border_color(cx.theme().transparent)
            .focus_visible(|style| style.border_color(cx.theme().ring))
    }
}
