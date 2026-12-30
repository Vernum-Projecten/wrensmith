// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Draws a frame of the screen with GPUI, one sign in each cell.
//!
//! - `cells`: how large a cell is, and which one lies under the mouse
//! - `grid`: the element with the frame, the cursor and the text that is not written yet
//! - `lines`: lines under and through text
//! - `shapes`: blocks and lines that have to touch the next cell
//! - `signs`: letters, wide signs and emoji

mod cells;
mod grid;
mod lines;
mod shapes;
mod signs;

pub(crate) use cells::{Cells, many, whole};
pub(crate) use grid::Grid;
