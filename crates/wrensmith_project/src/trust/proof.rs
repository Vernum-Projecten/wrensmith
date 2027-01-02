// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::Path;
use std::time::Duration;

use super::book::Book;
use super::file::Entry;
use super::git::{GitPlace, GitRefuses, lies_between, refuses_new};
use super::question::{OwnFolders, TrustQuestion, current_fingerprint, current_fingerprint_of_git};
use super::{FolderMark, FolderNow};
use crate::look::budget::TIME;
use wrensmith_place::{ProjectPath, ProjectRoot, look_again};

/// The proof that the user trusts a project.
///
/// Only [`TrustFile`](super::TrustFile) makes one. Ask for it in every function that runs
/// something of a project or in its folder. Git needs a [`TrustedGit`].
///
/// ```compile_fail,E0451
/// use wrensmith_project::{ProjectRoot, trust::TrustedProject};
/// fn sneak_in(root: ProjectRoot) -> TrustedProject {
///     TrustedProject { root }
/// }
/// ```
#[derive(Clone, Debug)]
pub struct TrustedProject {
    root: ProjectRoot,
    own: OwnFolders,
    answers: Answers,
    folder: Option<FolderMark>,
    /// How long each new look may take.
    time: Duration,
}

/// The time for a look is no part of what the user agreed to. So a slower look later is no other project, and
/// ends nothing that runs.
impl PartialEq for TrustedProject {
    fn eq(&self, other: &Self) -> bool {
        let Self {
            root,
            own,
            answers,
            folder,
            time: _,
        } = self;
        *root == other.root
            && *own == other.own
            && *answers == other.answers
            && *folder == other.folder
    }
}

impl Eq for TrustedProject {}

/// Where the answers are that a proof rests on.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Answers {
    /// Here. The user can take them back there, in any window.
    In(Book),
    /// Nowhere, because they could not be kept. These hold until the app ends.
    OnlyNow(Vec<String>),
}

impl Answers {
    /// Returns what the user agreed to, or nothing when that was taken back.
    fn agreed(
        &self,
        project: &TrustedProject,
        list: impl FnOnce(Entry) -> Vec<String>,
    ) -> Result<Vec<String>, TrustEnded> {
        match self {
            Self::In(book) => {
                let entry = book.answers(&project.root);
                let entry = entry.map_err(|_reason| TrustEnded::NoAnswers)?;
                match entry {
                    Some(entry) if entry.folder == project.folder => Ok(list(entry)),
                    _ => Err(TrustEnded::TakenBack),
                }
            }
            Self::OnlyNow(agreed) => Ok(agreed.clone()),
        }
    }
}

/// The proof that the user agreed to what Git starts in a project.
///
/// Settings and hooks of Git can change without a change in the project itself, so a
/// [`TrustedProject`] says nothing about them. Only [`TrustFile`](super::TrustFile) makes this proof.
///
/// ```compile_fail,E0451
/// use wrensmith_project::trust::{TrustedGit, TrustedProject};
/// fn sneak_in(project: TrustedProject) -> TrustedGit {
///     TrustedGit { project }
/// }
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TrustedGit {
    project: TrustedProject,
    answers: Answers,
}

/// Why the answer of the user does not hold any more, so that nothing may start.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum TrustEnded {
    /// The settings that decide which programs start are not those that the user saw.
    #[error("the settings that name programs are not those that the user agreed to")]
    ProgramsChanged,
    /// The settings and hooks of Git are not those that the user saw. Ask about Git only.
    #[error("the settings and hooks of Git are not those that the user agreed to")]
    GitChanged,
    /// The file with the answers is gone, broken, from a newer version or cannot be read. Asking again
    /// writes a new one when that is possible, and [`TrustFile::look_up`](super::TrustFile::look_up) says
    /// what is wrong with it.
    #[error("the file with the answers about trust cannot be used")]
    NoAnswers,
    /// The user took the trust back.
    #[error("the user took the trust back")]
    TakenBack,
    /// Another repository lies between the folder where Git would run and the project. Git would take
    /// that one, and nobody was asked about it.
    #[error("another Git repository lies in this folder")]
    AnotherRepository,
    /// Git itself does not work in this repository, because it belongs to another user or because the
    /// settings of the user say so. [`TrustQuestion::git_refuses`] has the reason.
    #[error("Git does not work in this repository")]
    GitRefuses,
    /// One of these settings cannot be read, so nobody knows what it starts.
    #[error("a file that names programs cannot be read")]
    Unreadable,
    /// The time for the look was over, on a busy computer or a slow disk. Nothing starts now, and the answer holds
    /// when a whole look agrees.
    #[error("the look at what the project starts took too long")]
    TookTooLong,
    /// Another folder stands in the place of the one that the user trusted.
    #[error("another folder stands in this place now")]
    AnotherFolder,
    /// The folder is not there now, for example because its disk is away for a moment. Ask nothing, and look
    /// again when something is there. The answer holds again when the same folder comes back.
    #[error("the folder is not there")]
    Away,
    /// The folder is there, and the app may not look into it or cannot at this moment. Nothing starts, and the
    /// answer holds again when that works.
    #[error("the folder cannot be looked into")]
    Closed,
    /// The disk was away, and it says too little about itself, as those with FAT or exFAT do. Nobody can
    /// tell it apart from another one like it, so ask again.
    #[error("the disk was away, and it cannot be told apart from another one")]
    DiskWasAway,
}

impl TrustEnded {
    /// Whether another look a moment later can say something else, because the system did not let us read.
    const fn passes(self) -> bool {
        matches!(self, Self::Closed | Self::Unreadable)
    }
}

impl TrustedProject {
    /// Makes the proof, unless a file that names programs cannot be read.
    pub(super) fn after(question: &TrustQuestion, answers: Answers) -> Option<Self> {
        question.unreadable.is_empty().then(|| Self {
            root: question.root.clone(),
            own: question.own.clone(),
            answers,
            folder: question.folder.clone(),
            time: question.time.max(TIME),
        })
    }

    /// Returns the folder of the project.
    #[must_use]
    pub const fn root(&self) -> &ProjectRoot {
        &self.root
    }

    /// Returns how long each new look may take. A project that needed more time to open gets more.
    #[must_use]
    pub const fn time_to_look(&self) -> Duration {
        self.time
    }

    /// Whether another proof is about the same folder, also when one of them knows more settings of the user.
    #[must_use]
    pub fn has_the_folder_of(&self, other: &Self) -> bool {
        self.root == other.root && self.folder == other.folder
    }

    /// Whether another proof is about the same folder in another place, because it moved on its disk. A disk that says
    /// too little never tells.
    #[must_use]
    pub fn moved_to(&self, other: &Self) -> bool {
        let mark = |it: &Self| it.folder.clone().filter(FolderMark::lasts);
        self.root != other.root && mark(self).is_some_and(|own| mark(other) == Some(own))
    }

    /// Looks again whether the project names only programs that the user saw.
    ///
    /// The files can change while the project is open, for example with a pull. Call this before
    /// something starts that reads them, such as Cargo. It reads a few small files.
    ///
    /// # Errors
    ///
    /// Returns a [`TrustEnded`] when the user has to be asked again.
    pub fn still_holds(&self) -> Result<(), TrustEnded> {
        look_again(|| self.holds_now(), |why| why.passes())
    }

    fn holds_now(&self) -> Result<(), TrustEnded> {
        self.is_the_folder_now()?;
        let agreed = self.answers.agreed(self, |entry| entry.programs)?;
        let now = current_fingerprint(&self.root, &self.own, self.time)?;
        if agreed.contains(&now) {
            Ok(())
        } else {
            Err(TrustEnded::ProgramsChanged)
        }
    }

    /// Says why Git itself would not work in a new repository of this project, or nothing when it would.
    ///
    /// `git init` works in a folder of somebody else, and every command after it does not.
    #[must_use]
    pub fn refuses_a_repository(&self) -> Option<GitRefuses> {
        refuses_new(self.root.folder(), &self.own)
    }

    /// Says whether a question is about the folder that this proof is about.
    pub(super) fn is_about(&self, question: &TrustQuestion) -> bool {
        self.root.folder() == question.root.folder() && self.folder == question.folder
    }

    /// Looks only whether the folder that the user trusted is still in its place.
    ///
    /// It asks the disk and reads no file, so it can be called often: when a window comes to the front, and
    /// before something reads or writes in the project. Call it in the background, because a disk of a
    /// network can take long.
    ///
    /// # Errors
    ///
    /// Returns [`TrustEnded::Away`], [`TrustEnded::Closed`], [`TrustEnded::AnotherFolder`],
    /// [`TrustEnded::DiskWasAway`] or [`TrustEnded::TakenBack`].
    pub fn is_the_folder(&self) -> Result<(), TrustEnded> {
        look_again(|| self.is_the_folder_now(), |why| why.passes())
    }

    fn is_the_folder_now(&self) -> Result<(), TrustEnded> {
        let Answers::In(book) = &self.answers else {
            return self.stands_there();
        };
        let now = self.stands_there();
        if matches!(now, Err(TrustEnded::Away | TrustEnded::DiskWasAway)) {
            self.note_that_it_was_away();
        }
        now?;
        // The disk can be back, after somebody saw that it was away.
        let mark = self.folder.as_ref();
        mark.map_or(Ok(()), |mark| book.is_about(&self.root, mark))
    }

    /// Ends the answer of this proof when another process saw that the folder was away, and its disk says too little to be
    /// known again. The folder can be back before this process looks itself.
    ///
    /// On any other disk this does nothing, because there a look tells whether it is the same folder.
    pub fn note_that_it_was_away(&self) {
        if let (Answers::In(book), Some(mark)) = (&self.answers, &self.folder) {
            book.note_that_it_was_away(&self.root, mark);
        }
    }

    fn stands_there(&self) -> Result<(), TrustEnded> {
        let folder = self.root.folder();
        // Without a mark there is no proof, so this is only for a system that stops telling about it.
        let mark = self.folder.as_ref().ok_or(TrustEnded::AnotherFolder)?;
        match mark.now(folder) {
            FolderNow::Same => Ok(()),
            FolderNow::Away => Err(TrustEnded::Away),
            FolderNow::Closed => Err(TrustEnded::Closed),
            FolderNow::Another => {
                let now = FolderMark::of(folder, true);
                let is_here = now.is_some_and(|now| now.has_the_connection_of(mark));
                Err(if mark.lasts() || is_here {
                    TrustEnded::AnotherFolder
                } else {
                    TrustEnded::DiskWasAway
                })
            }
        }
    }

    /// Marks a folder of the project, such as the one with the `Cargo.toml`, for a process that gets only a
    /// path. It has to compare it each time before it opens or writes something there.
    ///
    /// # Errors
    ///
    /// Returns a [`TrustEnded`] when the folder of the project is not the one that the user trusted.
    pub fn mark_of(&self, folder: &ProjectPath) -> Result<FolderMark, TrustEnded> {
        self.mark_with(folder, FolderMark::of)
    }

    /// Does [`Self::mark_of`] with this way to make a mark.
    pub(super) fn mark_with(
        &self,
        folder: &ProjectPath,
        make: impl Fn(&Path, bool) -> Option<FolderMark>,
    ) -> Result<FolderMark, TrustEnded> {
        let is_doubted = self.folder.as_ref().is_some_and(|mark| !mark.lasts());
        let marked = || {
            self.is_the_folder_now()?;
            let mark = make(folder.absolute(), is_doubted).ok_or(TrustEnded::Closed)?;
            // Another one could have come in between.
            self.is_the_folder_now()?;
            Ok(mark)
        };
        look_again(marked, |why: &TrustEnded| why.passes())
    }

    pub(super) const fn folder_mark(&self) -> Option<&FolderMark> {
        self.folder.as_ref()
    }
}

impl TrustedGit {
    /// Makes the proof, unless a file that Git reads cannot be read.
    pub(super) fn after(
        question: &TrustQuestion,
        project: &TrustedProject,
        answers: Answers,
    ) -> Option<Self> {
        let may_run = question.git.is_some() && question.git_refuses.is_none();
        may_run.then(|| Self {
            project: project.clone(),
            answers,
        })
    }

    /// Returns the folder of the project.
    #[must_use]
    pub const fn root(&self) -> &ProjectRoot {
        self.project.root()
    }

    /// Looks again whether Git would start only what the user saw.
    ///
    /// A change in the settings of Cargo ends nothing here, so Git can still take it back.
    ///
    /// # Errors
    ///
    /// Returns a [`TrustEnded`] when the user has to be asked again.
    pub fn still_holds(&self) -> Result<(), TrustEnded> {
        self.place().map(drop)
    }

    /// Looks again like [`TrustedGit::still_holds`], and says which repository was looked at. Nothing
    /// means that the project lies in none.
    ///
    /// # Errors
    ///
    /// Returns a [`TrustEnded`] when the user has to be asked again.
    pub fn place(&self) -> Result<Option<GitPlace>, TrustEnded> {
        self.place_from(self.root().folder())
    }

    /// `asked` is the folder where Git would run, which counts for `safe.directory = .`.
    fn place_from(&self, asked: &Path) -> Result<Option<GitPlace>, TrustEnded> {
        look_again(|| self.place_now(asked), |why| why.passes())
    }

    fn place_now(&self, asked: &Path) -> Result<Option<GitPlace>, TrustEnded> {
        self.project.is_the_folder_now()?;
        let agreed = self.answers.agreed(&self.project, |entry| entry.git)?;
        let TrustedProject {
            root, own, time, ..
        } = &self.project;
        let (now, place) = current_fingerprint_of_git(root, asked, own, *time)?;
        if agreed.contains(&now) {
            Ok(place)
        } else {
            Err(TrustEnded::GitChanged)
        }
    }

    /// Looks again for a program that runs in a folder of the project.
    ///
    /// `wrensmith_process` calls this before each program that gets this proof.
    ///
    /// # Errors
    ///
    /// Returns [`TrustEnded::AnotherRepository`] when Git could take another repository there, and
    /// another [`TrustEnded`] when the user has to be asked again.
    pub fn place_for(&self, folder: &Path) -> Result<Option<GitPlace>, TrustEnded> {
        // A link can have taken the place of the folder since somebody chose it.
        let now = self.root().resolve(folder);
        if !now.is_ok_and(|now| now.absolute() == folder) {
            return Err(TrustEnded::AnotherFolder);
        }
        if lies_between(self.root(), folder) {
            return Err(TrustEnded::AnotherRepository);
        }
        self.place_from(folder)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::look_at;
    use crate::save::move_folder;
    use crate::trust::{AnswerLasts, AskBecause, Trust, TrustFile};
    use crate::{Build, Folders};

    /// The connection of a disk can come back on an older Linux, so somebody has to note what the app saw.
    #[test]
    fn another_disk_in_the_place_ends_the_answer_for_good() {
        let around = tempfile::tempdir().unwrap();
        let game = around.path().join("game");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("Cargo.toml"), "[package]\nname = \"game\"\n").unwrap();
        let file = TrustFile::new(&Folders::inside(around.path(), Build::Release));
        let own = OwnFolders::default().doubting_disks();
        let mut question = TrustQuestion::about(&look_at(&game).unwrap(), &own);
        // The answer was about a disk that is not the one there now.
        let mark = FolderMark::try_from("7-7@7-7".to_owned()).unwrap();
        question.folder = Some(mark.clone());
        assert_eq!(question.answer_lasts(), AnswerLasts::UntilTheDiskGoes);
        let project = file.user_trusts(&question).unwrap().project;
        let Answers::In(book) = &project.answers else {
            panic!("the answer was not kept");
        };
        assert_eq!(book.is_about(&project.root, &mark), Ok(()));
        assert_eq!(project.is_the_folder(), Err(TrustEnded::DiskWasAway));
        let after = book.is_about(&project.root, &mark);
        assert_eq!(after, Err(TrustEnded::DiskWasAway));
        // The user agrees to the disk that is there now. Something in the background still has the old proof
        // and the old question, and looks once more with each.
        let now = TrustQuestion::about(&look_at(&game).unwrap(), &own);
        let newer = file.user_trusts(&now).unwrap().project;
        assert_eq!(project.is_the_folder(), Err(TrustEnded::DiskWasAway));
        assert_eq!(newer.is_the_folder(), Ok(()));
        project.note_that_it_was_away();
        assert_eq!(newer.is_the_folder(), Ok(()));
        let old = file.look_up(&question).unwrap();
        assert!(matches!(old, Trust::Ask(AskBecause::DiskWasAway)));
        assert_eq!(newer.still_holds(), Ok(()));
    }

    #[test]
    fn a_mark_that_was_made_while_another_folder_came_is_no_mark() {
        let around = tempfile::tempdir().unwrap();
        let game = around.path().join("game");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("Cargo.toml"), "[package]\nname = \"game\"\n").unwrap();
        let file = TrustFile::new(&Folders::inside(around.path(), Build::Release));
        let question = TrustQuestion::about(&look_at(&game).unwrap(), &OwnFolders::default());
        let project = file.user_trusts(&question).unwrap().project;
        let place = project.root().resolve("").unwrap();
        assert!(project.mark_of(&place).is_ok());
        let marked = project.mark_with(&place, |folder, is_doubted| {
            // A virus scanner can hold the new file on Windows for a moment.
            move_folder(&game, &around.path().join("ours")).unwrap();
            std::fs::create_dir_all(&game).unwrap();
            std::fs::write(game.join("Cargo.toml"), "").unwrap();
            FolderMark::of(folder, is_doubted)
        });
        assert_eq!(marked, Err(TrustEnded::AnotherFolder));
    }

    /// Linux can give the number of a deleted folder to the next one, so nobody may wait for a look.
    #[cfg(target_os = "linux")]
    #[test]
    fn an_answer_ends_with_the_folder_that_it_is_about() {
        let around = tempfile::tempdir().unwrap();
        let game = around.path().join("game");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("Cargo.toml"), "[package]\nname = \"game\"\n").unwrap();
        let file = TrustFile::new(&Folders::inside(around.path(), Build::Release));
        let own = OwnFolders::default().doubting_disks();
        let question = TrustQuestion::about(&look_at(&game).unwrap(), &own);
        let project = file.user_trusts(&question).unwrap().project;
        let Answers::In(book) = &project.answers else {
            panic!("the answer was not kept");
        };
        let mark = project.folder.clone().unwrap();
        assert_eq!(book.is_about(&project.root, &mark), Ok(()));
        std::fs::remove_dir_all(&game).unwrap();
        let after = book.is_about(&project.root, &mark);
        assert_eq!(after, Err(TrustEnded::DiskWasAway));
    }

    #[cfg(unix)]
    #[test]
    fn what_cannot_be_read_for_a_moment_ends_nothing() {
        use std::os::unix::fs::PermissionsExt as _;
        use std::{fs, thread, time};

        let around = tempfile::tempdir().unwrap();
        let game = around.path().join("game");
        let settings = game.join(".cargo/config.toml");
        fs::create_dir_all(game.join(".cargo")).unwrap();
        fs::write(game.join("Cargo.toml"), "[package]\nname = \"game\"\n").unwrap();
        fs::write(&settings, "").unwrap();
        let file = TrustFile::new(&Folders::inside(around.path(), Build::Release));
        let question = TrustQuestion::about(&look_at(&game).unwrap(), &OwnFolders::default());
        let project = file.user_trusts(&question).unwrap().project;
        for (place, usual, ended) in [
            (&game, 0o755, TrustEnded::Closed),
            (&settings, 0o644, TrustEnded::Unreadable),
        ] {
            let allow = |mode| fs::set_permissions(place, fs::Permissions::from_mode(mode));
            allow(0o000).unwrap();
            assert_eq!(project.holds_now(), Err(ended));
            thread::scope(|scope| {
                let looks = scope.spawn(|| project.still_holds());
                thread::sleep(time::Duration::from_millis(100));
                allow(usual).unwrap();
                assert_eq!(looks.join().unwrap(), Ok(()));
            });
            allow(0o000).unwrap();
            assert_eq!(project.still_holds(), Err(ended), "it has an end");
            allow(usual).unwrap();
        }
    }

    /// A computer that was only busy ends no answer, and nothing starts before a whole look agrees.
    #[test]
    fn a_look_without_time_is_no_broken_file() {
        let around = tempfile::tempdir().unwrap();
        let game = around.path().join("game");
        let settings = game.join(".cargo/config.toml");
        for folder in [".cargo", ".git/objects", ".git/refs"] {
            std::fs::create_dir_all(game.join(folder)).unwrap();
        }
        for (file, text) in [
            ("Cargo.toml", "[package]\nname = \"game\"\n"),
            (".git/HEAD", "ref: refs/heads/main\n"),
            (".git/config", ""),
        ] {
            std::fs::write(game.join(file), text).unwrap();
        }
        let file = TrustFile::new(&Folders::inside(around.path(), Build::Release));
        let look = look_at(&game).unwrap();
        // What was enough to open the project on a slow disk is there for each look after it.
        let own = OwnFolders::default();
        let question = TrustQuestion::about_while(&look, &own, Duration::MAX, &|| true);
        let granted = file.user_trusts(&question.unwrap()).unwrap();
        let crate::trust::GitTrust::Trusted(mut git) = granted.git else {
            panic!("Git is not trusted");
        };
        let mut project = granted.project;
        assert_eq!([project.time, git.project.time], [Duration::MAX; 2]);
        assert_eq!(project.still_holds(), Ok(()));
        assert_eq!(git.still_holds(), Ok(()));
        // What is broken keeps its own name.
        std::fs::write(&settings, "[build").unwrap();
        assert_eq!(project.still_holds(), Err(TrustEnded::Unreadable));
        std::fs::remove_file(&settings).unwrap();
        let usual = TrustedProject {
            time: TIME,
            ..project.clone()
        };
        assert_eq!(usual, project, "the engine and the scenes stay");
        project.time = Duration::ZERO;
        git.project.time = Duration::ZERO;
        let late = Err(TrustEnded::TookTooLong);
        assert_eq!(project.still_holds(), late);
        assert_eq!(git.still_holds(), late);
    }

    /// Git and the engine wait as long as a build does.
    #[cfg(unix)]
    #[test]
    fn a_moment_ends_no_git_and_no_mark() {
        use std::os::unix::fs::PermissionsExt as _;
        use std::{cell, fs, thread, time};

        let around = tempfile::tempdir().unwrap();
        let game = around.path().join("game");
        for part in ["objects", "refs"] {
            fs::create_dir_all(game.join(".git").join(part)).unwrap();
        }
        let config = game.join(".git/config");
        fs::write(game.join("Cargo.toml"), "[package]\nname = \"game\"\n").unwrap();
        fs::write(game.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::write(&config, "").unwrap();
        let file = TrustFile::new(&Folders::inside(around.path(), Build::Release));
        let question = TrustQuestion::about(&look_at(&game).unwrap(), &OwnFolders::default());
        let granted = file.user_trusts(&question).unwrap();
        let crate::trust::GitTrust::Trusted(git) = granted.git else {
            panic!("Git is not trusted");
        };
        let allow = |mode| fs::set_permissions(&config, fs::Permissions::from_mode(mode));
        allow(0o000).unwrap();
        assert!(git.place_now(&game).is_err());
        thread::scope(|scope| {
            let looks = scope.spawn(|| git.still_holds());
            thread::sleep(time::Duration::from_millis(100));
            allow(0o644).unwrap();
            assert_eq!(looks.join().unwrap(), Ok(()));
        });

        let looks = cell::Cell::new(0);
        let make = |folder: &Path, is_doubted| {
            looks.set(looks.get() + 1);
            (looks.get() > 2).then(|| FolderMark::of(folder, is_doubted))?
        };
        let folder = granted.project.root.resolve("").unwrap();
        assert!(granted.project.mark_with(&folder, make).is_ok());
        assert_eq!(looks.get(), 3);
    }
}
