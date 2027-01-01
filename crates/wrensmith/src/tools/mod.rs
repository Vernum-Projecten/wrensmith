// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The other programs that the app uses: starting them, ending them with the app, and what a
//! person has to know about it.
//!
//! [`Programs`] opens in the background after the first window. Whoever needs it before that
//! waits for [`programs`] in a task, and never in the interface thread.

mod messages;
mod outside;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;
use std::{fs, io};

use async_channel::{Receiver, Sender};
use gpui_kit::{App, AppContext, Global, Task};
use wrensmith_build::computer::{Places, use_places as use_programs};
use wrensmith_build::{FilesUnknown, files_of_git};
use wrensmith_process::{Leftovers, Program, Programs, StartError};
use wrensmith_project::Folders;
use wrensmith_project::settings::ProgramPlace;
use wrensmith_project::trust::OwnFolders;

use crate::updates::NewUpdater;
use crate::{computer, tasks};

pub use outside::{Disk, Outside};

/// How long programs get to end by themselves at the end of the app. Windows gives an app five
/// seconds at shutdown, and the last saves need a part of them.
const ENDING: Duration = Duration::from_secs(2);

struct Tools {
    folders: Folders,
    outside: Outside,
    /// Holds nothing when the app cannot start programs.
    opened: Arc<OnceLock<Option<Arc<Programs>>>>,
    /// Closes when the line above has its value.
    is_open: Receiver<()>,
    opens: Option<Sender<()>>,
    /// Where Git keeps its settings, once Git said it.
    git: Arc<Mutex<Option<Settings>>>,
}

impl Global for Tools {}

/// Where Git keeps the settings of the person, as far as that is known.
#[derive(Clone, Debug)]
enum Settings {
    /// Git named these files.
    In(Vec<PathBuf>),
    /// This Git is too old to tell, so the usual places count.
    Usual,
}

/// The folders of the person whose settings belong to no project.
#[derive(Debug)]
pub(crate) struct Own {
    pub(crate) folders: OwnFolders,
    /// Whether Git, when it is there, said where its settings are. Otherwise a setting can be
    /// missed, so nothing may use Git with this answer.
    pub(crate) git_is_known: bool,
}

/// Says what the app finds outside itself. Call it before the first window opens.
pub(crate) fn connect(folders: &Folders, outside: Outside, cx: &mut App) {
    let (opens, is_open) = async_channel::bounded(1);
    cx.set_global(Tools {
        folders: folders.clone(),
        outside,
        opened: Arc::default(),
        is_open,
        opens: Some(opens),
        git: Arc::default(),
    });
}

/// Says that nothing can start, because the system does not tell where the app itself is.
pub(crate) fn cannot_connect(error: &io::Error, cx: &mut App) {
    tracing::warn!(%error, "the program file of the app is not known");
    messages::nothing_starts(cx);
}

/// Gets ready to start programs, in the background. Call it after the first window opened.
pub(crate) fn open(cx: &mut App) {
    if !cx.has_global::<Tools>() {
        return;
    }
    let tools = cx.global_mut::<Tools>();
    let Some(opens) = tools.opens.take() else {
        return;
    };
    let setup = tools.outside.setup.clone();
    let neutral = tools.outside.places.neutral.clone();
    let opened = Arc::clone(&tools.opened);
    let opening = cx.background_spawn(async move {
        // A check that cannot use this folder says so itself.
        if let Err(error) = fs::create_dir_all(neutral) {
            tracing::warn!(%error, "the folder for the check of the tools was not made");
        }
        Programs::open(setup)
    });
    let task = cx.spawn(async move |cx| {
        let (programs, leftovers) = match opening.await {
            Ok(mut programs) => {
                let leftovers = programs.take_leftovers();
                (Ok(Arc::new(programs)), leftovers)
            }
            Err(error) => (Err(error), Leftovers::default()),
        };
        // The first program that starts is already the one that the person chose.
        if let Ok(programs) = &programs {
            cx.update(|cx| {
                let Chosen { git, cargo } = cx.default_global::<Chosen>();
                use_programs(programs, git, cargo);
            });
        }
        // Nothing else fills it, because only one call gets here.
        drop(opened.set(programs.as_ref().ok().cloned()));
        drop(opens);
        cx.update(|cx| match programs {
            Ok(programs) => {
                messages::leftovers(leftovers, cx);
                messages::environment(&programs, cx);
            }
            Err(error) => messages::cannot_start(&error, cx),
        });
    });
    tasks::keep(task, cx);
}

/// The programs that the person chose, which can come before anything can start.
struct Chosen {
    git: ProgramPlace,
    cargo: ProgramPlace,
}

impl Default for Chosen {
    fn default() -> Self {
        Self {
            git: ProgramPlace::System,
            cargo: ProgramPlace::System,
        }
    }
}

impl Global for Chosen {}

/// Lets these programs count from their next start on, and asks them again what they can do.
pub(crate) fn use_places(git: &ProgramPlace, cargo: &ProgramPlace, cx: &mut App) {
    let chosen = cx.default_global::<Chosen>();
    if (&chosen.git, &chosen.cargo) == (git, cargo) {
        return;
    }
    *chosen = Chosen {
        git: git.clone(),
        cargo: cargo.clone(),
    };
    if !cx.has_global::<Tools>() {
        return;
    }
    let tools = cx.global_mut::<Tools>();
    // Another Git can have its settings somewhere else.
    tools.git = Arc::default();
    if let Some(Some(programs)) = tools.opened.get() {
        use_programs(programs, git, cargo);
        computer::the(cx).update(cx, computer::Computer::check_anew);
    }
}

/// Returns the Cargo that the person chose, for what starts now. Nothing stands for the usual one.
pub(crate) fn chosen_cargo(programs: &Arc<Programs>) -> Option<PathBuf> {
    programs.chosen_place(&Program::named("cargo"))
}

/// Returns what starts programs, as soon as it is there. Nothing means that the app cannot start
/// any, and a message says why.
pub(crate) fn programs(cx: &App) -> impl Future<Output = Option<Arc<Programs>>> + Send + use<> {
    let tools = cx.try_global::<Tools>();
    let tools = tools.map(|tools| (Arc::clone(&tools.opened), tools.is_open.clone()));
    async move {
        let (opened, is_open) = tools?;
        // Nobody sends anything. The end of the channel is the sign.
        while is_open.recv().await.is_ok() {}
        opened.get().cloned().flatten()
    }
}

/// Returns where the check of the computer looks.
pub(crate) fn places(cx: &App) -> Option<Places> {
    Some(cx.try_global::<Tools>()?.outside.places.clone())
}

/// Returns what looks for new versions of the app, when something does.
pub(crate) fn new_updater(cx: &App) -> Option<NewUpdater> {
    cx.try_global::<Tools>()?.outside.updater.clone()
}

/// Returns the disk with the projects, which every look at one of their folders goes to.
pub(crate) fn disk(cx: &App) -> Disk {
    let tools = cx.try_global::<Tools>();
    tools.map_or_else(Disk::default, |tools| tools.outside.disk.clone())
}

/// Returns the folders of the app itself.
pub(crate) fn folders(cx: &App) -> Option<Folders> {
    Some(cx.try_global::<Tools>()?.folders.clone())
}

/// Asks where the settings of the person are, so that a project can be told apart from them.
///
/// Git runs in a folder of the app, where no project has a say. When it gave no answer, the next
/// call asks again.
pub(crate) fn own(cx: &App) -> Task<Option<Own>> {
    let Some(tools) = cx.try_global::<Tools>() else {
        return Task::ready(None);
    };
    let known = Arc::clone(&tools.git);
    let places = tools.outside.places.clone();
    let (outside, folders) = (tools.outside.clone(), tools.folders.clone());
    let programs = programs(cx);
    cx.background_spawn(async move {
        let programs = programs.await;
        // This asks the disk for the real folders.
        let usual = outside.own_folders(&folders);
        let mut known = known.lock().unwrap_or_else(PoisonError::into_inner);
        let mut git_is_known = true;
        if known.is_none()
            && let Some(programs) = programs
        {
            let ask = || files_of_git(&programs, &places);
            let answer = ask().or_else(|error| match error {
                FilesUnknown::NoAnswer => ask(),
                error => Err(error),
            });
            match answer {
                Ok(files) => *known = Some(Settings::In(files)),
                Err(FilesUnknown::TooOld) => *known = Some(Settings::Usual),
                // Somebody can install it while the app runs. Until then nothing uses it.
                Err(FilesUnknown::NoGit) => {}
                Err(error) => {
                    tracing::warn!(%error, "the settings of Git are not known");
                    git_is_known = false;
                }
            }
        }
        let folders = match &*known {
            Some(Settings::In(files)) => usual.with_settings_of_git(files.clone()),
            Some(Settings::Usual) | None => usual,
        };
        Some(Own {
            folders,
            git_is_known,
        })
    })
}

/// Ends every program that the app started. The end of the app waits for the task.
pub(crate) fn end_all(cx: &App) -> Option<Task<()>> {
    let programs = cx.try_global::<Tools>()?.opened.get()?.clone()?;
    let end = move || {
        if let Err(error) = programs.end_all(ENDING) {
            tracing::warn!(%error, "a program is still running while the app ends");
        }
    };
    // The background threads of GPUI can all wait for a disk. A task that did not begin there by the time that the
    // app stops waiting is cancelled, and the programs would go on.
    Some(tasks::on_own_thread("the end of the programs", end, cx))
}

/// Tells that nothing starts any more until the app is started again, when that is so.
pub(crate) fn tell_when_nothing_starts(error: &StartError, cx: &mut App) {
    if matches!(error, StartError::AppMoved | StartError::NotAsked) {
        messages::cannot_start(error, cx);
    }
}
