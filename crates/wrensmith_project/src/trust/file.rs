// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};

use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, value};

use super::book::Book;
use super::git::GitRefuses;
use super::id::{self, FoundId, ProjectId};
use super::programs::is_only_late;
use super::proof::{Answers, TrustedGit, TrustedProject};
use super::question::TrustQuestion;
use super::{FolderMark, FolderNow};
use crate::Foreign;
use crate::create::Created;
use crate::document::{ChangeError, Changed};
use crate::folders::Folders;
use crate::kept::ListError;
use crate::save::ChangeLock;
use wrensmith_place::{PathError, ProjectRoot};

/// The list of trusted projects in the file, with the last answer at the end.
const PROJECTS: &str = "project";

/// The mark of the folder in an entry. Without it the answers are about no folder.
pub(super) const FOLDER: &str = "folder_id";

/// The answers about this many projects are kept.
const MOST: usize = 1_000;

/// The app remembers this many answers about the programs of one folder, and as many about Git. The
/// user saw each of them, so going back to one, for example on another branch, asks nothing.
const MOST_AGREED: usize = 10;

/// The names of this many files for AI tools are kept for a project.
const MOST_AI_FILES: usize = 4_000;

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
    /// Whether Git may run in the project.
    pub git: GitTrust,
}

/// Whether the user agreed to what Git starts in a project. Nothing else depends on it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum GitTrust {
    /// The user saw these settings and hooks of Git before.
    Trusted(Box<TrustedGit>),
    /// The user did not see them, or they are others than at each earlier answer. Show [`TrustQuestion::git_settings`] before the app
    /// runs Git, and ask for Git only, with [`TrustFile::user_trusts_git`].
    Changed,
    /// One of these files cannot be read, or belongs to something outside the project. Then the app
    /// cannot run Git in the project. [`TrustQuestion::git_settings`] says which file it is.
    Unreadable,
    /// The time was over before the look got to all of these files. Nothing has to be wrong, and an earlier answer
    /// counts again when a whole look agrees.
    TookTooLong,
    /// Git itself does not work in this repository, so the app does not run it either. The user can
    /// change that, and no answer in the app does.
    Refused(GitRefuses),
}

/// Why the user is asked.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AskBecause {
    /// There is no answer about this folder. It can be a copy of a project that is trusted.
    NeverAsked,
    /// Another folder stands in this place now, or a project with another id, or one whose id cannot be
    /// read.
    AnotherProject,
    /// A file that names programs cannot be read, so the project cannot be trusted either.
    /// [`TrustQuestion::unreadable`] says which.
    Unreadable,
    /// The project names other programs than at each earlier answer.
    ProgramsChanged,
    /// The disk was away since the answer, or it is another one, and it says too little about itself to know.
    /// Right after it was connected that can be so for a moment only, and then the next look is right.
    /// [`TrustQuestion::answer_lasts`] says so before each answer.
    DiskWasAway,
}

/// What came of the answer of the user.
#[derive(Debug)]
pub struct Granted {
    /// The proof. It holds until something changes or the user takes the answer back. When the answer was
    /// not kept, it holds as long as the app runs.
    pub project: TrustedProject,
    /// Whether Git may run in it too, because the question showed its settings as well.
    pub git: GitTrust,
    /// Whether the answer was kept. Otherwise the app asks again next time, so tell the user. For
    /// [`AnswerLasts::UntilTheDiskGoes`](super::AnswerLasts::UntilTheDiskGoes) it is kept until the app ends, and the question has said so.
    pub remembered: Result<Changed, NotRemembered>,
}

/// What came of the answer of the user about Git.
#[derive(Debug)]
pub struct GrantedGit {
    /// The proof. It holds as long as the one of the project.
    pub git: TrustedGit,
    /// Whether the answer was kept. Otherwise the app asks again next time, so tell the user.
    pub remembered: Result<Changed, NotRemembered>,
}

/// Why there is no proof, although the user said yes.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum CannotTrust {
    /// A file that names programs cannot be read. The question says which. Until that is repaired,
    /// the project opens as files.
    #[error("a file that names programs cannot be read")]
    Unreadable,
    /// Nothing tells the folder apart from another one on this disk.
    #[error("the disk says too little to know the folder again")]
    NothingTellsItApart,
    /// Git itself does not work in this repository. [`TrustQuestion::git_refuses`] says why.
    #[error("Git does not work in this repository")]
    GitRefuses,
    /// The question is about another folder than the project.
    #[error("the question is about another folder")]
    AnotherFolder,
}

/// Why an answer was not kept.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum NotRemembered {
    /// The name of the folder is no Unicode, so no text file can hold it.
    #[error("the name of the folder is not text")]
    NameIsNoText,
    /// The answer about the project itself was not kept either.
    #[error("there is no answer about the project itself")]
    NoProject,
    /// The file could not be changed.
    #[error(transparent)]
    Change(#[from] ChangeError),
}

/// Why a project got no id. It works without one.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum NoId {
    /// The settings file is a link that leads out of the project, or cannot be looked up.
    #[error(transparent)]
    Path(#[from] PathError),
    /// The system gave no random number.
    #[error("the system gives no random numbers")]
    Random(#[source] getrandom::Error),
    /// The file with the answers cannot be used, so nobody knows whether the project has an id already.
    #[error(transparent)]
    Answers(#[from] ListError),
    /// A file could not be changed.
    #[error(transparent)]
    Change(#[from] ChangeError),
}

/// The file `trust.toml` in the data folder, with the answers of the user.
///
/// It lies outside the projects, so a project cannot trust itself. Every call reads or writes
/// files, so make them in a background task.
#[derive(Debug)]
pub struct TrustFile {
    file: Book,
    /// Answers that end with the app. They are in no file.
    now: Book,
    lock: ChangeLock,
}

/// The answers about one folder.
#[derive(Debug, Default)]
pub(super) struct Entry {
    id: Option<String>,
    pub(super) folder: Option<FolderMark>,
    /// Everything that the user agreed to, with the last answer at the end.
    pub(super) programs: Vec<String>,
    pub(super) git: Vec<String>,
    ai_files: Vec<String>,
}

impl TrustFile {
    /// Names the file. This does not read it.
    #[must_use]
    pub fn new(folders: &Folders) -> Self {
        Self {
            file: Book::File(folders.data().join("trust.toml")),
            now: Book::until_the_app_ends(),
            lock: ChangeLock::new(folders, "trust"),
        }
    }

    /// Looks for an earlier answer that still holds.
    ///
    /// # Errors
    ///
    /// Returns an error when the file cannot be used. Then show the question.
    pub fn look_up(&self, question: &TrustQuestion) -> Result<Trust, ListError> {
        let book = self.book(question.folder.as_ref());
        let document = book.read()?;
        let name = book.name(&question.root);
        let Some(entry) = document.zip(name).and_then(|(all, name)| find(&all, &name)) else {
            return Ok(Trust::Ask(self.when_nothing_is_known(question)));
        };
        if !entry.is_about(question) {
            let is_here = |then: &FolderMark| {
                let now = question.folder.as_ref();
                now.is_some_and(|now| now.has_the_connection_of(then))
            };
            let is_kept = matches!(book, Book::File(_));
            let is_here = is_kept || entry.folder.as_ref().is_some_and(is_here);
            if is_here || !entry.is_the_project(question) {
                return Ok(Trust::Ask(AskBecause::AnotherProject));
            }
            // This disk is another one, or it was away. So an answer in another window ends too. A question
            // from before the last answer says nothing about that one.
            let is_now = |now: &FolderMark| now.now(question.root.folder()) == FolderNow::Same;
            if let Some(then) = entry.folder.as_ref()
                && question.folder.as_ref().is_some_and(is_now)
            {
                book.note_that_it_was_away(&question.root, then);
            }
            return Ok(Trust::Ask(AskBecause::DiskWasAway));
        }
        let kept = || Answers::In(book.clone());
        let Some(project) = TrustedProject::after(question, kept()) else {
            return Ok(Trust::Ask(AskBecause::Unreadable));
        };
        if !entry.programs.contains(&question.fingerprint) {
            return Ok(Trust::Ask(AskBecause::ProgramsChanged));
        }
        Ok(Trust::Trusted(Box::new(Trusted {
            git: git(question, &project, &entry.git, kept()),
            project,
            new_ai_files: programs_for_ai(question)
                .filter(|path| !entry.ai_files.contains(&text(path.raw())))
                .collect(),
        })))
    }

    /// Says why to ask when no answer in the memory of the app is about this folder.
    ///
    /// Right after a disk is connected, Linux can need a moment until it knows the UUID. So the file can have
    /// an answer for a disk that says nothing yet.
    fn when_nothing_is_known(&self, question: &TrustQuestion) -> AskBecause {
        let mark = question.folder.as_ref().filter(|mark| !mark.lasts());
        let entry = mark.and_then(|mark| {
            // NOTE: our own design; without the file nothing says more than that nobody was asked.
            let document = self.file.read().ok().flatten()?;
            let entry = find(&document, &self.file.name(&question.root)?)?;
            let is_number = entry.folder.as_ref()?.has_the_number_of(mark);
            Some(is_number && entry.is_the_project(question))
        });
        match entry {
            Some(true) => AskBecause::DiskWasAway,
            Some(false) => AskBecause::AnotherProject,
            None => AskBecause::NeverAsked,
        }
    }

    /// Keeps the answer of the user and returns the proofs, for the project and for Git.
    ///
    /// Call this only from the button that says so, with the question that was on the screen.
    /// It writes nothing in the project.
    ///
    /// # Errors
    ///
    /// Returns [`CannotTrust`] when [`TrustQuestion::unreadable`] has a file, or when
    /// [`TrustQuestion::answer_lasts`] says never. Turn the button off then, and say why.
    pub fn user_trusts(&self, question: &TrustQuestion) -> Result<Granted, CannotTrust> {
        self.trust(question, true)
    }

    /// `saw_git` says whether the settings of Git were on the screen.
    fn trust(&self, question: &TrustQuestion, saw_git: bool) -> Result<Granted, CannotTrust> {
        if !question.unreadable.is_empty() {
            return Err(CannotTrust::Unreadable);
        }
        if question.folder.is_none() {
            return Err(CannotTrust::NothingTellsItApart);
        }
        // Without the file there are no earlier answers, and what is wrong with it is told below.
        let book = self.book(question.folder.as_ref());
        let name = book.name(&question.root);
        let earlier = book.read().ok().flatten();
        let entry = Entry::with_answer(earlier.as_ref(), name.as_deref(), question, saw_git);
        let remembered = self.remember(book, question, saw_git);
        let answers = |agreed: &[String]| match &remembered {
            Ok(_) => Answers::In(book.clone()),
            Err(_) => Answers::OnlyNow(agreed.to_owned()),
        };
        let project = TrustedProject::after(question, answers(&entry.programs))
            .ok_or(CannotTrust::Unreadable)?;
        Ok(Granted {
            git: git(question, &project, &entry.git, answers(&entry.git)),
            project,
            remembered,
        })
    }

    /// Returns where the answers about a folder with this mark are.
    fn book(&self, folder: Option<&FolderMark>) -> &Book {
        if folder.is_none_or(FolderMark::lasts) {
            &self.file
        } else {
            &self.now
        }
    }

    /// Keeps the answer of the user about Git in a project that is trusted, and returns the proof.
    ///
    /// Call this only from the button that says so, after [`TrustQuestion::git_settings`] was on the
    /// screen.
    ///
    /// # Errors
    ///
    /// Returns [`CannotTrust`] when one of these settings cannot be read, or when the question is about
    /// another folder.
    pub fn user_trusts_git(
        &self,
        project: &TrustedProject,
        question: &TrustQuestion,
    ) -> Result<GrantedGit, CannotTrust> {
        if !project.is_about(question) {
            return Err(CannotTrust::AnotherFolder);
        }
        if question.git_refuses.is_some() {
            return Err(CannotTrust::GitRefuses);
        }
        let now = question.git.clone().ok_or(CannotTrust::Unreadable)?;
        let book = self.book(question.folder.as_ref());
        let name = book.name(&question.root).ok_or(NotRemembered::NameIsNoText);
        let earlier = |document: &DocumentMut| {
            let entry = find(document, name.as_deref().ok()?)?;
            entry.is_about(question).then_some(entry)
        };
        let document = book.read().ok().flatten();
        let entry = document.as_ref().and_then(earlier);
        let is_kept = entry.is_some();
        let mut agreed = entry.unwrap_or_default().git;
        add(&mut agreed, now.clone(), MOST_AGREED);
        let remembered = match &name {
            Err(_no_text) => Err(NotRemembered::NameIsNoText),
            Ok(_) if !is_kept => Err(NotRemembered::NoProject),
            Ok(name) => self
                .change(book, &|document| {
                    if let Some(mut entry) = earlier(document) {
                        add(&mut entry.git, now.clone(), MOST_AGREED);
                        put(document, name, &entry);
                    }
                })
                .map_err(NotRemembered::from),
        };
        let answers = match &remembered {
            Ok(_) => Answers::In(book.clone()),
            Err(_) => Answers::OnlyNow(agreed),
        };
        let git = TrustedGit::after(question, project, answers).ok_or(CannotTrust::Unreadable)?;
        Ok(GrantedGit { git, remembered })
    }

    /// Gives a project an id in its `wrensmith.toml`, when that file is there and has none.
    ///
    /// Call this after the user saved a setting of the project, and at no other moment. A file that
    /// nobody asked for gets in the way when Git switches to a branch that has it. On a branch without
    /// the id, the project gets the one that the app already knows.
    ///
    /// # Errors
    ///
    /// Returns a [`NoId`] when a file cannot be read or changed. A broken file with answers stays as it is
    /// and the project gets no id, because it could get a second one.
    pub fn give_id(&self, project: &TrustedProject) -> Result<Changed, NoId> {
        let root = project.root();
        let path = root.resolve(id::FILE)?;
        if !path.absolute().is_file() || id::read(root) != FoundId::None {
            return Ok(Changed::default());
        }
        let mark = project.folder_mark();
        let book = self.book(mark);
        let name = book.name(root);
        let document = book.read()?;
        let entry = document.and_then(|document| find(&document, name.as_deref()?));
        let is_the_folder = mark.is_some() && project.is_the_folder().is_ok();
        let entry = entry.filter(|entry| is_the_folder && entry.folder.as_ref() == mark);
        let has_answer = entry.is_some();
        let known = entry.and_then(|entry| ProjectId::parse(&entry.id?));
        let is_known = known.is_some();
        let id = match known {
            Some(id) => id,
            None => ProjectId::new().map_err(NoId::Random)?,
        };
        let mut changed = id::give(&path, &id)?;
        if has_answer && !is_known {
            let answers = self.change(book, &|document| {
                if let Some(table) = name.as_deref().and_then(|name| table(document, name))
                    && !table.contains_key("id")
                {
                    table.insert("id", value(id.as_str()));
                }
            })?;
            // Somebody can break that file between the two moments.
            changed.set_aside = changed.set_aside.or(answers.set_aside);
        }
        Ok(changed)
    }

    /// Trusts a project that the app has just made from its own template.
    ///
    /// A folder above it can still name programs, for example in `.cargo/config.toml`. Then nothing comes back,
    /// and the user has to answer as for any other project. That is also so when the question is about another
    /// folder, also one that took the place of the new one, when it has an adapter, or when its look did not get
    /// to these files. When only Git would start something there, the project is
    /// trusted and [`Granted::git`] says that the question about Git is open.
    #[must_use]
    pub fn trust_new(&self, created: &Created, question: &TrustQuestion) -> Option<Granted> {
        let is_about = question.root.folder() == created.root().folder()
            && created.is_marked(question.folder.as_ref());
        let names_nothing = question.program_settings.is_empty() && question.adapters.is_empty();
        let may = is_about && names_nothing;
        may.then(|| self.trust(question, question.git_settings.is_empty()).ok())?
    }

    /// Takes an answer back. Programs that run already keep running, and every proof that rests on the
    /// answer ends at once, in every window. An answer in the file also ends in another app.
    ///
    /// # Errors
    ///
    /// Returns an error when the file cannot be changed.
    pub fn forget(&self, root: &ProjectRoot) -> Result<Changed, ChangeError> {
        let leave_out = |book: &Book| {
            let Some(name) = book.name(root) else {
                return Ok(Changed::default());
            };
            self.change(book, &|document| {
                let projects = document.get_mut(PROJECTS);
                if let Some(projects) = projects.and_then(Item::as_array_of_tables_mut) {
                    projects.retain(|table| folder(table) != Some(&name));
                }
            })
        };
        leave_out(&self.now)?;
        leave_out(&self.file)
    }

    fn remember(
        &self,
        book: &Book,
        question: &TrustQuestion,
        saw_git: bool,
    ) -> Result<Changed, NotRemembered> {
        let name = book
            .name(&question.root)
            .ok_or(NotRemembered::NameIsNoText)?;
        let changed = self.change(book, &|document| {
            let entry = Entry::with_answer(Some(document), Some(&name), question, saw_git);
            put(document, &name, &entry);
        })?;
        if let Some(mark) = &question.folder {
            book.hold(&name, mark);
        }
        Ok(changed)
    }

    fn change(&self, book: &Book, edit: &dyn Fn(&mut DocumentMut)) -> Result<Changed, ChangeError> {
        book.change(&self.lock, edit)
    }
}

pub(super) fn folder(table: &Table) -> Option<&str> {
    table.get("folder")?.as_str()
}

fn text(path: &Path) -> String {
    // Windows writes `\`, and the same folder can be opened from Linux.
    path.to_string_lossy().replace('\\', "/")
}

fn programs_for_ai(question: &TrustQuestion) -> impl Iterator<Item = Foreign<PathBuf>> {
    let files = question.ai_files.iter();
    files
        .filter(|file| file.can_start_programs)
        .map(|file| file.path.clone())
}

/// Says whether Git may run, after these answers of the user.
fn git(
    question: &TrustQuestion,
    project: &TrustedProject,
    agreed: &[String],
    answers: Answers,
) -> GitTrust {
    if let Some(why) = &question.git_refuses {
        return GitTrust::Refused(why.clone());
    }
    match &question.git {
        Some(now) if !agreed.contains(now) => GitTrust::Changed,
        None if is_only_late(question.git_settings.iter().map(|setting| setting.kind)) => {
            GitTrust::TookTooLong
        }
        _ => TrustedGit::after(question, project, answers)
            .map_or(GitTrust::Unreadable, |git| GitTrust::Trusted(Box::new(git))),
    }
}

/// Puts an answer at the end of a list. The oldest leaves when there are too many.
fn add(list: &mut Vec<String>, answer: String, most: usize) {
    list.retain(|earlier| *earlier != answer);
    list.push(answer);
    drop(list.drain(..list.len().saturating_sub(most)));
}

impl Entry {
    /// Says whether these answers are about the project that is in the folder now.
    fn is_about(&self, question: &TrustQuestion) -> bool {
        // Anyone can copy an id, and nobody can choose the number of a folder on this disk.
        let is_the_folder = question.folder.is_some() && question.folder == self.folder;
        is_the_folder && self.is_the_project(question)
    }

    fn is_the_project(&self, question: &TrustQuestion) -> bool {
        match (&question.id, &self.id) {
            (FoundId::Known(now), Some(then)) => now.as_str() == then,
            // A branch from before the file was committed has no id, and somebody can add one later.
            (FoundId::Known(_), None) | (FoundId::None, _) => true,
            (FoundId::Unreadable, _) => false,
        }
    }

    /// Adds the answer to the earlier ones about this project. Those about another project in the same
    /// place say nothing, so they go.
    fn with_answer(
        document: Option<&DocumentMut>,
        name: Option<&str>,
        question: &TrustQuestion,
        saw_git: bool,
    ) -> Self {
        let earlier = document
            .zip(name)
            .and_then(|(document, name)| find(document, name))
            .filter(|entry| entry.is_about(question));
        let mut entry = earlier.unwrap_or_default();
        entry.folder.clone_from(&question.folder);
        if let FoundId::Known(id) = &question.id {
            entry.id = Some(id.as_str().to_owned());
        }
        add(
            &mut entry.programs,
            question.fingerprint.clone(),
            MOST_AGREED,
        );
        if let Some(git) = question
            .git
            .as_ref()
            .filter(|_| saw_git && question.git_refuses.is_none())
        {
            add(&mut entry.git, git.clone(), MOST_AGREED);
        }
        for file in programs_for_ai(question) {
            add(&mut entry.ai_files, text(file.raw()), MOST_AI_FILES);
        }
        entry
    }
}

pub(super) fn find(document: &DocumentMut, name: &str) -> Option<Entry> {
    let projects = document.get(PROJECTS)?.as_array_of_tables()?;
    let table = projects.iter().find(|table| folder(table) == Some(name))?;
    let list = |key: &str| -> Vec<String> {
        let list = table.get(key).and_then(Item::as_array);
        list.into_iter()
            .flatten()
            .filter_map(|one| one.as_str().map(ToOwned::to_owned))
            .collect()
    };
    Some(Entry {
        id: match table.get("id") {
            None => None,
            Some(id) => Some(ProjectId::parse(id.as_str()?)?.as_str().to_owned()),
        },
        folder: table
            .get(FOLDER)
            .and_then(Item::as_str)
            .and_then(|text| FolderMark::try_from(text.to_owned()).ok()),
        programs: list("programs"),
        git: list("git"),
        ai_files: list("ai_files"),
    })
}

pub(super) fn table<'a>(document: &'a mut DocumentMut, name: &str) -> Option<&'a mut Table> {
    let projects = document.get_mut(PROJECTS)?.as_array_of_tables_mut()?;
    projects
        .iter_mut()
        .find(|table| folder(table) == Some(name))
}

/// Writes the answers about a folder at the end of the file, in place of the earlier ones.
fn put(document: &mut DocumentMut, name: &str, entry: &Entry) {
    let mut table = Table::new();
    table.insert("folder", value(name));
    if let Some(id) = &entry.id {
        table.insert("id", value(id.as_str()));
    }
    if let Some(folder) = &entry.folder {
        table.insert(FOLDER, value(folder.as_str()));
    }
    for (key, list) in [
        ("programs", &entry.programs),
        ("git", &entry.git),
        ("ai_files", &entry.ai_files),
    ] {
        if !list.is_empty() {
            table.insert(key, value(list.iter().collect::<Array>()));
        }
    }
    let item = document
        .entry(PROJECTS)
        .or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()));
    if !item.is_array_of_tables() {
        *item = Item::ArrayOfTables(ArrayOfTables::new());
    }
    if let Some(projects) = item.as_array_of_tables_mut() {
        projects.retain(|table| folder(table) != Some(name));
        while projects.len() >= MOST {
            projects.remove(0);
        }
        projects.push(table);
    }
}
