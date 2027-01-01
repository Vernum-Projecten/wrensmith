// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;

use super::began::{asks_for_more, step_waits};
use super::file::ChangedFile;
use super::plan::{BEGUN, Step, TO_CHANGE, number, steps_in, text, whole};
use super::waits::is_shortened;
use crate::problem::GitError;
use crate::repository::Repository;
use crate::run::{Order, Watch};

/// Returns the message for a commit that a `squash` or `fixup` joins, when Git would leave out a part of it.
///
/// After a conflict, and for each `squash`, Git takes a line that begins with `#` for a comment, and stops when
/// nothing else is there. It goes on when somebody changed the commit before (`git commit --amend`), so the app does that.
/// <https://git-scm.com/docs/git-rebase#_interactive_mode>
///
/// `is_certain` means that the person said that the index has the step.
pub(crate) fn joined_message(
    repository: &Repository,
    files: &[ChangedFile],
    is_certain: bool,
    watch: &Watch<'_>,
) -> Result<Option<Vec<u8>>, GitError> {
    let steps = steps_in(&text(repository, BEGUN).unwrap_or_default());
    let is_ours = steps.last().is_some_and(Step::joins)
        && number(repository, TO_CHANGE).is_some()
        && number(repository, TO_CHANGE) == repository.last(watch)?
        && !asks_for_more(repository)
        && (is_certain || step_waits(repository, files, watch)?);
    if !is_ours {
        return Ok(None);
    }
    // Git has this file as long as no step brought a message of its own.
    let message = if let Some(message) = text(repository, "rebase-merge/message-fixup") {
        message
    } else {
        let Some(message) = text(repository, "rebase-merge/message-squash") else {
            return Ok(None);
        };
        without_the_words_of_git(&message, &own_lines(repository, &steps, watch)?)
    };
    let message = message.into_bytes();
    let whole = repository.ask(Order::look(&["stripspace"]).input(message.clone()), watch)?;
    Ok(is_shortened(repository, &message, watch)?.then_some(whole))
}

/// Collects the lines of the commits that are joined, from the one that the others go into.
fn own_lines(
    repository: &Repository,
    steps: &[Step],
    watch: &Watch<'_>,
) -> Result<BTreeSet<String>, GitError> {
    let mut lines = BTreeSet::new();
    for step in steps.iter().rev() {
        if let Some(commit) = whole(repository, step, watch)? {
            let order = Order::look(&["show", "--no-patch", "--no-show-signature", "--format=%B"]);
            let message = repository.ask(order.word(commit.word()), watch)?;
            let message = String::from_utf8_lossy(&message);
            lines.extend(message.lines().map(str::to_owned));
        }
        if step.commit.is_some() && !step.joins() {
            break;
        }
    }
    Ok(lines)
}

/// Leaves out the comments of Git. The first line is always one, and shows the sign of a comment.
fn without_the_words_of_git(message: &str, own: &BTreeSet<String>) -> String {
    let sign = message.split(' ').next().unwrap_or_default();
    let is_own = |line: &&str| sign.is_empty() || !line.starts_with(sign) || own.contains(*line);
    let lines = message.lines().filter(is_own);
    lines.flat_map(|line| [line, "\n"]).collect()
}

#[cfg(test)]
mod tests {
    use super::without_the_words_of_git;

    #[test]
    fn the_lines_of_a_person_stay() {
        let message = "# This is a combination of 2 commits.\n# This is the 1st commit message:\n\n\
                       #12 repair\n\n# This is the commit message #2:\n\n#13 more\nand a text\n";
        let own = ["#12 repair", "#13 more", "and a text"].map(str::to_owned);
        let left = without_the_words_of_git(message, &own.into());
        assert_eq!(left, "\n#12 repair\n\n\n#13 more\nand a text\n");
    }
}
