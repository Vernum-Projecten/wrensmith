// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the app says about the settings files, with what to do.

use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::SharedString;
use gpui_kit::component::notification::NotificationType;
use wrensmith_project::Foreign;
use wrensmith_project::settings::{Kind, ValueProblem};

use super::trouble::{Failure, Found, Trouble};
use super::{close, try_again};
use crate::language::Text;
use crate::messages::{Message, Offer, Topic, Words, show_file, words};

/// The most problems that a message names. The file has the others.
const MOST: usize = 3;

/// Returns the message about everything that does not count. There is at least one problem.
pub(super) fn problems(found: Vec<Found>) -> Message {
    let file = found.first().map(|first| first.file.clone());
    let file = file.unwrap_or_default();
    let whole = found.iter().any(|found| found.trouble.is_whole_file());
    let title = if whole {
        Text::new("settings.problem.whole_file")
    } else {
        Text::new("settings.problem.some_settings")
    };
    let mut lines: Vec<Words> = found.iter().take(MOST).map(line).collect();
    if let Some(others) = found.len().checked_sub(MOST).filter(|others| *others > 0) {
        let others = u64::try_from(others).unwrap_or(u64::MAX);
        lines.push(Rc::new(move || {
            Text::new("settings.problem.more").count(others, &[])
        }));
    }
    Message {
        topic: Topic::Settings,
        kind: NotificationType::Warning,
        title: with_file(title, &file),
        lines,
        offers: vec![offer_file(file)],
        on_close: Some(Rc::new(move |cx| close(&found, cx))),
    }
}

/// Returns the message that a broken file made room for a new one.
pub(super) fn set_aside(file: &Path, copy: PathBuf) -> Message {
    let kept = name(&copy);
    Message {
        topic: Topic::Settings,
        kind: NotificationType::Info,
        title: with_file(Text::new("settings.set_aside.title"), file),
        lines: vec![Rc::new(move || {
            Text::new("settings.set_aside.text").with(&[("copy", &kept)])
        })],
        offers: vec![offer_file(copy)],
        on_close: None,
    }
}

/// Returns the message that a choice is not in the file.
pub(super) fn not_saved(file: PathBuf, failure: Failure) -> Message {
    let reason = match failure {
        Failure::Busy => Text::new("settings.not_saved.busy"),
        Failure::ReadOnly => Text::new("settings.not_saved.read_only"),
        Failure::Newer => Text::new("settings.not_saved.newer"),
        Failure::DiskFull => Text::new("settings.not_saved.disk_full"),
        Failure::NotPermitted => Text::new("settings.not_saved.not_permitted"),
        Failure::Broken => Text::new("settings.not_saved.broken"),
        Failure::IsAFolder => Text::new("settings.not_saved.is_a_folder"),
        Failure::NoFolder => Text::new("settings.not_saved.no_folder"),
        Failure::TooLarge => Text::new("settings.not_saved.too_large"),
        Failure::Other => Text::new("settings.not_saved.not_written"),
    };
    let again = Offer {
        id: "try-again",
        name: Text::new("message.try_again"),
        act: Rc::new(try_again),
    };
    let mut lines = vec![with_file(reason, &file)];
    lines.push(words(Text::new("settings.not_saved.until_the_end")));
    let mut offers = vec![offer_file(file)];
    if failure != Failure::Newer {
        offers.insert(0, again);
    }
    Message {
        topic: Topic::NotSaved,
        kind: NotificationType::Error,
        title: words(Text::new("settings.not_saved.title")),
        lines,
        offers,
        on_close: None,
    }
}

fn line(found: &Found) -> Words {
    let trouble = found.trouble.clone();
    Rc::new(move || say(&trouble))
}

pub(super) fn say(trouble: &Trouble) -> SharedString {
    match trouble {
        Trouble::Value(setting, reason, _) => needs(setting, *reason),
        Trouble::Keys(command) => {
            let command = Foreign::<String>::from(command.as_str()).to_string();
            Text::new("settings.needs.keys").with(&[("command", &command)])
        }
        Trouble::NoTexts(language) => {
            Text::new("settings.problem.no_texts").with(&[("language", language)])
        }
        Trouble::Line(line) => {
            Text::new("settings.problem.line").with(&[("line", &line.to_string())])
        }
        Trouble::Broken => Text::new("settings.problem.broken").into(),
        Trouble::Newer => Text::new("settings.problem.newer").into(),
        Trouble::Unreadable(io::ErrorKind::FileTooLarge) => {
            Text::new("settings.problem.too_large").into()
        }
        Trouble::Unreadable(io::ErrorKind::IsADirectory) => {
            Text::new("settings.problem.is_a_folder").into()
        }
        Trouble::Unreadable(io::ErrorKind::NotADirectory) => {
            Text::new("settings.problem.no_folder").into()
        }
        Trouble::Unreadable(io::ErrorKind::PermissionDenied) => {
            Text::new("settings.problem.no_access").into()
        }
        Trouble::Unreadable(_) => Text::new("settings.problem.unreadable").into(),
    }
}

fn needs(setting: &str, reason: ValueProblem) -> SharedString {
    let own = [("setting", setting)];
    match reason {
        ValueProblem::NotOneOf(names) => {
            Text::new("settings.needs.one_of").with(&[own[0], ("names", &names.join(", "))])
        }
        ValueProblem::OutOfRange { lowest, highest } => Text::new("settings.needs.range").with(&[
            own[0],
            ("lowest", &lowest.to_string()),
            ("highest", &highest.to_string()),
        ]),
        ValueProblem::NotAFullPath => Text::new("settings.needs.program").with(&own),
        ValueProblem::NotALanguage => Text::new("settings.needs.language").with(&own),
        ValueProblem::WrongKind(Kind::Switch) => Text::new("settings.needs.switch").with(&own),
        ValueProblem::WrongKind(Kind::WholeNumber) => {
            Text::new("settings.needs.whole_number").with(&own)
        }
        ValueProblem::WrongKind(Kind::Text) => Text::new("settings.needs.text").with(&own),
        ValueProblem::WrongKind(Kind::Table) => Text::new("settings.needs.table").with(&own),
        _ => Text::new("settings.needs.something_else").with(&own),
    }
}

/// Fills in the name of a file. Its folder would be long, and a button shows it.
fn with_file(text: Text, file: &Path) -> Words {
    let name = name(file);
    Rc::new(move || text.with(&[("file", &name)]))
}

fn name(file: &Path) -> String {
    let name = file.file_name().unwrap_or(file.as_os_str());
    name.to_string_lossy().into_owned()
}

fn offer_file(file: PathBuf) -> Offer {
    Offer {
        id: "show-file",
        name: Text::new("message.show_file"),
        act: Rc::new(move |cx| show_file(file.clone(), cx)),
    }
}
