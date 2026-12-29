// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::backtrace::Backtrace;
use std::fmt;
use std::time::SystemTime;

use crate::About;
use crate::clock::timestamp;
use crate::run::RunId;

/// Something of the program at a fixed place in it.
///
/// Released programs hold no names of functions, only addresses, and the system loads the
/// program at another place each time. The distance to this one finds the function again.
static FIXED_PLACE: u8 = 0;

/// What a report tells. There is no text of the panic, on purpose.
pub(super) struct Details<'a> {
    pub(super) about: &'a About,
    pub(super) run: &'a RunId,
    pub(super) time: SystemTime,
    pub(super) thread: Option<&'a str>,
    pub(super) place: Option<&'a str>,
    pub(super) backtrace: &'a Backtrace,
}

impl fmt::Display for Details<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Crash report of {}", self.about.program())?;
        writeln!(f)?;
        writeln!(
            f,
            "This file is only on your computer. Nobody has received it."
        )?;
        writeln!(
            f,
            "It leaves out the text of the error, which can hold your work."
        )?;
        writeln!(f)?;
        writeln!(f, "Report format: 1")?;
        writeln!(f, "System: {}", self.about.system)?;
        writeln!(f, "Time: {:.0}", timestamp(self.time))?;
        writeln!(f, "Run: {}", self.run)?;
        writeln!(f, "Thread: {}", self.thread.unwrap_or("without a name"))?;
        writeln!(f, "Place: {}", self.place.unwrap_or("not known"))?;
        writeln!(f, "Address of FIXED_PLACE: {:p}", &raw const FIXED_PLACE)?;
        writeln!(f)?;
        writeln!(f, "Backtrace:")?;
        // The long form has the addresses.
        writeln!(f, "{:#}", self.backtrace)
    }
}
