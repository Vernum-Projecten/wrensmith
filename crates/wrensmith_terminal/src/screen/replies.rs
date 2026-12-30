// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use alacritty_terminal::event::{Event, EventListener};

/// How much the terminal answers before the program takes any of it.
const MOST: usize = 64 * 1024;

/// Collects what the terminal answers to a program, and whether the bell rang.
#[derive(Default)]
pub(super) struct Replies {
    answers: RefCell<Vec<u8>>,
    rang: Cell<bool>,
}

impl Replies {
    /// Adds an answer. One that has no room is lost, as after a program that asks without end.
    pub(super) fn write(&self, answer: &str) {
        let mut answers = self.answers.borrow_mut();
        if answers.len().saturating_add(answer.len()) <= MOST {
            answers.extend_from_slice(answer.as_bytes());
        }
    }

    pub(super) fn ring(&self) {
        self.rang.set(true);
    }

    pub(super) fn take(&self) -> Vec<u8> {
        self.answers.take()
    }

    pub(super) fn take_bell(&self) -> bool {
        self.rang.take()
    }
}

/// Hears what `alacritty_terminal` wants.
///
/// Its own answers hold only numbers. The other events ask for something that a program does not
/// get, or that this crate answers itself.
#[derive(Clone, Default)]
pub(super) struct Listener(pub(super) Rc<Replies>);

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        match event {
            Event::PtyWrite(answer) => self.0.write(&answer),
            Event::Bell => self.0.ring(),
            _ => {}
        }
    }
}
