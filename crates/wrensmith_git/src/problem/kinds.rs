// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::path::PathBuf;

use wrensmith_process::StartError;
use wrensmith_project::trust::TrustEnded;
use wrensmith_project::{Foreign, SaveError};

use crate::names::{AddressProblem, BranchName, CommitId, RepoPath};
use crate::state::{
    GoingOn, {LostSteps, OpenStep},
};

/// What went wrong.
///
/// The ones that Git itself found come from its words in English. When it says something new, that is
/// [`Problem::Other`], and the words still tell it.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Problem {
    /// Git is not on this computer any more.
    #[error("Git is not installed")]
    NoGit,
    /// The person chose this file for Git, and it is not there or is no program. No other Git is started
    /// in its place.
    #[error("the Git that the person chose is not there")]
    ChosenGitIsNotThere(PathBuf),
    /// The settings or hooks of Git are not those that the person agreed to. Ask about Git again.
    #[error("the person has to answer about Git first")]
    AskAboutTrust(#[source] TrustEnded),
    /// The project lies in no repository. `wrensmith_build::start_repository` makes one.
    #[error("the project lies in no Git repository")]
    NoRepository,
    /// The repository has no folder with files, as on a server.
    #[error("the repository has no folder with files")]
    NoFiles,
    /// The person stopped it.
    #[error("it was stopped")]
    Stopped,
    /// Git said nothing for a long time.
    #[error("Git gave no answer")]
    TookTooLong,
    /// Git was found and did not start. With [`StartError::NoAnswer`] it took too long.
    #[error("Git did not start")]
    DidNotStart(#[source] StartError),
    /// Git said more than fits into memory.
    #[error("Git said too much")]
    TooMuch,
    /// Git said something that this Wrensmith does not understand.
    #[error("the answer of Git was not understood")]
    StrangeAnswer,
    /// A file of the app or the project could not be read or written.
    #[error("a file could not be read or written")]
    Files(#[source] io::Error),
    /// A file of the project could not be saved. It is as it was.
    #[error("a file could not be saved")]
    NotSaved(#[source] SaveError),

    /// Something of Git goes on, and has to end first.
    #[error("Git is in the middle of something else")]
    GoingOn(GoingOn),
    /// Nothing goes on that could be ended.
    #[error("nothing goes on in this repository")]
    NothingGoesOn,
    /// Another program made a commit in between, so Git did not go back, or stopped halfway. Look again.
    #[error("another commit came in between, and Git did not go back")]
    HeadMoved,
    /// Git cannot read the list of submodules in `.gitmodules`. Its words name the line. Correct the file.
    #[error("the list of submodules cannot be read")]
    OddModules,
    /// Git began with this step and was ended, or somebody made other commits since then. Nothing tells
    /// whether the step is done, and doing it twice can undo work. Ask the person, and give the answer to
    /// [`Repository::go_on_after`](crate::Repository::go_on_after). Nothing changed.
    #[error("nobody knows whether a step of Git is done")]
    IsItDone(OpenStep),
    /// No list of Git has these steps of a rebase any more, and Git goes on without them. Show both lists.
    /// Offer [`Repository::leave`](crate::Repository::leave) first, and
    /// [`Repository::go_on_without`](crate::Repository::go_on_without). Nothing changed.
    #[error("steps of a rebase are in no list of Git any more")]
    StepsAreLost(LostSteps),
    /// The repository has no commit yet.
    #[error("the repository has no commit yet")]
    NoCommit,
    /// These files have parts from two sides, and nobody chose yet.
    #[error("files have a conflict")]
    Conflicts(Vec<RepoPath>),
    /// These files still have the lines that Git puts around a conflict (`<<<<<<<`). Ask the person whether
    /// that is meant so. [`NewCommit::marks_can_stay`](crate::NewCommit::marks_can_stay) says yes.
    #[error("files still have the marks of a conflict")]
    HasMarks(Vec<RepoPath>),
    /// These files, or the repository, changed since the person saw them. Look again.
    #[error("something changed in the meantime")]
    ChangedMeanwhile(Vec<RepoPath>),
    /// Another program made a commit before ours, several times in a row. Say that something commits here all the
    /// time, and that the person has to stop it first.
    #[error("another program commits all the time")]
    OthersKeepCommitting,

    /// Nothing was chosen.
    #[error("nothing was chosen")]
    NothingChosen,
    /// What was chosen is the same as in the last commit.
    #[error("there is nothing to commit")]
    NothingToCommit,
    /// A commit needs a message.
    #[error("the commit has no message")]
    NoMessage,
    /// Git does not know the name or the address of the person. See [`NextStep::SayWhoYouAre`].
    #[error("Git does not know who makes the commit")]
    NoIdentity,
    /// Something was put into the index in another program, and is neither in the file nor in the last
    /// commit. It would be gone.
    #[error("the index holds another version of a file")]
    IndexHasMore(Vec<RepoPath>),
    /// These are repositories of their own, and no files.
    #[error("another repository cannot be chosen here")]
    AnotherRepository(Vec<RepoPath>),
    /// Only the whole of these files can be chosen: something with a conflict, a link, or a file that a
    /// filter such as Git LFS changes.
    #[error("no single lines can be chosen here")]
    OnlyWhole(Vec<RepoPath>),
    /// The checkpoint does not have these files, so nothing would bring them back.
    #[error("the checkpoint does not have all of the files")]
    NotInCheckpoint(Vec<RepoPath>),
    /// Somebody wrote into files while they were thrown away, or made a new lock while the old one was looked
    /// at. What was there is in this folder now, and in no other place.
    #[error("files changed while they were moved away, and lie in {} now", .0.display())]
    KeptElsewhere(PathBuf),
    /// The app does not know whether it made this folder, or it is gone. Nothing changed.
    #[error("the app does not know the folder {}", .0.display())]
    NotOurFolder(PathBuf),
    /// The disk with this folder of the app cannot lock a file, so another window could disturb it. Nothing
    /// changed.
    #[error("the disk with {} cannot lock files", .0.display())]
    NoLock(PathBuf),
    /// These files lie on another disk than the first folder of the repository, and cannot be exchanged in
    /// one step there. Nothing changed. Throw them away in the program that they belong to.
    #[error("files of the project lie on another disk")]
    OnAnotherDisk(Vec<RepoPath>),
    /// Another program made this commit in the same moment, and one of the two commits takes the other
    /// back. Both are in the history, and the files on the disk are as they were.
    #[error(
        "another program made commit {0} in the same moment, and one of the two takes the other back"
    )]
    Crossed(CommitId),

    /// These files would be written over, also ones that Git ignores. Nothing changed.
    #[error("files with changes would be written over")]
    WouldOverwrite(Vec<RepoPath>),
    /// These files have changes, and a rebase needs a clean folder.
    #[error("files have changes that are in no commit")]
    HasChanges(Vec<RepoPath>),
    /// No branch leads to the present commit, so its work would be out of sight.
    #[error("no branch leads to the present commit")]
    NoBranchLeadsHere {
        /// The commit.
        commit: CommitId,
    },
    /// The branch has work that is nowhere else.
    #[error("the branch is not merged")]
    NotMerged {
        /// The branch.
        branch: BranchName,
        /// Its last commit.
        last: CommitId,
    },
    /// There is a branch with this name, or with a name that does not fit beside it.
    #[error("the name of the branch is taken")]
    NameTaken,
    /// There is no such branch, tag or commit.
    #[error("there is no such branch or commit")]
    NoSuchPlace,
    /// The branch is open, here or in another folder of the repository.
    #[error("the branch is in use")]
    BranchInUse(BranchName),
    /// The name begins with `-` or has another form that Git takes for something else.
    #[error("the name cannot be used")]
    OddName,

    /// The branch belongs to no branch on a server.
    #[error("the branch belongs to none on a server")]
    NoUpstream,
    /// The repository knows no server, or not this one.
    #[error("the repository knows no such server")]
    NoRemote,
    /// You and the server both have new commits. Choose how to join them.
    #[error("the branch and the server both have new commits")]
    Diverged {
        /// How many commits only you have.
        ahead: u64,
        /// How many only the server has.
        behind: u64,
    },
    /// The server has commits that you do not have. Pull first.
    #[error("the server has newer commits")]
    ServerHasMore,
    /// The branch on the server is not at the commit any more that the person saw.
    #[error("the branch on the server changed in the meantime")]
    ServerMoved,
    /// The server said no, for a reason of its own such as a protected branch.
    #[error("the server refused it")]
    ServerRefused(Foreign<String>),
    /// The server takes no file of this size.
    #[error("a file is too large for the server")]
    FileTooLarge,
    /// The two have no commit in common.
    #[error("the two histories have nothing in common")]
    Unrelated,
    /// Git does not get this address from us.
    #[error("the address cannot be used")]
    Address(#[source] AddressProblem),
    /// There is something in this folder already.
    #[error("the folder is not empty")]
    FolderTaken(PathBuf),

    /// A hook of the repository or of the person said no. Its words are the reason.
    #[error("a hook stopped it")]
    Hook(Foreign<String>),
    /// The commit could not be signed.
    #[error("the commit could not be signed")]
    Signing,
    /// The server did not take the sign-in, or there was none.
    #[error("the sign-in did not work")]
    SignIn,
    /// The person did not answer a question of Git or SSH.
    #[error("a question of Git got no answer")]
    NotAnswered,
    /// There is no project at this address, or the sign-in may not see it. Servers do not tell which.
    #[error("the server knows no such project")]
    NotThere,
    /// The server cannot be reached.
    #[error("the server cannot be reached")]
    Unreachable,
    /// The connection ended halfway.
    #[error("the connection to the server broke")]
    ConnectionBroke,
    /// The certificate of the server is not in order.
    #[error("the certificate of the server is not trusted")]
    Certificate,
    /// SSH knows the server with another key, or the person did not agree to a new one.
    #[error("the key of the server is not trusted")]
    ServerKey,
    /// The disk is full.
    #[error("the disk is full")]
    DiskFull,
    /// Something in the repository is locked. Another program works there, or a Git was ended there and could
    /// not clean up. [`Repository::locks`](crate::Repository::locks) says which.
    #[error("the repository is locked")]
    Locked,
    /// A filter for files did not work.
    #[error("a filter for files did not work")]
    Filter {
        /// Whether it was Git LFS, which may not be installed.
        is_lfs: bool,
    },
    /// Git said something that has no type here.
    #[error("Git could not do it")]
    Other,
}

/// What helps. The app has a text and a button for each.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum NextStep {
    /// Install Git. `wrensmith_build::computer` has the page for each system.
    InstallGit,
    /// Choose another file for Git in the settings, or put the setting back.
    ChooseGit,
    /// Show what Git would start, and ask.
    AskAboutTrust,
    /// Start a repository for the project.
    MakeRepository,
    /// Look again at what there is.
    LookAgain,
    /// Go on with what goes on, or leave it.
    FinishFirst,
    /// Choose in the files with a conflict.
    SolveConflicts,
    /// Tell Git the name and the address, with [`SAY_WHO_YOU_ARE`](Self::SAY_WHO_YOU_ARE) in a terminal.
    SayWhoYouAre,
    /// Commit the files or throw their changes away.
    CommitFirst,
    /// Move the files that would be written over to another place.
    MoveFiles,
    /// Make a branch for the present commit.
    MakeBranch,
    /// Take another name.
    ChooseAnotherName,
    /// Choose the server and the name of the branch there.
    ChooseServer,
    /// Get the new commits first.
    Pull,
    /// Choose between merge and rebase.
    ChooseHowToJoin,
    /// Use Git LFS for large files.
    UseLfs,
    /// Install Git LFS, from <https://git-lfs.com>.
    InstallLfs,
    /// Correct the address.
    CheckAddress,
    /// Read the words of the hook, and correct what it names.
    ReadTheWords,
    /// Check the token or the SSH key.
    CheckSignIn,
    /// Look at the network and try again.
    CheckNetwork,
    /// Make room on the disk.
    MakeRoom,
    /// Show what [`Repository::locks`](crate::Repository::locks) finds, and offer to remove a lock that was
    /// left behind. When it finds none, try again.
    LookAtLocks,
    /// Show the commits since then, and let the person say whether the step is done.
    SayIfItIsDone,
    /// Show both lists, and offer to leave or to go on without the lost steps.
    LeaveOrGoOnWithout,
    /// Wait for the other program and try again.
    TryAgain,
    /// Nothing special helps.
    Nothing,
}

impl NextStep {
    /// The commands that tell Git who makes the commits, with places to fill in.
    ///
    /// The app does not write into the settings of Git by itself.
    /// <https://git-scm.com/book/en/v2/Getting-Started-First-Time-Git-Setup#_your_identity>
    pub const SAY_WHO_YOU_ARE: [&'static str; 2] = [
        "git config --global user.name \"Your Name\"",
        "git config --global user.email \"you@example.com\"",
    ];
}

impl Problem {
    /// Returns what helps.
    #[must_use]
    pub const fn next_step(&self) -> NextStep {
        match self {
            Self::NoGit => NextStep::InstallGit,
            Self::ChosenGitIsNotThere(_) => NextStep::ChooseGit,
            Self::AskAboutTrust(_) => NextStep::AskAboutTrust,
            Self::NoRepository => NextStep::MakeRepository,
            Self::GoingOn(_) => NextStep::FinishFirst,
            Self::Conflicts(_) | Self::HasMarks(_) => NextStep::SolveConflicts,
            Self::ChangedMeanwhile(_)
            | Self::NoSuchPlace
            | Self::ServerMoved
            | Self::HeadMoved
            | Self::Crossed(_) => NextStep::LookAgain,
            Self::NoIdentity => NextStep::SayWhoYouAre,
            Self::HasChanges(_) => NextStep::CommitFirst,
            Self::WouldOverwrite(_) => NextStep::MoveFiles,
            Self::NoBranchLeadsHere { .. } => NextStep::MakeBranch,
            Self::NameTaken | Self::OddName => NextStep::ChooseAnotherName,
            Self::NoUpstream | Self::NoRemote => NextStep::ChooseServer,
            Self::Diverged { .. } => NextStep::ChooseHowToJoin,
            Self::ServerHasMore => NextStep::Pull,
            Self::FileTooLarge => NextStep::UseLfs,
            Self::Address(_) | Self::NotThere | Self::FolderTaken(_) => NextStep::CheckAddress,
            Self::Hook(_)
            | Self::ServerRefused(_)
            | Self::Signing
            | Self::OddModules
            | Self::Filter { is_lfs: false }
            | Self::Other => NextStep::ReadTheWords,
            Self::SignIn | Self::NotAnswered | Self::ServerKey | Self::Certificate => {
                NextStep::CheckSignIn
            }
            Self::Unreachable | Self::ConnectionBroke => NextStep::CheckNetwork,
            Self::DiskFull => NextStep::MakeRoom,
            Self::IsItDone(_) => NextStep::SayIfItIsDone,
            Self::StepsAreLost(_) => NextStep::LeaveOrGoOnWithout,
            Self::Locked => NextStep::LookAtLocks,
            Self::TookTooLong
            | Self::OthersKeepCommitting
            | Self::DidNotStart(StartError::NoAnswer(_)) => NextStep::TryAgain,
            Self::Filter { is_lfs: true } => NextStep::InstallLfs,
            Self::NoFiles
            | Self::Stopped
            | Self::DidNotStart(_)
            | Self::TooMuch
            | Self::StrangeAnswer
            | Self::Files(_)
            | Self::NotSaved(_)
            | Self::NothingGoesOn
            | Self::NoCommit
            | Self::NothingChosen
            | Self::NothingToCommit
            | Self::NoMessage
            | Self::IndexHasMore(_)
            | Self::AnotherRepository(_)
            | Self::OnlyWhole(_)
            | Self::NotInCheckpoint(_)
            | Self::KeptElsewhere(_)
            | Self::NotOurFolder(_)
            | Self::NoLock(_)
            | Self::OnAnotherDisk(_)
            | Self::NotMerged { .. }
            | Self::BranchInUse(_)
            | Self::Unrelated => NextStep::Nothing,
        }
    }
}
