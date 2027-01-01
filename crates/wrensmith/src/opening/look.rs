// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What opening a project does in the background. It reads files and runs nothing.

use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui_kit::SharedString;
use wrensmith_project::create::Created;
use wrensmith_project::look::{FileProblemKind, Game, Look, Support, look_while};
use wrensmith_project::recent::{ProjectPlace, RecentProject};
use wrensmith_project::trust::{
    AskBecause, GitTrust, NewTrust, NotRemembered, Trust, TrustFile, TrustQuestion, TrustedProject,
};
use wrensmith_project::{Foreign, PathError, ProjectRoot, look};

use super::refusal::Refusal;
use crate::project::{Agreed, Found, Git};
use crate::tools::Own;

/// How long each of the two looks may take at first.
pub(super) const LIMIT: Duration = Duration::from_secs(10);

/// An adapter that is longer counts as one that cannot be read, so the project is not trusted.
const ADAPTER: u64 = 1024 * 1024;

/// A folder with one game or more.
#[derive(Debug)]
pub(super) struct Looked {
    pub(super) look: Look,
    pub(super) games: Vec<Game>,
}

/// Everything that the question about trust shows.
#[derive(Debug)]
pub(super) struct Asked {
    pub(super) game: Game,
    pub(super) question: Arc<TrustQuestion>,
    pub(super) because: Because,
    /// Whether Git said where its settings are.
    pub(super) git_is_known: bool,
    /// The proof for the project, when only the question about Git is open.
    pub(super) trusted: Option<(TrustedProject, Git)>,
    pub(super) adapters: Vec<Adapter>,
}

/// Why the person is asked.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Because {
    Asked(AskBecause),
    /// The file with the earlier answers cannot be used.
    NoAnswers,
}

/// An adapter for an AI tool, with what it says.
#[derive(Clone, Debug)]
pub(super) struct Adapter {
    pub(super) file: Foreign<PathBuf>,
    /// The whole text as the screen may show it, or nothing when it cannot be read.
    pub(super) text: Option<SharedString>,
}

/// Whether the person has to be asked.
pub(super) enum Answer {
    /// With the reason when this answer holds only until the app ends.
    Trusted(Box<Found>, Option<NotRemembered>),
    Ask(Box<Asked>),
}

impl Answer {
    /// Returns the project for a person who does not trust it, whatever they said about it earlier.
    pub(super) fn without_trust(self) -> Found {
        match self {
            Self::Trusted(found, _) => Found {
                agreed: None,
                ..*found
            },
            Self::Ask(asked) => asked.without_trust(),
        }
    }
}

impl Asked {
    /// Returns the project for a person who does not trust it.
    pub(super) fn without_trust(&self) -> Found {
        Found {
            root: self.question.root.clone(),
            game: self.game.clone(),
            agreed: None,
        }
    }
}

/// Takes what a question about Git needs from a project that is trusted.
pub(super) fn about_git(found: Found) -> Option<Asked> {
    let agreed = found.agreed?;
    Some(Asked {
        game: found.game,
        because: Because::Asked(AskBecause::ProgramsChanged),
        git_is_known: !matches!(agreed.git, Git::NoAnswer),
        trusted: Some((agreed.project, agreed.git)),
        adapters: Vec::new(),
        question: agreed.question,
    })
}

/// Looks at a folder. Nothing comes back when the person stopped it.
pub(super) fn look(
    folder: &Path,
    game: Option<&str>,
    limit: Duration,
    stop: &AtomicBool,
) -> Option<Result<Looked, Refusal>> {
    // Somebody can drop the file on the app, or choose it in a file manager.
    let is_manifest = folder.file_name().is_some_and(|name| name == "Cargo.toml");
    let folder = match folder.parent() {
        Some(above) if is_manifest && folder.is_file() => above,
        _ => folder,
    };
    let goes_on = || !stop.load(Ordering::Relaxed);
    let look = match look_while(folder, limit, &goes_on) {
        Ok(look) => look?,
        Err(error) => return Some(Err(missing(folder, &error))),
    };
    let games = match &look.found {
        // The game can be in what nobody saw, and so can another one.
        look::Found::NoGame(_) if look.incomplete => return Some(Err(Refusal::TookTooLong)),
        look::Found::Game(_) | look::Found::Several(_) if look.late => {
            return Some(Err(Refusal::TookTooLong));
        }
        look::Found::Game(game) => vec![Game::clone(game)],
        look::Found::Several(games) => {
            let known = |one: &&Game| Some(one.name.raw().as_str()) == game;
            match games.iter().find(known) {
                Some(game) => vec![game.clone()],
                None => games.clone(),
            }
        }
        look::Found::NoCargoProject => return Some(Err(Refusal::NoCargoProject)),
        // Without rights in the folder nothing in it can be repaired.
        look::Found::Broken(FileProblemKind::Unreadable(_)) if is_closed(folder) => {
            return Some(Err(Refusal::NoAccess));
        }
        look::Found::Broken(kind) => return Some(Err(Refusal::Broken(kind.clone()))),
        look::Found::PartOf { workspace } => {
            return Some(Err(Refusal::PartOf(workspace.clone())));
        }
        look::Found::NoGame(why) => return Some(Err(Refusal::NoGame(*why))),
    };
    Some(Ok(Looked { look, games }))
}

/// Whether the system lets the app see nothing of a folder.
fn is_closed(folder: &Path) -> bool {
    let is_refused = |error: io::Error| error.kind() == io::ErrorKind::PermissionDenied;
    std::fs::read_dir(folder).is_err_and(is_refused)
        || folder.join(".").symlink_metadata().is_err_and(is_refused)
}

/// Says why a folder cannot be looked at.
fn missing(folder: &Path, error: &PathError) -> Refusal {
    if matches!(error, PathError::NotAFolder(_)) {
        return Refusal::NotAFolder;
    }
    let project = RecentProject {
        folder: folder.into(),
        name: Foreign::default(),
        package: Foreign::default(),
        opened: None,
    };
    match project.place() {
        ProjectPlace::DiskMissing => Refusal::DiskMissing,
        ProjectPlace::Gone => Refusal::Gone,
        _ => Refusal::NoAccess,
    }
}

/// Gathers the question about a project, and looks for an earlier answer.
///
/// Nothing comes back when the person stopped it.
pub(super) fn ask(
    looked: Looked,
    chosen: usize,
    own: &Own,
    file: &TrustFile,
    created: Option<&Created>,
    limit: Duration,
    stop: &AtomicBool,
) -> Option<Result<Answer, Refusal>> {
    let Looked { look, mut games } = looked;
    if chosen >= games.len() {
        return None;
    }
    let game = games.swap_remove(chosen);
    if matches!(game.bevy.support, Support::TooOld | Support::TooNew) {
        return Some(Err(Refusal::OtherBevy(Box::new(game.bevy))));
    }
    let goes_on = || !stop.load(Ordering::Relaxed);
    let question = TrustQuestion::about_while(&look, &own.folders, limit, &goes_on)?;
    let question = Arc::new(question);
    let root = look.root;
    let git = |git| {
        if own.git_is_known {
            Git::Known(git)
        } else {
            Git::NoAnswer
        }
    };
    let found = |project, trust, new_ai_files| Found {
        root: root.clone(),
        game: game.clone(),
        agreed: Some(Agreed {
            project,
            git: git(trust),
            question: Arc::clone(&question),
            new_ai_files,
        }),
    };
    if let Some(created) = created {
        match file.trust_new(created, &own.folders) {
            Ok(NewTrust::Trusted(granted)) => {
                let not_kept = granted.remembered.err();
                let found = found(granted.project, granted.git, Vec::new());
                return Some(Ok(Answer::Trusted(Box::new(found), not_kept)));
            }
            // Nobody else made it, so there is nothing to ask when only the time was over.
            Ok(NewTrust::Ask(asked)) if asked.late => return Some(Err(Refusal::TookTooLong)),
            Ok(NewTrust::Ask(_)) => {}
            // Somebody took the folder away in this moment.
            Err(_) => return Some(Err(Refusal::Gone)),
        }
    }
    let because = match file.look_up(&question) {
        Ok(Trust::Trusted(trusted)) => {
            let found = found(trusted.project, trusted.git, trusted.new_ai_files);
            return Some(Ok(Answer::Trusted(Box::new(found), None)));
        }
        // What it did not see is no reason to ask, and nobody can judge the rest.
        _ if question.late => return Some(Err(Refusal::TookTooLong)),
        Ok(Trust::Ask(because)) => Because::Asked(because),
        Err(error) => {
            // The path in it says who the person is, so only the kind of error is told.
            tracing::warn!("the file with the answers about trust cannot be used");
            drop(error);
            Because::NoAnswers
        }
    };
    Some(Ok(Answer::Ask(Box::new(Asked {
        adapters: adapters(&root, &question),
        game: game.clone(),
        because,
        git_is_known: own.git_is_known,
        trusted: None,
        question: Arc::clone(&question),
    }))))
}

/// Reads what the adapters say, because they name programs for the person to judge.
fn adapters(root: &ProjectRoot, question: &TrustQuestion) -> Vec<Adapter> {
    let adapters = question.adapters.iter().map(|file| {
        // A link in the project never leads this out of it.
        let path = root.resolve(file.raw()).ok();
        let text = path
            .filter(|path| path.absolute().is_file())
            .and_then(|path| {
                let mut text = Vec::new();
                let file = File::open(path.absolute()).ok()?;
                let size = file.take(ADAPTER.saturating_add(1)).read_to_end(&mut text);
                let fits = u64::try_from(size.ok()?).is_ok_and(|size| size <= ADAPTER);
                fits.then(|| String::from_utf8_lossy(&text).into_owned())
            });
        Adapter {
            file: file.clone(),
            text: text.map(|text| Foreign::from(text).with_its_lines().into()),
        }
    });
    adapters.collect()
}

/// Whether the person still has something to say about Git, or something to repair.
pub(super) fn has_open_question_about_git(found: &Found) -> bool {
    let git = found.agreed.as_ref().map(|agreed| &agreed.git);
    git.is_some_and(|git| !matches!(git, Git::Known(GitTrust::Trusted(_))))
}
