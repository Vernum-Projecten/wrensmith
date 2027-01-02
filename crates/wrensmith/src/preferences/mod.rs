// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The settings of the person in the app: the look and the language.
//!
//! The files are read once before the first window, so that its first frame is right. After
//! that every read and every save is a job in the background. A choice counts at once. It
//! stays until the file has it, also when saving fails, and then a message says so.
//!
//! No setting can stand in a project yet, so the app reads the file of the person only.
//!
//! - `job`: the reading and the saving
//! - `seen`: how the app notices that another program changed the file
//!
//! While a window is in front, the app looks every two seconds.

mod job;
mod language;
mod messages;
mod seen;
#[cfg(test)]
mod tests;
mod trouble;
mod values;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::{
    App, AppContext, BorrowAppContext, Context, Global, SharedString, Subscription, Task, Window,
};
use wrensmith_project::Folders;
use wrensmith_project::settings::{Setting, Settings, SettingsFiles, ValueText};

use crate::language::Text;
use crate::tasks::{EVERY, LastWork};
use crate::theme::{self, Look};
use crate::{bars, menus, moments, tools};
use job::{Files, Round};
use seen::Follows;
use trouble::{Found, Reading, Sorted, Trouble};

pub(crate) use values::{Edit, Name, NewKeys, Values};

/// What the files said before the first window opened.
pub(crate) struct Before {
    files: Arc<Files>,
    settings: Settings,
}

impl Before {
    /// Reads the files. Call it outside the interface thread or at the start, because it waits for the disk.
    pub(crate) fn read(folders: &Folders) -> Self {
        let files = SettingsFiles::new(folders);
        // No project is open yet.
        let settings = files.read(None);
        Self {
            files: Arc::new(Files::new(files)),
            settings,
        }
    }

    /// Returns what the files say for a setting that is on or off.
    pub(crate) fn says(&self, setting: &Setting<bool>) -> bool {
        self.settings.get(setting)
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
pub(crate) struct Preferences {
    files: Arc<Files>,
    /// What the file said last.
    values: Values,
    /// How each shortcut stands in the file. Never log it.
    lines: BTreeMap<String, ValueText>,
    /// What the file said when it could last be used. Only a difference with this is a change
    /// by someone.
    usable: Option<Values>,
    /// What the person chose and the file does not have yet.
    choices: BTreeMap<Name, (Edit, Saving)>,
    /// How far the file could be used at the last look.
    reading: Reading,
    /// What was wrong at the last look.
    found: Vec<Found>,
    /// The part of it that the person has read, because they closed the message.
    closed: Vec<Found>,
    /// The job in the background, of which there is one at a time.
    job: Option<Task<()>>,
    /// Something changed after that job began.
    again: bool,
    /// Follows changes of the file of the person by other programs.
    follows: Follows,
    /// Asks for a look again and again, while a window is in front.
    repeats: Option<Task<()>>,
}

impl Global for Preferences {}

impl Preferences {
    /// Notes a choice, which counts from now on.
    fn note(&mut self, edit: Edit) {
        let earlier = self.choices.get(&edit.name()).map(|(edit, _)| edit);
        let edit = edit.after(earlier);
        let choice = (edit.clone(), Saving::Waiting);
        self.choices.insert(edit.name(), choice);
        self.files.wanted.add(edit);
    }

    /// Says what is wrong, for the place where the setting stands.
    fn not_used(found: &Found) -> NotUsed {
        let text = found.text.as_ref().map(ValueText::to_show);
        NotUsed {
            file: found.file.clone(),
            words: messages::say(&found.trouble),
            text: text.map(Into::into),
            says_what_is_used: matches!(found.trouble, Trouble::NoTexts(_)),
        }
    }

    /// Returns what counts now: the file, and over it the choices that it does not have yet.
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
    let Sorted {
        values,
        found,
        lines,
    } = trouble::sort(&before.settings, &before.files.file());
    let reading = Reading::of(&found, &before.files.file());
    let follows = Follows::begin(&before.files, cx);
    cx.set_global(Preferences {
        files: before.files,
        usable: (reading == Reading::Whole).then(|| values.clone()),
        values,
        lines,
        choices: BTreeMap::new(),
        reading,
        found: Vec::new(),
        closed: Vec::new(),
        job: None,
        again: false,
        follows,
        repeats: None,
    });
    apply(cx);
    tell(found, cx);
}

/// Shows the look and the language of the files, and changes nothing. For a process that
/// only has something to say and ends.
pub(crate) fn show(before: &Before, cx: &mut App) {
    let sorted = trouble::sort(&before.settings, &before.files.file());
    show_values(&sorted.values, cx);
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
            this.note(edit);
        }
    });
    start_job(cx);
}

/// Makes one change of the settings, shows it in every window at once, and saves it.
pub(crate) fn change(edit: Edit, cx: &mut App) {
    if !cx.has_global::<Preferences>() {
        return;
    }
    cx.update_global(|this: &mut Preferences, _| this.note(edit));
    apply(cx);
    start_job(cx);
}

/// Returns the theme, the contrast, the size and the language that count now. A window that
/// observes [`Preferences`] hears of every change.
pub(crate) fn current(cx: &App) -> Values {
    let known = cx.try_global::<Preferences>();
    known.map_or_else(|| Values::of(&Settings::default()), Preferences::current)
}

/// Something in the file for one setting that does not count.
#[derive(Clone)]
pub(crate) struct NotUsed {
    pub(crate) file: PathBuf,
    /// Says what the setting needs.
    pub(crate) words: SharedString,
    /// What stands there. Never log it.
    pub(crate) text: Option<SharedString>,
    /// The words also say what the app does instead.
    pub(crate) says_what_is_used: bool,
}

/// Returns what is wrong with a setting in the file, when something is.
pub(crate) fn problem(setting: Name, cx: &App) -> Option<NotUsed> {
    let this = cx.try_global::<Preferences>()?;
    let found = this.found.iter().find(|found| found.is_about(setting))?;
    Some(Preferences::not_used(found))
}

/// Returns the keys in the file that do not count for a command, when there are any.
pub(crate) fn wrong_keys(command: &str, cx: &App) -> Option<NotUsed> {
    let this = cx.try_global::<Preferences>()?;
    let found = this
        .found
        .iter()
        .find(|found| matches!(&found.trouble, Trouble::Keys(name) if name == command))?;
    Some(Preferences::not_used(found))
}

/// Returns what is wrong with the shortcuts in the file and belongs to none of these commands, each
/// with its name there. One without a name stands in the place of the whole table.
pub(crate) fn shortcuts_without(commands: &[&str], cx: &App) -> Vec<(Option<String>, NotUsed)> {
    let Some(this) = cx.try_global::<Preferences>() else {
        return Vec::new();
    };
    let found = this.found.iter();
    let found = found.filter(|found| found.is_about(Name::Shortcuts));
    let lost = found.filter_map(|found| {
        let name = match &found.trouble {
            Trouble::Keys(name) if commands.contains(&name.as_str()) => return None,
            Trouble::Keys(name) => Some(name.clone()),
            _ => None,
        };
        Some((name, Preferences::not_used(found)))
    });
    let mut lost: Vec<_> = lost.collect();
    // Good keys do nothing either when no command has the name.
    let values = this.current();
    let unknown = values.shortcuts.keys().filter(|name| {
        let is_told = lost.iter().any(|(told, _)| told.as_ref() == Some(*name));
        !is_told && !commands.contains(&name.as_str())
    });
    let unknown: Vec<_> = unknown
        .map(|name| {
            let line = this.lines.get(name).map(ValueText::to_show);
            let wrong = NotUsed {
                file: this.files.file(),
                words: Text::new("editor_settings.no_such_command").into(),
                text: line.map(Into::into),
                says_what_is_used: false,
            };
            (Some(name.clone()), wrong)
        })
        .collect();
    lost.extend(unknown);
    lost
}

/// Whether the file has a shortcut that does not count.
pub(crate) fn has_wrong_shortcuts(cx: &App) -> bool {
    problem(Name::Shortcuts, cx).is_some()
}

/// Tries to save every choice again that could not be saved.
fn try_again(cx: &mut App) {
    cx.update_global(|this: &mut Preferences, _| {
        for (edit, saving) in this.choices.values_mut() {
            if *saving == Saving::Failed {
                *saving = Saving::Waiting;
                this.files.wanted.add(edit.clone());
            }
        }
    });
    crate::messages::withdraw(crate::messages::Topic::NotSaved, cx);
    start_job(cx);
}

/// Reads the files again when a person comes back to a window.
///
/// Nothing looks for changes while no window is in front.
pub(crate) fn look_again_with<V: 'static>(
    window: &mut Window,
    cx: &mut Context<V>,
) -> Subscription {
    let mut was_active = window.is_window_active();
    if was_active {
        look_while_in_front(cx);
    }
    cx.observe_window_activation(window, move |_, window, cx| {
        let active = window.is_window_active();
        if active && !was_active {
            look_again(cx);
            moments::look_again(cx);
            if let Some(this) = cx.try_global::<Preferences>() {
                this.follows.look.at_once();
            }
            look_while_in_front(cx);
        }
        was_active = active;
    })
}

pub(crate) fn look_again(cx: &mut App) {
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
        sorted,
        reading,
        saved,
        failed,
        set_aside,
    } = round;
    let Sorted {
        values,
        found,
        lines,
    } = sorted;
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
        if this
            .choices
            .get(&edit.name())
            .is_some_and(|(newest, _)| *newest == edit)
        {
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
    this.reading = reading;
    this.lines = lines;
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

/// Lets the values count. It changes only what is different, because every change of the look or
/// the keys draws all windows.
fn show_values(values: &Values, cx: &mut App) {
    let look = values.look();
    if theme::look(cx) != look {
        theme::set_look(look, cx);
    }
    bars::sides::mark(values.shows_bar_names(), cx);
    language::show(&values.language, cx);
    menus::keys::choose(&values.shortcuts, cx);
    tools::use_places(&values.git, &values.cargo, cx);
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
    for problem in found.iter().filter(|problem| !this.found.contains(problem)) {
        // The kind only: a file can hold anything.
        tracing::warn!(
            kind = problem.trouble.name(),
            "a settings file has a problem"
        );
    }
    this.found = found;
    tell_open(cx);
}

/// Shows the message about every problem that the person does not know yet.
fn tell_open(cx: &mut App) {
    let this = cx.global::<Preferences>();
    let is_open = |problem: &&Found| !this.closed.contains(problem);
    let open: Vec<_> = this.found.iter().filter(is_open).cloned().collect();
    if open.is_empty() {
        crate::messages::withdraw(crate::messages::Topic::Settings, cx);
    } else {
        crate::messages::show(messages::problems(open), cx);
    }
}

/// Notes that a window shows a wrong value of these at its setting. A message would only repeat it, and
/// lie over the buttons that help.
pub(crate) fn are_seen(settings: &[Name], cx: &mut App) {
    let Some(this) = cx.try_global::<Preferences>() else {
        return;
    };
    let is_at_a_setting = |found: &&Found| settings.iter().any(|name| found.is_about(*name));
    let is_new = |found: &&Found| !this.closed.contains(found);
    let new = this.found.iter().filter(is_at_a_setting).filter(is_new);
    let new: Vec<_> = new.cloned().collect();
    if !new.is_empty() {
        close(&new, cx);
        tell_open(cx);
    }
}

/// Notes which problems the person knows now.
fn close(problems: &[Found], cx: &mut App) {
    cx.update_global(|this: &mut Preferences, _| this.closed.extend_from_slice(problems));
}

/// Asks every two seconds whether another program changed the file, until no window is in front.
fn look_while_in_front(cx: &mut App) {
    if !cx.has_global::<Preferences>() || cx.global::<Preferences>().repeats.is_some() {
        return;
    }
    let repeats = cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(EVERY).await;
            if !cx.update(look_for_changes) {
                return;
            }
        }
    });
    cx.global_mut::<Preferences>().repeats = Some(repeats);
}

/// Asks once, and says whether a person can see the answer.
fn look_for_changes(cx: &mut App) -> bool {
    if cx.active_window().is_none() {
        if let Some(repeats) = cx.global_mut::<Preferences>().repeats.take() {
            // It runs this very function, and ends with it.
            repeats.detach();
        }
        return false;
    }
    // A change of a global draws the editor settings again, and most looks change nothing.
    let this = cx.global::<Preferences>();
    this.follows.look.again();
    if this.reading == Reading::Refused {
        // The end of a lock changes nothing that the system tells about the file.
        start_job(cx);
    }
    true
}

/// Returns what saves the choices that are not in the file yet, for the end of the app.
pub(crate) fn save_the_rest(cx: &App) -> Option<LastWork> {
    let this = cx.try_global::<Preferences>()?;
    if this.choices.is_empty() {
        return None;
    }
    for (edit, _) in this.choices.values() {
        this.files.wanted.add(edit.clone());
    }
    let files = Arc::clone(&this.files);
    // It also waits for a job that is busy, and then writes the newest choices.
    Some(Box::new(move || {
        files.work();
    }))
}
