// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::rc::Rc;

use gpui_kit::base::LogicalStyledExt;
use gpui_kit::base::TestSupportExt;
use gpui_kit::component::button::Button;
use gpui_kit::component::dock::{BasePanel, Panel, PanelControl, PanelEvent, PanelState};
use gpui_kit::component::label::Label;
use gpui_kit::component::menu::{DropdownMenu, PopupMenu};
use gpui_kit::component::{ActiveTheme, IconName, Selectable, Sizable, h_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Anchor, App, Axis, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled,
    Subscription, WeakEntity, Window, div,
};

use super::Workspace;
use super::tree::Abilities;
use crate::language::Text;
use crate::layouts::shape;
use crate::panels::documents::{BeforeClose, DOCUMENT_CONTEXT, SetSeen, Shown, Tab};
use crate::panels::{
    CloseTab, Content, FillWindow, Hide, MoveDown, MoveLeft, MoveRight, MoveToMiddle, Narrower,
    NextTab, PanelKind, PreviousTab, Shorter, Side, Taller, Wider,
};
use crate::pieces::{Flat, WithTip};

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

    pub(super) const fn is_unsaved(&self) -> bool {
        self.is_unsaved
    }

    pub(super) const fn is_document(&self) -> bool {
        matches!(self.what, What::Document(_))
    }

    fn title_in_tabs(&self) -> Option<SharedString> {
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

    /// Closing would forget the place of a panel. Hiding keeps it.
    ///
    /// NOTE: gpui-base 1.2.0, `TabGroup::close_panel`: GPUI Kit closes without a question. So a tab
    /// with unsaved work has no cross, and closes with our own command, which asks.
    fn closable(&self, _: &App) -> bool {
        self.is_document() && !self.is_unsaved
    }

    fn dump(&self, _: &App) -> PanelState {
        match &self.what {
            What::Gone(state) => state.clone(),
            What::Panel(_) | What::Document(_) => shape::panel(&self.name(), self.is_shown),
        }
    }
}

impl Panel for Slot {
    fn tab_name(&self, _: &App) -> Option<SharedString> {
        self.title_in_tabs()
    }

    /// Stands beside the pointer while a person carries the panel.
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Label::new(self.title_in_tabs().unwrap_or_default()).id("carried")
    }

    /// Our buttons take the place of this one, because its name is not that of our command.
    fn zoom_control(&self, _: &App) -> Option<PanelControl> {
        None
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }

    /// The buttons at the end of the tabs. The menu button of GPUI Kit has no name for a screen
    /// reader, so both are ours.
    fn title_suffix(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let name = self.name();
        let more = Text::new("panel.more").with(&[("name", &self.title_in_tabs()?)]);
        let is_filling = self.abilities.is_filling;
        // The middle has a button for this, as in the designs. The menu has it for every panel.
        let has_fill = is_filling || self.abilities.side == Some(Side::Middle);
        let (slot, workspace) = (cx.entity().downgrade(), self.workspace.clone());
        let fill = has_fill.then(|| {
            let text = Text::new("panel.fill_window");
            Button::new("fill")
                .icon(if is_filling {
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
        // GPUI Kit has a menu of its own in the bar of a tab that can close.
        let has_menu = is_filling || !self.is_document();
        // GPUI Kit names the button for hidden tabs "more". Two with one name share one menu.
        let menu = Button::new("panel-menu")
            .icon(IconName::Ellipsis)
            .accessibility_label(more.clone())
            .with_tip(more);
        // The palette has the same commands, so the Tab key does not stop here.
        let look = |button: Button| button.xsmall().flat(cx).tab_stop(false);
        Some(
            h_flex()
                .flex_row_dir(cx)
                .gap_1()
                .children(fill.map(look))
                .children(has_menu.then(|| {
                    look(menu)
                        .dropdown_menu(move |menu, _, cx| {
                            let Some(slot) = slot.upgrade() else {
                                return menu;
                            };
                            slot.read(cx).menu(menu, cx)
                        })
                        .anchor(Anchor::TopRight)
                })),
        )
    }

    /// Fills the menu of the tab of a file. GPUI Kit adds the command that closes it, unless it has unsaved work.
    fn dropdown_menu(
        &mut self,
        menu: PopupMenu,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        if self.is_unsaved && !self.abilities.is_filling {
            self.menu(menu, cx)
        } else if self.is_document() {
            self.moves(menu, cx)
        } else {
            menu
        }
    }
}

impl Slot {
    /// Fills the menu with what can be done with the panel.
    fn menu(&self, menu: PopupMenu, cx: &App) -> PopupMenu {
        let menu = self.moves(menu, cx).separator();
        if self.is_document() {
            menu.menu(Text::new("menu.file.close_tab"), Box::new(CloseTab))
        } else {
            menu.menu(Text::new("panel.hide"), Box::new(Hide))
        }
    }

    /// Fills the menu with the places where the panel can go.
    fn moves(&self, menu: PopupMenu, cx: &App) -> PopupMenu {
        let Abilities {
            side: Some(side),
            is_filling,
            ..
        } = self.abilities
        else {
            return menu;
        };
        let menu = menu
            .action_context(self.focus_handle(cx))
            .menu_with_check(
                Text::new("panel.fill_window"),
                is_filling,
                Box::new(FillWindow),
            )
            .separator();
        let moves: [(Side, Text, Box<dyn gpui_kit::Action>); 4] = [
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
        moves
            .into_iter()
            .filter(|(to, ..)| *to != side)
            .fold(menu, |menu, (_, text, action)| menu.menu(text, action))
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
        element
            .key_context("Panel")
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
