// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::panic;
use std::sync::Arc;

use alacritty_terminal::vte::ansi::CursorShape;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    App, Bounds, Element, ElementId, Entity, FocusHandle, GlobalElementId, InspectorElementId,
    LayoutId, Pixels, SharedString, Style, Window, fill, outline, point, relative,
};

use super::cells::Cells;
use super::signs::{self, Ready};
use super::{lines, shapes};
use crate::look;
use crate::panel::{State, TerminalPanel, TypedText};
use crate::screen::{Cursor, Frame, Place};

/// Draws the screen of a terminal and tells the panel how many cells fit.
pub(crate) struct Grid {
    panel: Entity<TerminalPanel>,
    focus: FocusHandle,
}

impl Grid {
    pub(crate) fn new(panel: Entity<TerminalPanel>, focus: FocusHandle) -> Self {
        Self { panel, focus }
    }
}

/// Is all that is ready to be drawn.
pub(crate) struct Prepared {
    cells: Cells,
    frame: Option<Arc<Frame>>,
    signs: Vec<Ready>,
    /// The sign under a cursor that fills its cell, in the other color.
    under_cursor: Vec<Ready>,
    composing: Option<(Ready, Bounds<Pixels>)>,
    marked: Vec<Place>,
    cursor: Option<Cursor>,
    has_focus: bool,
}

impl Element for Grid {
    type RequestLayoutState = ();
    type PrepaintState = Prepared;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Prepared {
        let cells = Cells::fit(bounds, window, cx);
        self.panel
            .update(cx, |panel, cx| panel.has_room(&cells, window, cx));
        let has_focus = self.focus.is_focused(window) && window.is_window_active();
        let panel = self.panel.read(cx);
        let frame = panel.frame();
        let marked = panel.marked_link().to_vec();
        let composing = panel.composing();
        let cursor = frame
            .as_ref()
            .and_then(|frame| frame.cursor)
            .filter(|cursor| !(cursor.blinks && has_focus && panel.is_cursor_away()))
            .filter(|_| matches!(panel.state(), State::Running));

        let mut signs = Vec::new();
        let mut under_cursor = Vec::new();
        if let Some(frame) = &frame {
            for (line, row) in frame.rows.iter().enumerate().take(cells.lines) {
                signs::shape(row, line, &cells, window, &mut signs);
            }
            if let Some(cursor) = &cursor
                && cursor.shape == CursorShape::Block
                && has_focus
                && let Some(row) = frame.rows.get(cursor.place.line)
            {
                let mut alone = row.clone();
                for (column, cell) in alone.cells.iter_mut().enumerate() {
                    if column == cursor.place.column {
                        cell.ink = cursor.ink;
                    } else if !crate::screen::is_rest(cell.flags) {
                        cell.sign = ' ';
                        cell.marks = None;
                    }
                }
                signs::shape(&alone, cursor.place.line, &cells, window, &mut under_cursor);
            }
        }
        let at = frame.as_ref().and_then(|frame| frame.cursor);
        let composing =
            composing.map(|text| compose(text, at.map(|cursor| cursor.place), &cells, window, cx));
        Prepared {
            cells,
            frame,
            signs,
            under_cursor,
            composing,
            marked,
            cursor,
            has_focus,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        prepared: &mut Prepared,
        window: &mut Window,
        cx: &mut App,
    ) {
        let cells = &prepared.cells;
        window.handle_input(
            &self.focus,
            TypedText::new(self.panel.downgrade(), cells.clone()),
            cx,
        );
        self.panel.update(cx, |panel, _| panel.was_drawn());
        let Some(frame) = &prepared.frame else {
            return;
        };
        window.with_content_mask(Some(gpui_kit::ContentMask { bounds }), |window| {
            paint_grounds(frame, cells, window);
            for ready in &prepared.signs {
                ready.paint(cells, window, cx);
            }
            for (line, row) in frame.rows.iter().enumerate() {
                for (column, cell) in row.cells.iter().enumerate() {
                    if shapes::draws(cell.sign) {
                        let bounds = cells.bounds(Place { line, column }, 1);
                        let ground = look::shown(cell.ground.unwrap_or(frame.ground));
                        let ink = look::shown(cell.ink);
                        shapes::paint(cell.sign, bounds, ink, ground, cells.scale, window);
                    }
                }
                lines::paint(row, line, &prepared.marked, cells, window);
            }
            if let Some(cursor) = &prepared.cursor {
                paint_cursor(cursor, frame, prepared.has_focus, cells, window);
                for ready in &prepared.under_cursor {
                    ready.paint(cells, window, cx);
                }
            }
            if let Some((ready, bounds)) = &prepared.composing {
                window.paint_quad(fill(*bounds, cx.theme().background));
                ready.paint(cells, window, cx);
                let line = shapes::stripe(
                    *bounds,
                    cells.size.height - Pixels::from(2.),
                    Pixels::from(1.),
                );
                window.paint_quad(fill(line, cx.theme().foreground));
            }
        });
    }
}

/// Places the text that an input method has not written yet at the cursor. At the end of a line it
/// moves to the left, so that all of it can be seen.
fn compose(
    text: SharedString,
    at: Option<Place>,
    cells: &Cells,
    window: &Window,
    cx: &App,
) -> (Ready, Bounds<Pixels>) {
    let color = cx.theme().foreground;
    let mut at = cells.corner(at.unwrap_or_default());
    let (_, width) = signs::shape_composing(text.clone(), color, at, cells, window);
    let end = cells.corner(Place {
        line: 0,
        column: cells.columns,
    });
    at.x = at.x.min(end.x - width).max(cells.origin.x);
    let (ready, width) = signs::shape_composing(text, color, at, cells, window);
    let bounds = Bounds::from_corners(at, at + point(width, cells.size.height));
    (ready, bounds)
}

/// Draws what lies behind the signs. Neighbours with one color are one shape, so nothing shows
/// between them.
fn paint_grounds(frame: &Frame, cells: &Cells, window: &mut Window) {
    for (line, row) in frame.rows.iter().enumerate() {
        let mut start = 0;
        while let Some(first) = row.cells.get(start) {
            let count = row
                .cells
                .iter()
                .skip(start)
                .take_while(|cell| cell.ground == first.ground)
                .count()
                .max(1);
            if let Some(ground) = first.ground {
                let bounds = cells.bounds(
                    Place {
                        line,
                        column: start,
                    },
                    count,
                );
                window.paint_quad(fill(bounds, look::shown(ground)));
            }
            start = start.saturating_add(count);
        }
    }
}

/// Draws the cursor. Without the focus it is only an edge, as in every terminal.
fn paint_cursor(
    cursor: &Cursor,
    frame: &Frame,
    has_focus: bool,
    cells: &Cells,
    window: &mut Window,
) {
    let next = Place {
        column: cursor.place.column.saturating_add(1),
        ..cursor.place
    };
    let is_wide = frame
        .rows
        .get(next.line)
        .and_then(|row| row.cells.get(next.column))
        .is_some_and(|cell| crate::screen::is_rest(cell.flags));
    let mut bounds = cells.bounds(cursor.place, if is_wide { 2 } else { 1 });
    let color = look::shown(cursor.color);
    let thick = Pixels::from(2.).max(cells.font_size / 8.);
    match cursor.shape {
        CursorShape::Hidden => {}
        _ if !has_focus => {
            window.paint_quad(outline(bounds, color, gpui_kit::BorderStyle::Solid));
        }
        CursorShape::HollowBlock => {
            window.paint_quad(outline(bounds, color, gpui_kit::BorderStyle::Solid));
        }
        CursorShape::Block => window.paint_quad(fill(bounds, color)),
        CursorShape::Beam => {
            bounds.size.width = thick;
            window.paint_quad(fill(bounds, color));
        }
        CursorShape::Underline => {
            let line = shapes::stripe(bounds, cells.size.height - thick, thick);
            window.paint_quad(fill(line, color));
        }
    }
}
