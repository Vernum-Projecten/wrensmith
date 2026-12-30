// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::io;
use std::time::Instant;

use rustix::process::{Pid, Signal, kill_process};

use super::table::{Mark, Row, Table};

/// Says how hard to push.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Force {
    /// Ask. A program can save its work first.
    Ask,
    /// Say that the terminal is gone. A stopped program has to go on to hear it.
    /// <https://pubs.opengroup.org/onlinepubs/9799919799/basedefs/V1_chap11.html>
    HangUp,
    /// The system ends the process. It cannot refuse.
    End,
}

/// Knows which processes belong to one program that we started.
///
/// The program leads a session of its own. Everything in that session is ours, and so is every
/// child of ours, also when it made a session for itself.
///
/// The system does not hand out the number of a session while one of its processes is there,
/// also one that ended and was not collected. So as long as nobody collects the program, its
/// session is ours. After that, it is ours while one process is in it that we saw before.
#[derive(Clone, Debug)]
pub(crate) struct Kin {
    session: u32,
    /// The program was not collected when we last heard of it, so nobody else has its number.
    held: bool,
    known: BTreeSet<Mark>,
    /// When the list was read that `known` comes from.
    read_at: Option<Instant>,
}

impl Kin {
    pub(crate) fn new(session: u32, held: bool, known: impl IntoIterator<Item = Mark>) -> Self {
        Self {
            session,
            held,
            known: known.into_iter().collect(),
            read_at: None,
        }
    }

    pub(crate) fn session(&self) -> u32 {
        self.session
    }

    pub(crate) fn is_held(&self) -> bool {
        self.held
    }

    pub(crate) fn known(&self) -> impl Iterator<Item = Mark> {
        self.known.iter().copied()
    }

    /// Notes that the program was collected, so that its number is free again.
    pub(crate) fn let_go(&mut self) {
        self.held = false;
    }

    /// Finds the living processes of this program, and remembers them.
    pub(super) fn update(&mut self, table: &[Row]) {
        let mut ours: BTreeSet<Mark> = table
            .iter()
            .map(|row| row.mark)
            .filter(|mark| self.known.contains(mark))
            .collect();
        let mut sessions = BTreeSet::new();
        // A stranger with the number of the program means that the whole session is gone.
        let taken_over = !self.known.is_empty()
            && table
                .iter()
                .any(|row| row.mark.id == self.session && !self.known.contains(&row.mark));
        if self.held && !taken_over {
            sessions.insert(self.session);
        }
        loop {
            let ids: BTreeSet<u32> = ours.iter().map(|mark| mark.id).collect();
            for row in table.iter().filter(|row| ours.contains(&row.mark)) {
                // Either the program's own session, or one that a child of it leads.
                if row.session == self.session || ids.contains(&row.session) {
                    sessions.insert(row.session);
                }
            }
            let before = ours.len();
            ours.extend(
                table
                    .iter()
                    .filter(|row| sessions.contains(&row.session) || ids.contains(&row.parent))
                    .map(|row| row.mark),
            );
            if ours.len() == before {
                break;
            }
        }
        self.known = ours;
    }

    /// Finds the living processes of this program in a list that serves more programs.
    ///
    /// A list that is older than what is known would lose a process, so it is not used.
    pub(crate) fn update_from(&mut self, table: &Table) {
        if self.read_at.is_none_or(|last| last < table.read_at) {
            self.read_at = Some(table.read_at);
            self.update(&table.rows);
        }
    }

    /// Finds the living processes of this program, and says whether there are any.
    pub(crate) fn look(&mut self) -> io::Result<bool> {
        self.look_since(Instant::now())
    }

    /// Does the same with a list of all processes that is not older than a moment.
    pub(crate) fn look_since(&mut self, moment: Instant) -> io::Result<bool> {
        self.update_from(&super::table::since(moment)?);
        if self.known.is_empty() {
            // The system reads its list one process at a time. One that starts another and
            // ends in the meantime can hide both, and hardly does it twice.
            self.update_from(&super::table::since(Instant::now())?);
        }
        Ok(!self.known.is_empty())
    }

    /// Sends a signal to every living process of this program.
    ///
    /// The table is read right before it, so each number still belongs to the same process.
    pub(crate) fn signal(&mut self, force: Force) -> io::Result<()> {
        self.look()?;
        let signals: &[Signal] = match force {
            Force::Ask => &[Signal::TERM],
            Force::HangUp => &[Signal::HUP, Signal::CONT],
            Force::End => &[Signal::KILL],
        };
        for mark in &self.known {
            let Some(pid) = i32::try_from(mark.id).ok().and_then(Pid::from_raw) else {
                continue;
            };
            for signal in signals {
                match kill_process(pid, *signal) {
                    Ok(()) | Err(rustix::io::Errno::SRCH) => {}
                    Err(error) => tracing::warn!(id = mark.id, %error, "a process cannot be ended"),
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn row(id: u32, started: u64, parent: u32, session: u32) -> Row {
        Row {
            mark: Mark { id, started },
            parent,
            session,
        }
    }

    fn ids(kin: &Kin) -> Vec<u32> {
        kin.known().map(|mark| mark.id).collect()
    }

    const APP: u32 = 10;
    const PROGRAM: Mark = Mark {
        id: 20,
        started: 100,
    };

    #[test]
    fn children_and_their_children_belong_to_the_program_and_others_do_not() {
        let mut kin = Kin::new(20, true, [PROGRAM]);
        kin.update(&[
            row(APP, 1, 1, APP),
            row(20, 100, APP, 20),
            row(21, 101, 20, 20),
            row(22, 102, 21, 22),
            row(23, 103, 1, 22),
            row(24, 104, 1, 20),
            row(30, 90, APP, 30),
            row(31, 91, 1, 31),
        ]);
        assert_eq!(ids(&kin), [20, 21, 22, 23, 24]);
    }

    #[test]
    fn a_child_stays_known_after_the_program_ended() {
        let mut kin = Kin::new(20, true, [PROGRAM]);
        kin.update(&[row(20, 100, APP, 20), row(21, 101, 20, 20)]);
        kin.let_go();
        kin.update(&[row(21, 101, 1, 20), row(25, 110, 1, 20)]);
        assert_eq!(ids(&kin), [21, 25]);
    }

    #[test]
    fn a_new_program_with_the_same_number_is_a_stranger() {
        for held in [true, false] {
            let mut kin = Kin::new(20, held, [PROGRAM]);
            kin.update(&[row(20, 500, 1, 20), row(21, 501, 20, 20)]);
            assert_eq!(ids(&kin), [0; 0]);
        }
    }

    #[test]
    fn a_list_from_before_is_not_used() {
        let begin = Instant::now();
        let mut kin = Kin::new(20, true, [PROGRAM]);
        let later = begin + std::time::Duration::from_secs(1);
        kin.update_from(&Table {
            rows: [row(20, 100, APP, 20), row(21, 101, 20, 20)].into(),
            read_at: later,
        });
        kin.update_from(&Table {
            rows: [].into(),
            read_at: begin,
        });
        assert_eq!(ids(&kin), [20, 21]);
    }

    #[test]
    fn a_session_that_is_held_can_hand_over_to_a_process_that_nobody_saw() {
        let mut kin = Kin::new(20, true, [PROGRAM]);
        kin.update(&[row(21, 101, 1, 20)]);
        kin.update(&[row(22, 102, 1, 20)]);
        assert_eq!(ids(&kin), [22]);
    }

    #[test]
    fn children_are_found_when_the_program_just_died() {
        let mut kin = Kin::new(20, true, [PROGRAM]);
        kin.update(&[row(21, 101, 1, 20)]);
        assert_eq!(ids(&kin), [21]);
    }

    proptest! {
        #[test]
        fn a_process_without_a_tie_to_ours_is_never_taken(
            others in prop::collection::vec((30_u32..60, 0_u64..5, 25_u32..60, 25_u32..60), 0..40),
        ) {
            let mut table: Vec<Row> = others.iter().map(|(id, at, parent, session)| row(*id, *at, *parent, *session)).collect();
            table.push(row(20, 100, APP, 20));
            table.push(row(21, 101, 20, 20));
            let mut kin = Kin::new(20, true, [PROGRAM]);
            kin.update(&table);
            prop_assert_eq!(ids(&kin), [20, 21]);
        }
    }
}
