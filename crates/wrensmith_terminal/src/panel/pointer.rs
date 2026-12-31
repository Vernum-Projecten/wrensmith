// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::time::Duration;

use gpui_kit::component::input::{Copy, Paste, SelectAll};
use gpui_kit::component::native_menu::NativeMenu;
use gpui_kit::{
    Context, Modifiers, ModifiersChangedEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent, Task, Window, point,
};

use super::{Find, ForgetLinesAbove, OpenLink, SelectWithKeyboard, TerminalPanel};
use crate::input::{Button, Mouse, Movement};
use crate::paint::{many, whole};
use crate::running::Command;
use crate::screen::{Place, Unit};
use crate::words::Words;

/// How often lines move while somebody selects past the edge.
const EDGE: Duration = Duration::from_millis(50);

/// Holds what the mouse did, and did not finish.
#[derive(Default)]
pub(super) struct Pointer {
    /// The button that the program heard of, and has to hear of again.
    told: Option<Button>,
    is_selecting: bool,
    last: Option<(Place, bool)>,
    at: Point<Pixels>,
    /// What is left of the wheel after whole lines and columns.
    rest: Point<f32>,
    /// The places of the link under the mouse, while the person holds the key that opens it.
    link: Vec<Place>,
    scrolls: Option<Task<()>>,
}

impl fmt::Debug for Pointer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Pointer")
    }
}

impl Pointer {
    pub(super) fn marked_link(&self) -> &[Place] {
        &self.link
    }

    /// Forgets the link, because other text may stand there now.
    pub(super) fn forget_the_link(&mut self) {
        self.link.clear();
    }
}

impl TerminalPanel {
    fn wants_mouse(&self, modifiers: Modifiers) -> bool {
        !modifiers.shift
            && self
                .frame
                .as_ref()
                .is_some_and(|frame| frame.modes.wants_mouse())
    }

    pub(super) fn pressed(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((place, right)) = self.cells.as_ref().map(|cells| cells.at(event.position)) else {
            return;
        };
        let modifiers = event.modifiers;
        if event.button == MouseButton::Left && modifiers.secondary(cx) {
            let link = self.frame.as_ref().and_then(|frame| frame.link_at(place));
            if let Some((address, _)) = link {
                // The question gets the focus, so this press may not take it.
                window.prevent_default();
                self.ask_to_open(&address, window, cx);
                return;
            }
        }
        window.focus(&self.focus, cx);
        if self.wants_mouse(modifiers) {
            let Some(button) = button(event.button) else {
                return;
            };
            self.pointer.told = Some(button);
            self.pointer.last = Some((place, right));
            self.tell(button, Movement::Pressed, place, modifiers);
            return;
        }
        match event.button {
            MouseButton::Left => {
                self.pointer.is_selecting = true;
                self.pointer.last = Some((place, right));
                let unit = match event.click_count {
                    1 if modifiers.alt => Unit::Columns,
                    1 => Unit::Sign,
                    2 => Unit::Word,
                    _ => Unit::Line,
                };
                let has_selection = self.frame.as_ref().is_some_and(|frame| frame.has_selection);
                self.send(if modifiers.shift && has_selection {
                    Command::SelectTo { at: place, right }
                } else {
                    Command::Select {
                        unit,
                        at: place,
                        right,
                    }
                });
            }
            MouseButton::Right => {
                // The menu gets the focus on Linux, so this press may not take it back.
                window.prevent_default();
                self.menu(event.position, window, cx);
            }
            #[cfg(target_os = "linux")]
            MouseButton::Middle => {
                let text = cx.read_from_primary().and_then(|item| item.text());
                self.paste(text, cx);
            }
            _ => {}
        }
    }

    pub(super) fn released(&mut self, event: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        if let Some(told) = self.pointer.told
            && button(event.button) == Some(told)
            && let Some(cells) = &self.cells
        {
            let (place, _) = cells.at(event.position);
            self.pointer.told = None;
            self.tell(told, Movement::Released, place, event.modifiers);
        }
        if event.button == MouseButton::Left && self.pointer.is_selecting {
            self.pointer.is_selecting = false;
            self.pointer.scrolls = None;
            if cfg!(target_os = "linux") {
                self.send(Command::Copy { is_marked: true });
            }
        }
    }

    pub(super) fn moved(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.pointer.at = event.position;
        self.mark_the_link(event.modifiers, cx);
        let Some((place, right)) = self.cells.as_ref().map(|cells| cells.at(event.position)) else {
            return;
        };
        if self.pointer.is_selecting && event.pressed_button != Some(MouseButton::Left) {
            // The button was released outside the window.
            self.pointer.is_selecting = false;
            self.pointer.scrolls = None;
        }
        if self.pointer.last == Some((place, right)) && !self.pointer.is_selecting {
            return;
        }
        let has_moved = self.pointer.last.is_none_or(|(last, _)| last != place);
        self.pointer.last = Some((place, right));
        if self.pointer.is_selecting {
            self.send(Command::SelectTo { at: place, right });
            self.scroll_at_the_edge(cx);
        } else if has_moved && (self.pointer.told.is_some() || self.wants_mouse(event.modifiers)) {
            let button = self.pointer.told.unwrap_or(Button::None);
            self.tell(button, Movement::Moved, place, event.modifiers);
        }
    }

    pub(super) fn modifiers_changed(
        &mut self,
        event: &ModifiersChangedEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.mark_the_link(event.modifiers, cx);
    }

    /// Draws a line under a link that a click would open.
    fn mark_the_link(&mut self, modifiers: Modifiers, cx: &mut Context<Self>) {
        let is_inside = self.cells.as_ref().is_some_and(|cells| {
            let end = cells.corner(Place {
                line: cells.lines,
                column: cells.columns,
            });
            let at = self.pointer.at;
            at.x >= cells.origin.x && at.y >= cells.origin.y && at.x < end.x && at.y < end.y
        });
        let link = if modifiers.secondary(cx) && is_inside {
            let place = self.cells.as_ref().map(|cells| cells.at(self.pointer.at).0);
            place
                .zip(self.frame.as_ref())
                .and_then(|(place, frame)| frame.link_at(place))
                .map_or_default(|(_, places)| places)
        } else {
            Vec::new()
        };
        if self.pointer.link != link {
            self.pointer.link = link;
            cx.notify();
        }
    }

    /// Moves the lines while somebody selects past the upper or lower edge.
    fn scroll_at_the_edge(&mut self, cx: &mut Context<Self>) {
        let Some(cells) = &self.cells else {
            return;
        };
        let top = cells.origin.y;
        let bottom = top + cells.size.height * many(cells.lines);
        let is_outside = self.pointer.at.y < top || self.pointer.at.y > bottom;
        if !is_outside {
            self.pointer.scrolls = None;
        } else if self.pointer.scrolls.is_none() {
            self.pointer.scrolls = Some(cx.spawn(async move |this, cx| {
                loop {
                    let goes_on = this.update(cx, |this, _| this.scroll_one(top, bottom));
                    if !goes_on.unwrap_or_default() {
                        return;
                    }
                    cx.background_executor().timer(EDGE).await;
                }
            }));
        }
    }

    fn scroll_one(&self, top: Pixels, bottom: Pixels) -> bool {
        let up = self.pointer.at.y < top;
        let down = self.pointer.at.y > bottom;
        if !self.pointer.is_selecting || !(up || down) {
            return false;
        }
        self.send(Command::Scroll(if up { 1 } else { -1 }));
        if let Some((at, right)) = self.pointer.last {
            self.send(Command::SelectTo { at, right });
        }
        true
    }

    pub(super) fn turned(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(cells) = &self.cells else {
            return;
        };
        let turned = match event.delta {
            ScrollDelta::Lines(lines) => lines,
            ScrollDelta::Pixels(pixels) => {
                point(pixels.x / cells.size.width, pixels.y / cells.size.height)
            }
        };
        let sum = self.pointer.rest + turned;
        self.pointer.rest = point(sum.x.fract(), sum.y.fract());
        let signed = |sum: f32| {
            let count = i32::try_from(whole(sum.abs())).unwrap_or(i32::MAX);
            if sum > 0. {
                count
            } else {
                count.saturating_neg()
            }
        };
        let (lines, columns) = (signed(sum.y), signed(sum.x));
        let (at, _) = cells.at(event.position);
        cx.stop_propagation();
        if lines != 0 || columns != 0 {
            self.send(Command::Wheel {
                lines,
                columns,
                at,
                with: event.modifiers,
            });
        }
    }

    fn tell(&self, button: Button, movement: Movement, place: Place, modifiers: Modifiers) {
        self.send(Command::Mouse(Mouse {
            button,
            movement,
            place,
            modifiers,
        }));
    }

    fn menu(&self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let frame = self.frame.as_ref();
        let has_selection = frame.is_some_and(|frame| frame.has_selection);
        let can_open = frame.is_some_and(|frame| !frame.addresses().is_empty());
        let has_lines = frame.is_some_and(|frame| frame.above > 0);
        let runs = matches!(self.state, super::State::Running);
        NativeMenu::new()
            .menu_with_disabled(
                Words::new("terminal.menu.copy"),
                !has_selection,
                Box::new(Copy),
            )
            .menu_with_disabled(Words::new("terminal.menu.paste"), !runs, Box::new(Paste))
            .menu(Words::new("terminal.menu.select_all"), Box::new(SelectAll))
            .menu(
                Words::new("terminal.menu.mark"),
                Box::new(SelectWithKeyboard),
            )
            .separator()
            .menu(Words::new("terminal.menu.find"), Box::new(Find))
            .menu_with_disabled(
                Words::new("terminal.menu.open_link"),
                !can_open,
                Box::new(OpenLink),
            )
            .separator()
            .menu_with_disabled(
                Words::new("terminal.menu.forget"),
                !has_lines,
                Box::new(ForgetLinesAbove),
            )
            .show(at, window, cx);
    }
}

fn button(button: MouseButton) -> Option<Button> {
    match button {
        MouseButton::Left => Some(Button::Left),
        MouseButton::Middle => Some(Button::Middle),
        MouseButton::Right => Some(Button::Right),
        MouseButton::Navigate(_) => None,
    }
}
