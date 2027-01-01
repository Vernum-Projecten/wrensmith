// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The question about Git alone, in a project that is trusted already (GIT-6).
//!
//! A pull or an agent can change what Git starts, and that is no reason to stop a build. The app
//! uses no Git in the project until the person agreed.

use std::path::PathBuf;

use gpui_kit::{AnyElement, App, Entity, IntoElement, ParentElement, SharedString};
use wrensmith_project::Foreign;
use wrensmith_project::trust::{GitRefuses, GitTrust, Owner, ProgramSetting, SettingKind};

use super::look::Asked;
use super::question::{Row, setting, sorted};
use super::{Opening, details};
use crate::language::Text;
use crate::pieces::{card, command, muted, text};
use crate::project::Git;
use crate::projects::words;
use crate::theme::TextSizes;

/// Whether an answer of the person is enough for Git to run.
pub(super) fn can_be_allowed(asked: &Asked) -> bool {
    matches!(&asked.trusted, Some((_, Git::Known(GitTrust::Changed))))
}

/// Whether the time for the look was all that was missing. No file is broken then, so none is named.
fn is_only_late(asked: &Asked) -> bool {
    let question = &*asked.question;
    let settings = question.git_settings.iter();
    let mut unknown = settings.filter(|setting| setting.kind.is_unknown());
    asked.git_is_known
        && question.git_refuses.is_none()
        && !can_be_allowed(asked)
        && unknown.next().is_some_and(is_late)
        && unknown.all(is_late)
}

fn is_late(setting: &ProgramSetting) -> bool {
    setting.kind == SettingKind::NotReached
}

pub(super) fn title(asked: &Asked) -> SharedString {
    if is_only_late(asked) {
        Text::new("trust.git.late_title").into()
    } else {
        Text::new("trust.git.title").into()
    }
}

pub(super) fn parts(
    asked: &Asked,
    pages: usize,
    opening: &Entity<Opening>,
    cx: &App,
) -> Vec<AnyElement> {
    let question = &*asked.question;
    if !asked.git_is_known {
        return vec![text("what", Text::new("project.git.no_answer")).into_any_element()];
    }
    if let Some(why) = &question.git_refuses {
        return refuses(why, cx);
    }
    if is_only_late(asked) {
        return vec![text("what", Text::new("trust.git.late")).into_any_element()];
    }
    let is_unreadable = !can_be_allowed(asked);
    let what = if is_unreadable {
        Text::new("trust.git.unreadable")
    } else {
        Text::new("trust.git.what")
    };
    let settings = question.git_settings.iter();
    // When a file stops everything, only that one helps the person.
    let settings: Vec<_> = settings
        .filter(|setting| !is_unreadable || setting.kind.is_unknown() && !is_late(setting))
        .collect();
    let settings = sorted(settings).into_iter().map(setting).collect();
    let list = details::draw(settings, Row::GitAlone, pages, opening, cx);
    vec![
        text("what", what).into_any_element(),
        card(cx).bg_field(cx).child(list).into_any_element(),
    ]
}

/// Shows why Git itself does not work in the repository, and what the person can do.
fn refuses(why: &GitRefuses, cx: &App) -> Vec<AnyElement> {
    let mut parts = vec![text("what", refuses_words(why)).into_any_element()];
    let GitRefuses::AnotherOwner(stranger) = why else {
        parts.push(text("way", Text::new("trust.git.bare_way")).into_any_element());
        return parts;
    };
    match stranger.command() {
        Some(line) => {
            parts.push(text("way", Text::new("trust.git.allow_with")).into_any_element());
            parts.push(command("allow", 0, line, cx));
            parts
                .push(muted("only", Text::new("trust.git.only_when_known"), cx).into_any_element());
        }
        // The name has a sign that means something else in a shell, so no line is safe to copy.
        None => parts.push(text("way", Text::new("trust.git.allow_in_words")).into_any_element()),
    }
    parts
}

/// Says why Git does not work in the repository, and whose it is.
pub(super) fn refuses_words(why: &GitRefuses) -> SharedString {
    match why {
        GitRefuses::BareRepository => Text::new("trust.git.bare").into(),
        GitRefuses::AnotherOwner(stranger) => owner_words(&stranger.path, &stranger.owner),
    }
}

fn owner_words(path: &Foreign<PathBuf>, owner: &Owner) -> SharedString {
    let folder = words::folder(path.raw(), None);
    let folder = ("folder", folder.as_ref());
    match owner {
        Owner::Named(name) => {
            Text::new("trust.git.owner_named").with(&[folder, ("name", &name.to_string())])
        }
        Owner::Number(number) => {
            Text::new("trust.git.owner_number").with(&[folder, ("number", &number.to_string())])
        }
        Owner::NotKept => Text::new("trust.git.owner_not_kept").with(&[folder]),
        Owner::Elsewhere => Text::new("trust.git.owner_elsewhere").with(&[folder]),
        Owner::NotTold => Text::new("trust.git.owner_not_told").with(&[folder]),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    use wrensmith_project::Foreign;
    use wrensmith_project::trust::Owner;

    use super::owner_words;

    #[test]
    fn each_owner_of_a_repository_has_words_of_its_own() {
        let owners = [
            Owner::Named("bob".to_owned().into()),
            Owner::Number(501),
            Owner::NotKept,
            Owner::Elsewhere,
            Owner::NotTold,
        ];
        let words: BTreeSet<_> = owners
            .iter()
            .map(|owner| owner_words(&Foreign::from(PathBuf::from("/srv/game")), owner))
            .collect();
        assert_eq!(words.len(), owners.len());
        assert!(words.iter().all(|words| words.contains("/srv/game")));
        assert!(words.iter().any(|words| words.contains("bob")));
    }
}
