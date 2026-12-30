// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

/// Is a group of processes that had the keyboard, such as a shell or a tool.
#[derive(Debug)]
struct Group {
    /// `None` where the system does not tell, as on Windows. All programs are one group then.
    id: Option<u32>,
    /// The person sent it something that can start a command.
    was_told: bool,
    /// It said itself that it can tell pasted text from typed text.
    knows_pasting: bool,
}

/// Knows which programs really can tell pasted text from typed text.
///
/// A program says so with a sequence, and a file that `cat` shows can hold the same one. The shell
/// that comes back after `cat` may not know it, and would run each pasted line. So the sequence only
/// counts for the group that has the keyboard, and only when that group did not yet hear a command
/// whose output this could be. A shell that knows pasting says so before its first prompt, and a tool
/// when it starts.
#[derive(Debug, Default)]
pub(super) struct Pasting {
    /// The groups that had the keyboard, each started from the one before it.
    groups: Vec<Group>,
}

impl Pasting {
    /// Hears which group has the keyboard now.
    pub(super) fn sees(&mut self, id: Option<u32>) {
        if let Some(at) = self.groups.iter().position(|group| group.id == id) {
            // Those that were started from it are over, or they stopped and begin anew.
            self.groups.truncate(at.saturating_add(1));
        } else {
            self.groups.push(Group {
                id,
                was_told: false,
                knows_pasting: false,
            });
        }
    }

    /// Hears what goes to the program from the person.
    pub(super) fn tells(&mut self, bytes: &[u8]) {
        if bytes.iter().copied().any(can_start_a_command) {
            for group in &mut self.groups {
                group.was_told = true;
            }
        }
    }

    /// Hears that something wrote the sequence.
    pub(super) fn is_asked_for(&mut self) {
        if let Some(group) = self.groups.last_mut() {
            group.knows_pasting |= !group.was_told;
        }
    }

    /// Says whether it is certain that the group with the keyboard knows pasting.
    pub(super) fn is_known(&self) -> bool {
        self.groups.last().is_some_and(|group| group.knows_pasting)
    }
}

/// Letters, the arrow keys and what corrects a line start nothing.
fn can_start_a_command(byte: u8) -> bool {
    byte.is_ascii_control() && !matches!(byte, b'\t' | 0x08 | 0x1b | 0x7f)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHELL: Option<u32> = Some(10);
    const OTHER: Option<u32> = Some(20);

    fn after(id: Option<u32>) -> Pasting {
        let mut pasting = Pasting::default();
        pasting.sees(id);
        pasting
    }

    #[test]
    fn a_shell_that_says_it_first_is_believed_from_then_on() {
        let mut shell = after(SHELL);
        assert!(!shell.is_known());
        shell.is_asked_for();
        shell.tells(b"ls\r");
        shell.sees(OTHER);
        assert!(!shell.is_known());
        shell.sees(SHELL);
        assert!(shell.is_known());
    }

    /// Nobody can see when a short command ran, so the shell gets no trust from its output.
    #[test]
    fn a_file_that_is_shown_says_nothing_about_the_shell() {
        for was_seen in [false, true] {
            let mut shell = after(SHELL);
            shell.tells(b"cat evil.txt\r");
            if was_seen {
                shell.sees(OTHER);
                shell.is_asked_for();
            }
            shell.sees(SHELL);
            shell.is_asked_for();
            assert!(!shell.is_known());
        }
    }

    #[test]
    fn a_tool_that_a_shell_starts_is_believed_until_it_leaves() {
        let mut shell = after(SHELL);
        shell.tells(b"tool\r");
        shell.sees(OTHER);
        shell.is_asked_for();
        assert!(shell.is_known());
        shell.tells(b"\x1b[200~a\rb\x1b[201~\r");
        assert!(shell.is_known());
        shell.sees(SHELL);
        assert!(!shell.is_known());
        // Another one with the same number has to say it itself.
        shell.sees(OTHER);
        assert!(!shell.is_known());
    }

    /// Windows does not tell who has the keyboard.
    #[test]
    fn without_a_number_only_the_first_program_is_believed() {
        let mut tool = after(None);
        tool.tells(b"abc\t\x7f\x1b[A");
        tool.is_asked_for();
        assert!(tool.is_known());
        let mut shell = after(None);
        shell.tells(b"tool\r");
        shell.sees(None);
        shell.is_asked_for();
        assert!(!shell.is_known());
    }
}
