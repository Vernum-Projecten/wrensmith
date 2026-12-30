// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The settings of the person in the app: the look and the language.
//!
//! The files are read once before the first window, so that its first frame is right. After
//! that every read and every save is a job in the background. A choice counts at once. It
//! stays until the file has it, also when saving fails, and then a message says so.
//!
//! - `projects`: what a trusted project sets for its own window
//! - `job`: the reading and the saving
//!
//! While a window is in front, the app looks every two seconds whether another program changed a file.

mod job;
mod language;
mod messages;
mod projects;
#[cfg(test)]
mod tests;
mod trouble;
mod values;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{App, AppContext, BorrowAppContext, Context, Global, Subscription, Task, Window};
use wrensmith_project::settings::{Settings, SettingsFiles};
use wrensmith_project::{Folders, ProjectRoot, Stamp};

use crate::tasks::{self, EVERY};
use crate::theme::{self, Look};
use job::{Choice, Files, Round, Which};
use projects::Projects;
use trouble::{Found, Reading};
use values::Values;

pub(crate) use projects::follow_front;

/// How long to wait after the first sign of a change, so that a program can finish it.
const QUIET: Duration = Duration::from_millis(100);

/// What the files said before the first window opened.
pub(crate) struct Before {
    files: Arc<Files>,
    settings: Settings,
}

impl Before {
    /// Reads the files. Only the start may call it, because it waits for the disk.
    pub(crate) fn read(folders: &Folders) -> Self {
        let files = SettingsFiles::new(folders);
        // No project is open yet.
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
    choices: BTreeMap<Which, (Choice, Saving)>,
    /// What the open projects set.
    projects: Projects,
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
    /// Asks for a look again and again, until the app is gone.
    _repeats: Task<()>,
}

impl Global for Preferences {}

impl Preferences {
    /// Returns what counts now: the file of the person, over it what the project in front sets,
    /// and at each step the choices that the files do not have yet.
    fn current(&self) -> Values {
        let mut values = self.values.clone();
        self.apply_choices(None, &mut values);
        if let Some(root) = self.projects.apply(&mut values) {
            self.apply_choices(Some(root), &mut values);
        }
        values
    }

    fn has_open_problem(&self) -> bool {
        let mut found = self.found.iter();
        found.any(|problem| !self.closed.contains(problem))
    }

    fn apply_choices(&self, project: Option<&ProjectRoot>, values: &mut Values) {
        for (choice, _) in self.choices.values() {
            if choice.project.as_ref() == project {
                choice.edit.apply(values);
            }
        }
    }
}

/// Shows what the files said, before the first window opens, and follows them from now on.
pub(crate) fn connect(before: Before, cx: &mut App) {
    let (values, mut found) = trouble::sort(&before.settings);
    let file = before.files.file();
    let reading = Reading::of(&found, &file);
    found.extend(language::trouble(&values.language, &file));
    let follows = Follows::begin(&before.files, None, cx);
    cx.set_global(Preferences {
        files: before.files,
        usable: (reading == Reading::Whole).then(|| values.clone()),
        values,
        choices: BTreeMap::new(),
        projects: Projects::default(),
        found: Vec::new(),
        closed: Vec::new(),
        job: None,
        again: false,
        follows,
        _repeats: cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(EVERY).await;
                cx.update(|cx| look_for_changes(tasks::Look::again, cx));
            }
        }),
    });
    apply(cx);
    tell(found, cx);
    projects::connect(cx);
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
            let choice = projects::choice(edit, &this.projects);
            this.files.wanted.add(choice.clone());
            let saving = (choice.clone(), Saving::Waiting);
            this.choices.insert(choice.which(), saving);
        }
    });
    start_job(cx);
}

/// Tries to save every choice again that could not be saved.
fn try_again(cx: &mut App) {
    cx.update_global(|this: &mut Preferences, _| {
        for (choice, saving) in this.choices.values_mut() {
            if *saving == Saving::Failed {
                *saving = Saving::Waiting;
                this.files.wanted.add(choice.clone());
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
    cx.observe_window_activation(window, move |_, window, cx| {
        let active = window.is_window_active();
        if active && !was_active {
            look_again(cx);
            look_for_changes(tasks::Look::at_once, cx);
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
    let projects = this.projects.roots();
    let own = {
        let files = Arc::clone(&files);
        cx.background_spawn(async move { files.work() })
    };
    let job = cx.spawn(async move |cx| {
        let mut round = own.await;
        if !projects.is_empty() {
            // The disk of a project can be away for minutes. The choices are saved by then.
            let read = move || files.read_projects(&projects);
            let read = cx.update(|cx| tasks::on_own_thread("project settings", read, cx));
            round.projects = read.await;
        }
        cx.update(|cx| finish(round, cx));
    });
    cx.global_mut::<Preferences>().job = Some(job);
}

/// Takes over what a job did and found.
fn finish(round: Round, cx: &mut App) {
    let Round {
        values,
        mut found,
        reading,
        projects,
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
        this.choices.retain(|(folder, name), (_, saving)| {
            *saving == Saving::Waiting || folder.is_some() || values.edit(*name) == old.edit(*name)
        });
    }
    let mut of_projects = Vec::new();
    for mut read in projects {
        of_projects.append(&mut read.found);
        let folder = Some(read.root.folder().to_owned());
        for name in this.projects.take(read) {
            let which = (folder.clone(), name);
            // The same as above, for a file of the project.
            if this.choices.get(&which).map(|(_, saving)| *saving) == Some(Saving::Failed) {
                this.choices.remove(&which);
            }
        }
    }
    for choice in saved {
        // A choice from a moment ago is still on its way.
        let which = choice.which();
        if this.choices.get(&which).map(|(choice, _)| choice) == Some(&choice) {
            this.choices.remove(&which);
        }
    }
    let mut not_saved = None;
    for (choice, failure) in failed {
        if let Some((current, saving)) = this.choices.get_mut(&choice.which())
            && *current == choice
        {
            *saving = Saving::Failed;
            not_saved = Some((this.files.file_of(&choice), failure));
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
    if let Some((file, failure)) = not_saved {
        crate::messages::show(messages::not_saved(file, failure), cx);
    } else if !anything_failed {
        crate::messages::withdraw(crate::messages::Topic::NotSaved, cx);
    }
    found.extend(language::trouble(
        &cx.global::<Preferences>().values.language,
        &file,
    ));
    // The file of the person comes first.
    found.append(&mut of_projects);
    tell(found, cx);
    if let Some((file, copy)) = set_aside {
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
fn tell(found: Vec<Found>, cx: &mut App) {
    let this = cx.global_mut::<Preferences>();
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

/// Tells what is still open in the first file that has a problem. The next one comes after it.
fn tell_open(cx: &mut App) {
    let this = cx.global::<Preferences>();
    let open = this.found.iter();
    let mut open: Vec<_> = open
        .filter(|problem| !this.closed.contains(problem))
        .cloned()
        .collect();
    if let Some(file) = open.first().map(|problem| problem.file.clone()) {
        open.retain(|problem| problem.file == file);
        crate::messages::show(messages::problems(open), cx);
    } else {
        crate::messages::withdraw(crate::messages::Topic::Settings, cx);
    }
}

/// Notes which problems the person knows now.
fn close(problems: &[Found], cx: &mut App) {
    cx.update_global(|this: &mut Preferences, _| this.closed.extend_from_slice(problems));
    // Another file can have a problem too.
    if cx.global::<Preferences>().has_open_problem() {
        tell_open(cx);
    }
}

/// Notices changes of some files by other programs, until it is dropped.
struct Follows {
    look: tasks::Look,
    _listens: Task<()>,
}

impl Follows {
    /// Follows the files of a project, or that of the person.
    fn begin(files: &Arc<Files>, project: Option<ProjectRoot>, cx: &App) -> Self {
        let files = Arc::clone(files);
        let find = move |_: Option<&Vec<Option<Stamp>>>| files.stamps(project.as_ref());
        let (look, changes) = tasks::Look::begin("settings", find, cx);
        let listens = cx.spawn(async move |cx| {
            // The first answer comes too, because a file can change while the app starts.
            while changes.recv().await.is_ok() {
                // Many programs save a file in several steps, which belong to one change.
                cx.background_executor().timer(QUIET).await;
                cx.update(look_again);
            }
        });
        Self {
            look,
            _listens: listens,
        }
    }
}

/// Asks whether another program changed a file, while a person can see the answer.
fn look_for_changes(ask: fn(&tasks::Look), cx: &App) {
    if cx.active_window().is_none() {
        return;
    }
    if let Some(this) = cx.try_global::<Preferences>() {
        ask(&this.follows.look);
        this.projects.looks().for_each(ask);
    }
}

/// Saves what is not in the file yet. The end of the app waits for the task.
pub(crate) fn save_the_rest(cx: &mut App) -> Option<Task<()>> {
    let this = cx.try_global::<Preferences>()?;
    if this.choices.is_empty() {
        return None;
    }
    for (choice, _) in this.choices.values() {
        this.files.wanted.add(choice.clone());
    }
    let files = Arc::clone(&this.files);
    Some(cx.background_spawn(async move {
        // It also waits for a job that is busy, and then writes the newest choices.
        files.work();
    }))
}
