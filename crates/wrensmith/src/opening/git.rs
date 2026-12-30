// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The question about Git alone, in a project that is trusted already (GIT-6).
//!
//! A pull or an agent can change what Git starts, and that is no reason to stop a build. The app
//! uses no Git in the project until the person agreed.

use std::path::PathBuf;

use gpui_kit::component::label::Label;
use gpui_kit::component::{ActiveTheme, v_flex};
use gpui_kit::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, div,
};
use wrensmith_project::Foreign;
use wrensmith_project::trust::{GitRefuses, GitTrust, Owner, SettingKind};

use super::look::Asked;
use super::question::setting_words;
use crate::language::Text;
use crate::pieces::{card, command, muted, text};
use crate::project::Git;
use crate::projects::words;
use crate::theme::TextSizes;

/// So many settings stand in the question. The rest is a number.
const MOST_SHOWN: usize = 100;

/// Whether an answer of the person is enough for Git to run.
pub(super) fn can_be_allowed(asked: &Asked) -> bool {
    matches!(&asked.trusted, Some((_, Git::Known(GitTrust::Changed))))
}

pub(super) fn parts(asked: &Asked, cx: &App) -> Vec<AnyElement> {
    let question = &*asked.question;
    if !asked.git_is_known {
        return vec![text("what", Text::new("project.git.no_answer")).into_any_element()];
    }
    if let Some(why) = &question.git_refuses {
        return refuses(why, cx);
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
        .filter(|setting| !is_unreadable || setting.kind == SettingKind::Unreadable)
        .collect();
    let hidden = settings.len().saturating_sub(MOST_SHOWN);
    let rows = settings.into_iter().take(MOST_SHOWN).enumerate();
    let rows = rows.map(|(place, setting)| {
        let (name, says) = setting_words(setting);
        div()
            .id(("setting", place))
            .w_full()
            .min_w_0()
            .child(
                Label::new(name)
                    .id("name")
                    .w_full()
                    .text_small()
                    .font_family(cx.theme().mono_font_family.clone()),
            )
            .child(muted("text", says, cx).text_small())
    });
    let list = v_flex().p_4().gap_3().children(rows);
    let more = u64::try_from(hidden).unwrap_or(u64::MAX);
    let mut parts = vec![
        text("what", what).into_any_element(),
        card(cx).bg_field(cx).child(list).into_any_element(),
    ];
    if hidden > 0 {
        parts.push(muted("more", Text::new("trust.more").count(more, &[]), cx).into_any_element());
    }
    parts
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
