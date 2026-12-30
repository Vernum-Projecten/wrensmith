// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::PathBuf;

use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, value};

use super::id::{self, FoundId, ProjectId};
use super::proof::TrustedProject;
use super::question::{OwnFolders, TrustQuestion};
use crate::Foreign;
use crate::create::Created;
use crate::document::{self, ChangeError, Changed};
use crate::folders::Folders;
use crate::kept::{self, FIRST, ListError};
use crate::look;
use crate::path::{PathError, ProjectRoot};
use crate::save::{Access, ChangeLock, StillHeld};

/// The list of trusted projects in the file, with the last answer at the end.
const PROJECTS: &str = "project";

/// The answers about this many projects are kept.
const MOST: usize = 1_000;

/// Whether the user has to be asked.
#[derive(Clone, Debug)]
pub enum Trust {
    /// The user trusted this project before.
    Trusted(Box<Trusted>),
    /// Show the question, and say why when there was an answer before.
    Ask(AskBecause),
}

/// A project that was trusted before.
#[derive(Clone, Debug)]
pub struct Trusted {
    /// The proof.
    pub project: TrustedProject,
    /// Files for AI tools that can start programs and were not there at the last answer.
    ///
    /// Tell the user about them. The tools ask themselves before they use one.
    pub new_ai_files: Vec<Foreign<PathBuf>>,
    /// Whether settings of Git that start programs are others than at the last answer.
    ///
    /// Show [`TrustQuestion::git_settings`] and ask before the app runs Git in the project. Nothing
    /// else depends on them.
    pub git_changed: bool,
}

/// Why the user is asked.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AskBecause {
    /// There is no answer about this folder. It can be a copy of a project that is trusted.
    NeverAsked,
    /// Another project or another folder stands in this place now, or its id cannot be read.
    AnotherProject,
    /// A file that names programs cannot be read, so the project cannot be trusted either.
    /// [`TrustQuestion::unreadable`] says which.
    Unreadable,
    /// The project names other programs than at the last answer.
    ProgramsChanged,
}

/// What came of the answer of the user.
#[derive(Debug)]
pub struct Granted {
    /// The proof, which holds as long as the app runs.
    pub project: TrustedProject,
    /// Whether the answer was kept. Otherwise the app asks again next time, so tell the user.
    pub remembered: Result<Changed, NotRemembered>,
}

/// The project cannot be trusted, because a file that names programs cannot be read.
///
/// [`TrustQuestion::unreadable`] says which. Until that is repaired, the project opens as files.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[error("a file that names programs cannot be read")]
pub struct CannotTrust;

/// Why an answer was not kept.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum NotRemembered {
    /// The name of the folder is no Unicode, so no text file can hold it.
    #[error("the name of the folder is not text")]
    NameIsNoText,
    /// The file could not be changed.
    #[error(transparent)]
    Change(#[from] ChangeError),
}

/// The file `trust.toml` in the data folder, with the answers of the user.
///
/// It lies outside the projects, so a project cannot trust itself. Every call reads or writes
/// files, so make them in a background task.
#[derive(Debug)]
pub struct TrustFile {
    path: PathBuf,
    lock: ChangeLock,
}

/// One answer in the file.
#[derive(Debug)]
struct Entry {
    id: Option<String>,
    folder: Option<String>,
    programs: String,
    git: String,
    ai_files: Vec<String>,
}

impl TrustFile {
    /// Names the file. This does not read it.
    #[must_use]
    pub fn new(folders: &Folders) -> Self {
        Self {
            path: folders.data().join("trust.toml"),
            lock: ChangeLock::new(folders, "trust"),
        }
    }

    /// Looks for an earlier answer that still holds.
    ///
    /// # Errors
    ///
    /// Returns an error when the file cannot be used. Then show the question.
    pub fn look_up(&self, question: &TrustQuestion) -> Result<Trust, ListError> {
        let Some(document) = kept::read(&self.path, FIRST)? else {
            return Ok(Trust::Ask(AskBecause::NeverAsked));
        };
        let entry = name(&question.root).and_then(|name| find(&document, &name));
        let Some(entry) = entry else {
            return Ok(Trust::Ask(AskBecause::NeverAsked));
        };
        let is_the_same = match (&question.id, &entry.id) {
            (FoundId::Known(now), Some(then)) => now.as_str() == then,
            (FoundId::None, None) => true,
            (FoundId::Known(_) | FoundId::Unreadable, None)
            | (FoundId::None | FoundId::Unreadable, Some(_)) => false,
        };
        // Anyone can copy an id, and nobody can choose the number of a folder on this disk.
        let is_the_folder = question.folder.is_some() && question.folder == entry.folder;
        if !is_the_same || !is_the_folder {
            return Ok(Trust::Ask(AskBecause::AnotherProject));
        }
        let Some(project) = TrustedProject::after(question) else {
            return Ok(Trust::Ask(AskBecause::Unreadable));
        };
        if entry.programs != question.fingerprint {
            return Ok(Trust::Ask(AskBecause::ProgramsChanged));
        }
        Ok(Trust::Trusted(Box::new(Trusted {
            project,
            new_ai_files: programs_for_ai(question)
                .filter(|path| !entry.ai_files.contains(&text(path.raw())))
                .collect(),
            git_changed: entry.git != question.git,
        })))
    }

    /// Keeps the answer of the user and returns the proof.
    ///
    /// Call this only from the button that says so, with the question that was on the screen.
    /// A project without an id gets one in its `wrensmith.toml`.
    ///
    /// # Errors
    ///
    /// Returns [`CannotTrust`] when [`TrustQuestion::unreadable`] has a file. Turn the button off
    /// then, and say why.
    pub fn user_trusts(&self, question: &TrustQuestion) -> Result<Granted, CannotTrust> {
        Ok(Granted {
            project: TrustedProject::after(question).ok_or(CannotTrust)?,
            remembered: self.remember(question),
        })
    }

    /// Trusts a project that the app has just made from its own template.
    ///
    /// A folder above it can still name programs, for example in `.cargo/config.toml`. Then this
    /// asks as for any other project.
    ///
    /// # Errors
    ///
    /// Returns an error when the folder is gone already.
    pub fn trust_new(&self, created: &Created, own: &OwnFolders) -> Result<NewTrust, PathError> {
        let look = look::look_at(created.root().folder())?;
        let question = TrustQuestion::about(&look, own);
        if question.program_settings.is_empty()
            && let Ok(granted) = self.user_trusts(&question)
        {
            return Ok(NewTrust::Trusted(Box::new(granted)));
        }
        Ok(NewTrust::Ask(Box::new(question)))
    }

    /// Takes an answer back. Programs that run already keep running.
    ///
    /// # Errors
    ///
    /// Returns an error when the file cannot be changed.
    pub fn forget(&self, root: &ProjectRoot) -> Result<Changed, ChangeError> {
        let Some(name) = name(root) else {
            return Ok(Changed::default());
        };
        self.change(&|document| {
            if let Some(projects) = document
                .get_mut(PROJECTS)
                .and_then(Item::as_array_of_tables_mut)
            {
                projects.retain(|table| folder(table) != Some(&name));
            }
        })
    }

    fn remember(&self, question: &TrustQuestion) -> Result<Changed, NotRemembered> {
        let name = name(&question.root).ok_or(NotRemembered::NameIsNoText)?;
        let id = match &question.id {
            FoundId::Known(id) => Some(id.clone()),
            FoundId::None => id::give(&question.root),
            FoundId::Unreadable => None,
        };
        let entry = entry(&name, id.as_ref(), question);
        Ok(self.change(&|document| {
            let item = document
                .entry(PROJECTS)
                .or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()));
            if !item.is_array_of_tables() {
                *item = Item::ArrayOfTables(ArrayOfTables::new());
            }
            if let Some(projects) = item.as_array_of_tables_mut() {
                projects.retain(|table| folder(table) != Some(&name));
                while projects.len() >= MOST {
                    projects.remove(0);
                }
                projects.push(entry.clone());
            }
        })?)
    }

    fn change(&self, edit: &dyn Fn(&mut DocumentMut)) -> Result<Changed, ChangeError> {
        let held = self.lock.hold();
        let _held = held.map_err(|StillHeld| ChangeError::Busy(self.path.clone()))?;
        document::change(&self.path, FIRST, Access::OnlyUser, &|document| {
            edit(document);
            Ok(())
        })
    }
}

/// What came of trusting a project that the app made.
#[derive(Debug)]
pub enum NewTrust {
    /// It is trusted.
    Trusted(Box<Granted>),
    /// Something above the folder names programs, so show the question.
    Ask(Box<TrustQuestion>),
}

/// Returns the folder as the file has it, or nothing when no text can hold it.
fn name(root: &ProjectRoot) -> Option<String> {
    root.unreadable().is_none().then(|| root.readable())
}

fn folder(table: &Table) -> Option<&str> {
    table.get("folder")?.as_str()
}

fn text(path: &std::path::Path) -> String {
    // Windows writes `\`, and the same folder can be opened from Linux.
    path.to_string_lossy().replace('\\', "/")
}

fn programs_for_ai(question: &TrustQuestion) -> impl Iterator<Item = Foreign<PathBuf>> {
    let files = question.ai_files.iter();
    files
        .filter(|file| file.can_start_programs)
        .map(|file| file.path.clone())
}

fn find(document: &DocumentMut, name: &str) -> Option<Entry> {
    let projects = document.get(PROJECTS)?.as_array_of_tables()?;
    let table = projects.iter().find(|table| folder(table) == Some(name))?;
    let files = table.get("ai_files").and_then(Item::as_array);
    Some(Entry {
        id: match table.get("id") {
            None => None,
            Some(id) => Some(ProjectId::parse(id.as_str()?)?.as_str().to_owned()),
        },
        folder: table
            .get("folder_id")
            .and_then(Item::as_str)
            .map(ToOwned::to_owned),
        programs: table.get("programs")?.as_str()?.to_owned(),
        // Without it the answer said nothing about Git.
        git: table
            .get("git")
            .and_then(Item::as_str)
            .unwrap_or_default()
            .to_owned(),
        ai_files: files
            .into_iter()
            .flatten()
            .filter_map(|file| file.as_str().map(ToOwned::to_owned))
            .collect(),
    })
}

fn entry(name: &str, id: Option<&ProjectId>, question: &TrustQuestion) -> Table {
    let mut table = Table::new();
    table.insert("folder", value(name));
    if let Some(id) = id {
        table.insert("id", value(id.as_str()));
    }
    if let Some(folder) = &question.folder {
        table.insert("folder_id", value(folder.as_str()));
    }
    table.insert("programs", value(question.fingerprint.as_str()));
    table.insert("git", value(question.git.as_str()));
    let files: Array = programs_for_ai(question)
        .map(|path| text(path.raw()))
        .collect();
    if !files.is_empty() {
        table.insert("ai_files", value(files));
    }
    table
}
