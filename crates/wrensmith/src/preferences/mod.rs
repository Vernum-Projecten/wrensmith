// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The settings of the person in the app: the look and the language.
//!
//! The files are read once before the first window, so that its first frame is right. After
//! that every read and every save is a job in the background. A choice counts at once. It
//! stays until the file has it, also when saving fails, and then a message says so.

mod job;
mod language;
mod messages;
#[cfg(test)]
mod tests;
mod trouble;
mod values;
mod watch;

use std::collections::BTreeMap;
use std::sync::Arc;

use gpui_kit::{App, AppContext, BorrowAppContext, Context, Global, Subscription, Task, Window};
use wrensmith_project::Folders;
use wrensmith_project::settings::{Settings, SettingsFiles};

use crate::theme::{self, Look};
use job::{Files, Round};
use trouble::{Found, Reading};
use values::{Edit, Name, Values};

/// What the files said before the first window opened.
pub(crate) struct Before {
    files: Arc<Files>,
    settings: Settings,
}

impl Before {
    /// Reads the files. Only the start may call it, because it waits for the disk.
    pub(crate) fn read(folders: &Folders) -> Self {
        let files = SettingsFiles::new(folders);
        // TODO(#88): read the levels of the project in the window too.
        let settings = files.read(None);
        Self {
            files: Arc::new(Files::new(files, folders.settings().to_owned())),
            settings,
        }
    }
}

/// How far a choice is that the file does not have yet.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Saving {
    Waiting,
    /// A message says so, and the choice counts until the app ends.
    Failed,
}

/// The settings of the app while it runs.
struct Preferences {
    files: Arc<Files>,
    /// What the files said last.
    values: Values,
    /// What the file said when it could last be used. Only a difference with this is a change
    /// by someone.
    usable: Option<Values>,
    /// What the person chose and the file does not have yet.
    choices: BTreeMap<Name, (Edit, Saving)>,
    /// What was wrong at the last look.
    found: Vec<Found>,
    /// The part of it that the person has read, because they closed the message.
    closed: Vec<Found>,
    /// The job in the background, of which there is one at a time.
    job: Option<Task<()>>,
    /// Something changed after that job began.
    again: bool,
    /// Follows changes by other programs, until the app is gone.
    _follows: Task<()>,
}

impl Global for Preferences {}

impl Preferences {
    /// Returns what counts now: the files, and on top the choices that they do not have yet.
    fn current(&self) -> Values {
        let mut values = self.values.clone();
        for (edit, _) in self.choices.values() {
            edit.apply(&mut values);
        }
        values
    }
}

/// Shows what the files said, before the first window opens, and follows them from now on.
pub(crate) fn connect(before: Before, cx: &mut App) {
    let (values, found) = trouble::sort(&before.settings);
    let reading = Reading::of(&found, &before.files.file());
    let follows = follow(Arc::clone(&before.files), cx);
    cx.set_global(Preferences {
        files: before.files,
        usable: (reading == Reading::Whole).then(|| values.clone()),
        values,
        choices: BTreeMap::new(),
        found: Vec::new(),
        closed: Vec::new(),
        job: None,
        again: false,
        _follows: follows,
    });
    apply(cx);
    tell(found, cx);
}

/// Shows the look and the language of the files, and changes nothing. For a process that
/// only has something to say and ends.
pub(crate) fn show(before: &Before, cx: &mut App) {
    let (values, _) = trouble::sort(&before.settings);
    show_values(&values, cx);
}

/// Changes the look as the person chose, and saves the choice.
pub(crate) fn choose(look: Look, cx: &mut App) {
    let old = theme::look(cx);
    theme::set_look(look, cx);
    // A test and an example show windows without any files.
    if !cx.has_global::<Preferences>() {
        return;
    }
    let edits = values::changes(old, look);
    if edits.is_empty() {
        return;
    }
    cx.update_global(|this: &mut Preferences, _| {
        for edit in edits {
            this.choices.insert(edit.name(), (edit, Saving::Waiting));
            this.files.wanted.add(edit);
        }
    });
    start_job(cx);
}

/// Tries to save every choice again that could not be saved.
fn try_again(cx: &mut App) {
    cx.update_global(|this: &mut Preferences, _| {
        for (edit, saving) in this.choices.values_mut() {
            if *saving == Saving::Failed {
                *saving = Saving::Waiting;
                this.files.wanted.add(*edit);
            }
        }
    });
    crate::messages::withdraw(crate::messages::Topic::NotSaved, cx);
    start_job(cx);
}

/// Reads the files again when a person comes back to a window.
///
/// This finds what no message of the system tells, such as a change on a network drive.
pub(crate) fn look_again_with<V: 'static>(
    window: &mut Window,
    cx: &mut Context<V>,
) -> Subscription {
    let mut was_active = window.is_window_active();
    cx.observe_window_activation(window, move |_, window, cx| {
        let active = window.is_window_active();
        if active && !was_active {
            look_again(cx);
        }
        was_active = active;
    })
}

fn look_again(cx: &mut App) {
    if cx.has_global::<Preferences>() {
        start_job(cx);
    }
}

/// Saves and reads in the background. While a job is busy, one more follows it.
fn start_job(cx: &mut App) {
    let this = cx.global_mut::<Preferences>();
    if this.job.is_some() {
        this.again = true;
        return;
    }
    let files = Arc::clone(&this.files);
    let round = cx.background_spawn(async move { files.work() });
    let job = cx.spawn(async move |cx| {
        let round = round.await;
        cx.update(|cx| finish(round, cx));
    });
    cx.global_mut::<Preferences>().job = Some(job);
}

/// Takes over what a job did and found.
fn finish(round: Round, cx: &mut App) {
    let Round {
        values,
        found,
        reading,
        saved,
        failed,
        set_aside,
    } = round;
    let this = cx.global_mut::<Preferences>();
    if let Some(job) = this.job.take() {
        // It runs this very function, and ends with it.
        job.detach();
    }
    if reading == Reading::Whole
        && let Some(old) = this.usable.replace(values.clone())
    {
        // Someone changed the setting in the file after our choice failed, so that is newer.
        this.choices.retain(|name, (_, saving)| {
            *saving == Saving::Waiting || values.edit(*name) == old.edit(*name)
        });
    }
    for edit in saved {
        // A choice from a moment ago is still on its way.
        if this.choices.get(&edit.name()).map(|(edit, _)| *edit) == Some(edit) {
            this.choices.remove(&edit.name());
        }
    }
    let mut not_saved = None;
    for (edit, failure) in failed {
        if let Some((current, saving)) = this.choices.get_mut(&edit.name())
            && *current == edit
        {
            *saving = Saving::Failed;
            not_saved = Some(failure);
        }
    }
    this.values = match (reading, &this.usable) {
        // It can last a moment only, and the look would jump there and back.
        (Reading::Refused, Some(usable)) => usable.clone(),
        _ => values,
    };
    let anything_failed = this
        .choices
        .values()
        .any(|(_, saving)| *saving == Saving::Failed);
    let again = std::mem::take(&mut this.again);
    let file = this.files.file();
    apply(cx);
    if let Some(failure) = not_saved {
        crate::messages::show(messages::not_saved(file.clone(), failure), cx);
    } else if !anything_failed {
        crate::messages::withdraw(crate::messages::Topic::NotSaved, cx);
    }
    tell(found, cx);
    if let Some(copy) = set_aside {
        crate::messages::show(messages::set_aside(&file, copy), cx);
    }
    if again {
        start_job(cx);
    }
}

/// Shows the look and the language that count now.
fn apply(cx: &mut App) {
    let values = cx.global::<Preferences>().current();
    show_values(&values, cx);
}

/// Changes only what is different, because every change draws all windows.
fn show_values(values: &Values, cx: &mut App) {
    let look = values.look();
    if theme::look(cx) != look {
        theme::set_look(look, cx);
    }
    language::show(&values.language, cx);
}

/// Tells about problems that the person did not close yet, and withdraws a message without any.
fn tell(mut found: Vec<Found>, cx: &mut App) {
    let this = cx.global_mut::<Preferences>();
    found.extend(language::trouble(&this.values.language, &this.files.file()));
    if this.found == found {
        return;
    }
    // One that comes back after a repair is new.
    this.closed.retain(|closed| found.contains(closed));
    let is_open = |problem: &&Found| !this.closed.contains(problem);
    let open: Vec<_> = found.iter().filter(is_open).cloned().collect();
    for problem in found.iter().filter(|problem| !this.found.contains(problem)) {
        // The kind only: a file can hold anything.
        tracing::warn!(
            kind = problem.trouble.name(),
            "a settings file has a problem"
        );
    }
    this.found = found;
    if open.is_empty() {
        crate::messages::withdraw(crate::messages::Topic::Settings, cx);
    } else {
        crate::messages::show(messages::problems(open), cx);
    }
}

/// Notes which problems the person knows now.
fn close(problems: &[Found], cx: &mut App) {
    cx.update_global(|this: &mut Preferences, _| this.closed.extend_from_slice(problems));
}

/// Reads the files again whenever another program changes them.
fn follow(files: Arc<Files>, cx: &App) -> Task<()> {
    let (sender, changes) = async_channel::bounded(1);
    let watch = cx.background_spawn(async move { files.watch(sender) });
    cx.spawn(async move |cx| {
        let _watch = match watch.await {
            Ok(watch) => watch,
            Err(error) => {
                // Coming back to a window still reads the files.
                tracing::warn!(%error, "changes of the settings by others are not noticed at once");
                return;
            }
        };
        // The file may have changed between the start and this moment.
        cx.update(look_again);
        while changes.recv().await.is_ok() {
            // Many programs save a file in several steps, which belong to one change.
            cx.background_executor().timer(watch::QUIET).await;
            while changes.try_recv().is_ok() {}
            cx.update(look_again);
        }
    })
}

/// Saves what is not in the file yet. The end of the app waits for the task.
pub(crate) fn save_the_rest(cx: &mut App) -> Option<Task<()>> {
    let this = cx.try_global::<Preferences>()?;
    if this.choices.is_empty() {
        return None;
    }
    for (edit, _) in this.choices.values() {
        this.files.wanted.add(*edit);
    }
    let files = Arc::clone(&this.files);
    Some(cx.background_spawn(async move {
        // It also waits for a job that is busy, and then writes the newest choices.
        files.work();
    }))
}
