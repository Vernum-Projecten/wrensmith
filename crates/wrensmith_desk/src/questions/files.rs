// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The files of scenes: who uses one, another name for it, and a copy.
//!
//! None of it is a step of undo in a scene (ADR 0048). A name can be given back, and a copy can go to the trash.

use std::collections::BTreeSet;
use std::fs::OpenOptions;
use std::io;
use std::path::{Path, PathBuf};

use tracing::warn;
use wrensmith_link::Trouble;
use wrensmith_link::message::{PathInProject, ReasonCode, Refusal, SaveScene, SceneChanges, Text};
use wrensmith_project::{
    Access, ProjectPath, ProjectRoot, SaveError, Saving, WrongFolder, flush_folder,
    move_to_free_place, save_in_project, scenes,
};
use wrensmith_scene::file::{self, SceneName};
use wrensmith_scene::{Author, Command, CommandError, CommandName, Document, Edit, OpenScene};

use super::inside::Uses;
use super::reading::Reading;
use super::{Answering, wanted};
use crate::ask::Reply;
use crate::disk::{self, Wait};
use crate::project::SceneUses;
use crate::read;
use crate::room::Room;

/// A scene that gets another name.
#[derive(Debug)]
pub(super) struct Renaming {
    pub(super) from: PathInProject,
    to: PathInProject,
    /// Whether the scenes that use it get the new name too.
    follow: bool,
}

/// A scene whose file has its new name.
#[derive(Debug)]
pub(super) struct Renamed {
    place: ProjectPath,
    kept_as: SceneName,
    /// How the open scenes wrote the old name.
    written: BTreeSet<String>,
}

impl Room {
    pub(super) fn who_uses(&mut self, scene: PathInProject, reply: Reply<SceneUses>) {
        let Some(reply) = wanted(reply) else { return };
        let Some(project) = self.folder().cloned() else {
            return reply.refuse(Refusal::NoProject);
        };
        let uses = Uses::new(project, &self.scenes);
        let look = move || Ok(uses.of(&scene));
        let reading = Reading::start((), reply, &self.bell, look);
        self.questions.open = reading.map(Answering::WhoUses);
    }

    pub(super) fn copy_scene(
        &mut self,
        from: PathInProject,
        to: Vec<PathInProject>,
        reply: Reply<()>,
    ) {
        let Some(reply) = wanted(reply) else { return };
        let Some(project) = self.folder().cloned() else {
            return reply.refuse(Refusal::NoProject);
        };
        // What a person sees is copied, also what is not saved.
        let open = self.scenes.get(&from);
        let open = open.map(|opened| opened.scene.document().write());
        let copy = move || {
            let text = match open {
                Some(text) => text,
                None => file::read(&read::find(&from, &project)?)
                    .map_err(|error| read::refuse_file(&error))?,
            };
            for to in &to {
                if write_new(&project, to, &text)? {
                    return Ok(());
                }
            }
            Err(refuse_move(&io::ErrorKind::AlreadyExists.into()))
        };
        let reading = Reading::start((), reply, &self.bell, copy);
        self.questions.open = reading.map(Answering::CopyScene);
    }

    pub(super) fn rename_scene(
        &mut self,
        from: PathInProject,
        to: PathInProject,
        follow: bool,
        reply: Reply<()>,
    ) {
        let Some(reply) = wanted(reply) else { return };
        let Some(project) = self.folder().cloned() else {
            return reply.refuse(Refusal::NoProject);
        };
        let uses = Uses::new(project.clone(), &self.scenes);
        let writes = self.disk.wait_for_writes();
        let (old, new) = (from.clone(), to.clone());
        let rename = move || rename(&project, &old, &new, follow.then_some(&uses), writes);
        let question = Renaming { from, to, follow };
        let reading = Reading::start(question, reply, &self.bell, rename);
        self.questions.open = reading.map(Answering::RenameScene);
    }

    /// Whether the file of this scene gets another name now, so that a look at it says nothing.
    pub(crate) fn is_renamed_now(&self, scene: &PathInProject) -> bool {
        matches!(&self.questions.open, Some(Answering::RenameScene(reading)) if reading.question().from == *scene)
    }

    /// Lets everything that is open follow the new name. The scene keeps its steps of undo and its unsaved edits.
    pub(super) fn scene_is_renamed(
        &mut self,
        question: &Renaming,
        reply: Reply<()>,
        renamed: Renamed,
    ) {
        let Renaming { from, to, follow } = question;
        let Renamed {
            place,
            kept_as,
            written,
        } = renamed;
        if let Some(opened) = self.scenes.get(from) {
            let was_in_front = self.scenes.front().is_some_and(|front| front.path == *from);
            let old = opened.kept_as.clone();
            self.forget_changes(from);
            let number = self.count();
            self.scenes.rename(from, to, |opened| {
                (opened.place, opened.kept_as, opened.number) = (place, kept_as, number);
            });
            if let Some(opened) = self.scenes.get(to) {
                self.disk.renamed(from, opened, old);
            }
            self.circles.closed(from);
            self.circles.opened(to);
            self.view.close(from);
            if was_in_front {
                self.view.show(to);
            }
            self.tell_changes(to, SceneChanges::everything());
        }
        if *follow {
            let new = name_in_assets(to);
            let open: Vec<_> = self.scenes.iter().map(|one| one.path.clone()).collect();
            for scene in open {
                self.follow_the_name(&scene, &written, &new);
            }
        }
        reply.give(());
    }

    /// Gives a new name to what an open scene starts from, as a step of undo. One without other work is saved too.
    fn follow_the_name(&mut self, scene: &PathInProject, written: &BTreeSet<String>, new: &str) {
        let was_saved = self
            .scenes
            .get(scene)
            .is_some_and(|it| !it.scene.has_unsaved_edits());
        let edited = self.edit(scene, |opened| {
            let edits = new_names(opened.scene.document(), written, new);
            if edits.is_empty() {
                return Err(None::<CommandError>);
            }
            let done = opened.scene.run(&command(edits)).map_err(Some)?;
            Ok(((), done))
        });
        match edited {
            Some(Ok(())) if was_saved => {
                let question = SaveScene {
                    scene: scene.clone(),
                };
                // When it fails, the scene stands there as not saved.
                let (reply, _nobody_waits) = Reply::new();
                self.disk.save(&mut self.scenes, &question, reply);
            }
            Some(Err(Some(error))) => warn!(%error, "an open scene did not take the new name"),
            _ => {}
        }
    }
}

/// Returns the name of a scene as another one writes it.
fn name_in_assets(scene: &PathInProject) -> String {
    let inside = Path::new(scene.as_str()).strip_prefix(scenes::ASSETS);
    inside.map_or_else(
        |_| scene.as_str().to_owned(),
        |inside| inside.to_string_lossy().into_owned(),
    )
}

fn new_names(document: &Document, written: &BTreeSet<String>, new: &str) -> Vec<Edit> {
    document.with_new_names(|file| written.contains(file).then(|| new.to_owned()))
}

fn command(edits: Vec<Edit>) -> Command {
    Command::new(Author::Person, edits).named(CommandName::ReplacePart)
}

fn rename(
    project: &ProjectRoot,
    from: &PathInProject,
    to: &PathInProject,
    uses: Option<&Uses>,
    writes: Wait,
) -> Result<Renamed, Refusal> {
    writes.until_done();
    // Another folder can have taken the place of the trusted one, and then nothing may move.
    let about = read::find(from, project)?.about();
    about.map_err(|error| refuse_move(&error))?;
    let (old, new) = (entry(project, from)?, entry(project, to)?);
    if new.symlink_metadata().is_ok() {
        return Err(refuse_move(&io::ErrorKind::AlreadyExists.into()));
    }
    let (others, written) = uses.map_or_default(|uses| uses.names_of(from));
    for user in &others {
        can_be_written(project, user).map_err(|refusal| about_user(user, &refusal))?;
    }
    let name = name_in_assets(to);
    let mut changed = Vec::new();
    let all = others.iter().try_for_each(|user| {
        // An open one follows in the app, as a step of undo.
        if uses.is_some_and(|uses| uses.is_open(user)) {
            return Ok(());
        }
        let change = change_file(project, user, &written, &name);
        changed.push(change.map_err(|refusal| about_user(user, &refusal))?);
        Ok(())
    });
    let moved = all
        .and_then(|()| move_to_free_place(&old, &new).map_err(|error| refuse_move(&error)))
        .inspect_err(|_| put_back(&changed));
    if let Some(aside) = moved? {
        // Another program saved it in the same moment. That text is a scene beside it now, and the list has it.
        warn!(aside = %aside.display(), "a scene was saved while it got another name");
    }
    if let Some(folder) = new.parent() {
        flush_folder(folder);
    }
    let place = read::find(to, project)?;
    Ok(Renamed {
        kept_as: disk::name_of(&place, project),
        place,
        written,
    })
}

/// The file of another scene that got the new name.
struct Changed {
    place: ProjectPath,
    before: String,
    now: String,
}

/// Gives every scene its text from before, because one of them or the move did not work. One that another program
/// changed since then keeps that.
fn put_back(changed: &[Changed]) {
    for Changed { place, before, now } in changed {
        let is_ours = || Ok::<_, SaveError>(file::read(place).is_ok_and(|text| text == *now));
        match save_in_project(place, before.as_bytes(), Access::LikeOtherFiles, is_ours) {
            Ok(Saving::Saved) => {}
            Ok(Saving::Stopped) => {
                warn!("a scene was changed since it got the new name of another one");
            }
            Err(error) => warn!(%error, "a scene keeps the new name of another one"),
        }
    }
}

/// Asks the system before anything changes. An open scene can have lost its file, and then the person decides about it.
fn can_be_written(project: &ProjectRoot, scene: &PathInProject) -> Result<(), Refusal> {
    let place = read::find(scene, project)?;
    match OpenOptions::new().write(true).open(place.absolute()) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(refuse_move(&error)),
        _ => Ok(()),
    }
}

/// Says which other scene is in the way.
fn about_user(scene: &PathInProject, refusal: &Refusal) -> Refusal {
    let why = match refusal {
        Refusal::NotSaved { problem, .. } => problem.as_str().to_owned(),
        other => other.to_string(),
    };
    refuse(&format!("{}: {why}", scene.as_str()))
}

/// Gives the new name to a scene that is not open. Returns what it had before.
fn change_file(
    project: &ProjectRoot,
    scene: &PathInProject,
    written: &BTreeSet<String>,
    new: &str,
) -> Result<Changed, Refusal> {
    let place = read::find(scene, project)?;
    let before = file::read(&place).map_err(|error| read::refuse_file(&error))?;
    let mut scene: OpenScene = read::read(&place)?;
    let edits = new_names(scene.document(), written, new);
    scene
        .run(&command(edits))
        .map_err(|error| refuse(&read::describe(&error)))?;
    let saved = scene.to_save().save(&place);
    saved.map_err(|error| refuse(&read::describe(&error)))?;
    Ok(Changed {
        place,
        before,
        now: scene.document().write(),
    })
}

/// Writes a scene at a place where no file is. Returns whether the place was free.
fn write_new(project: &ProjectRoot, scene: &PathInProject, text: &str) -> Result<bool, Refusal> {
    match scenes::make(project, Path::new(scene.as_str()), text) {
        Ok(Saving::Saved) => Ok(true),
        Ok(Saving::Stopped) => Ok(false),
        Err(error) => Err(refuse(&read::describe(&error))),
    }
}

/// Returns the place of a file itself. A link moves as a link, and what it leads to stays.
fn entry(project: &ProjectRoot, scene: &PathInProject) -> Result<PathBuf, Refusal> {
    let entry = scenes::entry(project, Path::new(scene.as_str()));
    entry.map_err(|error| read::explain_path(&error).in_scene(None))
}

fn refuse_move(error: &io::Error) -> Refusal {
    match WrongFolder::of(error) {
        Some(wrong) => read::refuse_folder(wrong),
        None if error.kind() == io::ErrorKind::NotFound => Refusal::SceneNotFound,
        None => refuse(&read::describe(error)),
    }
}

fn refuse(why: &str) -> Refusal {
    let trouble = Trouble::new(ReasonCode::NotWritten, why.to_owned()).with(why);
    Refusal::NotSaved {
        problem: Text::shortened(why),
        reason: Some(trouble.into_reason()),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn a_scene_that_was_changed_since_then_keeps_that() {
        let around = tempfile::tempdir().unwrap();
        let project = ProjectRoot::open(around.path()).unwrap();
        let changed = ["ours.bsn", "newer.bsn"].map(|name| {
            fs::write(around.path().join(name), "now").unwrap();
            Changed {
                place: project.resolve(name).unwrap(),
                before: "before".to_owned(),
                now: "now".to_owned(),
            }
        });
        fs::write(around.path().join("newer.bsn"), "newer").unwrap();
        put_back(&changed);
        let text = |name| fs::read_to_string(around.path().join(name)).unwrap();
        assert_eq!(text("ours.bsn"), "before");
        assert_eq!(text("newer.bsn"), "newer");
    }
}
