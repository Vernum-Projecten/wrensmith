// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::{fs, io};

use wrensmith_process::Word;
use wrensmith_project::Foreign;

use crate::problem::GitError;
use crate::repository::Repository;
use crate::run::{Order, Watch};
use crate::state::waits_in_the_index;

/// A message that Git proposes is short. More than this is no message.
const LONGEST_MESSAGE: u64 = 1024 * 1024;

/// What Git writes above the names of the files with a conflict, behind the sign of a comment.
const NAMES: &str = " Conflicts:";
/// With `commit.cleanup = scissors`, Git leaves out everything below this line.
const SCISSORS: &str = " ------------------------ >8 ------------------------";

impl Repository {
    /// Returns the message that Git proposes for the commit that ends a merge, a pick or a revert, or nothing.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::Files`](crate::Problem::Files) when the file with it cannot be read.
    pub fn proposed_message(&self) -> Result<Option<Foreign<String>>, GitError> {
        let text = self.message_of_git()?;
        let text = text.trim();
        Ok((!text.is_empty()).then(|| text.into()))
    }

    /// Makes the commit that ends a pick or a revert, when Git would leave out a part of its message.
    ///
    /// Git takes each line that begins with `#` for a comment then, and stops when nothing else is there. The
    /// author and the day come from the commit that is copied. Says whether it made one.
    pub(crate) fn commit_whole_message(&self, watch: &Watch<'_>) -> Result<bool, GitError> {
        if waits_in_the_index(self, watch)?.is_empty() {
            // Git says itself that nothing is left of it.
            return Ok(false);
        }
        let message = self.message_of_git()?.into_bytes();
        let clean = |words: &[&'static str]| {
            let order = Order::look(words).input(message.clone());
            self.ask(order, watch)
        };
        let whole = clean(&["stripspace"])?;
        if whole.is_empty() || whole == clean(&["stripspace", "--strip-comments"])? {
            return Ok(false);
        }
        let step = match self.commit_at(Word::fixed("CHERRY_PICK_HEAD"), watch)? {
            Some(commit) => Some(commit),
            None => self.commit_at(Word::fixed("REVERT_HEAD"), watch)?,
        };
        let order = Order::work(&["commit", "--quiet", "--file=-", "--cleanup=whitespace"]);
        self.make(order.input(whole), step.as_ref(), watch)?;
        Ok(true)
    }

    fn message_of_git(&self) -> Result<String, GitError> {
        let file = self.inside().join("MERGE_MSG");
        match fs::metadata(&file) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(String::new()),
            Err(error) => return Err(error.into()),
            Ok(file) if file.len() > LONGEST_MESSAGE => return Ok(String::new()),
            Ok(_) => {}
        }
        let text = fs::read(&file)?;
        Ok(without_names(&String::from_utf8_lossy(&text)))
    }
}

/// Leaves out what Git adds below a message. A line of the person that begins with `#` stays.
fn without_names(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let is_of_git = |at: usize, line: &str| {
        if line.ends_with(SCISSORS) {
            return true;
        }
        let Some(sign) = line.strip_suffix(NAMES) else {
            return false;
        };
        let rest = lines.iter().skip(at.saturating_add(1));
        let mut rest = rest.filter(|line| !line.is_empty());
        !sign.is_empty() && rest.all(|line| line.starts_with(sign))
    };
    let mine = lines.iter().enumerate();
    let mine = mine.take_while(|&(at, line)| !is_of_git(at, line));
    mine.flat_map(|(_, line)| [*line, "\n"]).collect()
}

#[cfg(test)]
mod tests {
    use super::without_names;

    #[test]
    fn only_the_lines_of_git_go() {
        for (text, mine) in [
            ("#12 repair\n\n# Conflicts:\n#\tone\n", "#12 repair\n\n"),
            ("A\n; Conflicts:\n;\tone\n;\ttwo\n", "A\n"),
            ("A\n# Conflicts:\nand more\n", "A\n# Conflicts:\nand more\n"),
            ("A\n Conflicts:\n", "A\n Conflicts:\n"),
            (
                "A\n# ------------------------ >8 ------------------------\n# Do not\n",
                "A\n",
            ),
            ("", ""),
        ] {
            assert_eq!(without_names(text), mine, "{text}");
        }
    }
}
