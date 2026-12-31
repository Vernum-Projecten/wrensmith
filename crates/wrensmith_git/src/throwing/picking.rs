// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use wrensmith_process::Word;
use wrensmith_project::Foreign;

use crate::problem::GitError;
use crate::repository::Repository;
use crate::run::{Order, Watch};
use crate::state::Step;

/// Where Git keeps the options of the command that copies or undoes several commits.
const OPTIONS: &str = "sequencer/opts";

/// Returns the command that copies or undoes one commit, with the same options as those before.
///
/// Nothing comes back for an option that we do not know, and for `--no-commit`, where no commit tells
/// what is done. <https://git-scm.com/docs/git-cherry-pick>
pub(super) fn picking(
    repository: &Repository,
    step: &Step,
    watch: &Watch<'_>,
) -> Result<Option<Order>, GitError> {
    let what = if step.undoes() {
        "revert"
    } else {
        "cherry-pick"
    };
    let mut order = Order::work(&[what]);
    let file = repository.inside().join(OPTIONS);
    if file.exists() {
        let list = Order::look(&["config", "-z", "--list", "--file"]).word(Word::path(&file)?);
        let list = repository.ask(list, watch)?;
        for option in String::from_utf8_lossy(&list).split_terminator('\0') {
            let (name, value) = option.split_once('\n').unwrap_or((option, "true"));
            let Some(words) = words_for(name, value) else {
                return Ok(None);
            };
            order = order.words(words);
        }
    }
    let commit = step.commit.as_ref();
    Ok(commit.map(|commit| order.word(commit.word())))
}

fn words_for(name: &str, value: &str) -> Option<Vec<Word>> {
    let is_on = !matches!(value, "false" | "0" | "no" | "off");
    let when_on = |word| Some(is_on.then(|| Word::fixed(word)).into_iter().collect());
    let with = |front| Some(vec![Word::behind(front, &Foreign::<String>::from(value))]);
    match name {
        // Nobody can edit a message here.
        "options.edit" => Some(Vec::new()),
        "options.no-commit" if !is_on => Some(Vec::new()),
        "options.allow-empty" => when_on("--allow-empty"),
        "options.allow-empty-message" => when_on("--allow-empty-message"),
        "options.keep-redundant-commits" => when_on("--keep-redundant-commits"),
        "options.drop-redundant-commits" => when_on("--empty=drop"),
        "options.signoff" => when_on("--signoff"),
        "options.record-origin" => when_on("-x"),
        "options.allow-ff" => when_on("--ff"),
        "options.allow-rerere-auto" if is_on => when_on("--rerere-autoupdate"),
        "options.allow-rerere-auto" => Some(vec![Word::fixed("--no-rerere-autoupdate")]),
        "options.mainline" => with("--mainline="),
        "options.strategy" => with("--strategy="),
        "options.strategy-option" => with("--strategy-option="),
        "options.gpg-sign" => with("--gpg-sign="),
        "options.default-msg-cleanup" => with("--cleanup="),
        _ => None,
    }
}
