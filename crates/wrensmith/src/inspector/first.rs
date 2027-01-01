// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a value was before a change that goes on. A save ends the gesture of the desk, and so does an edit of somebody
//! else, so Escape has to bring the rest back here.

use std::collections::BTreeSet;

use wrensmith_desk::Pending;
use wrensmith_link::message::{SceneEdit, SceneText, ThingContent, ThingNumber};

use super::content::written_value;

/// The value before the change, and those that the change gave it.
pub(super) struct First {
    thing: ThingNumber,
    /// What the file said before the first edit.
    before: Option<Pending<ThingContent>>,
    /// The part and the way of the value, when an edit has it already.
    place: Option<(SceneText, SceneText)>,
    sent: BTreeSet<String>,
}

impl First {
    /// Takes the answer to a question that stands before the first edit.
    pub(super) const fn new(thing: ThingNumber, before: Option<Pending<ThingContent>>) -> Self {
        Self {
            thing,
            before,
            place: None,
            sent: BTreeSet::new(),
        }
    }

    /// Notes an edit of this change.
    pub(super) fn sends(&mut self, edit: &SceneEdit) {
        if let SceneEdit::SetValue {
            part, field, value, ..
        } = edit
        {
            self.place = Some((part.clone(), field.clone()));
            self.sent.insert(value.as_str().to_owned());
        }
    }

    /// Returns the edit that brings the value back after the desk took back what it could. A value that somebody else
    /// gave it meanwhile stays.
    pub(super) async fn rest(self, after: Option<Pending<ThingContent>>) -> Option<SceneEdit> {
        let (part, field) = self.place?;
        let before = self.before?.answer().await.ok()?;
        let after = after?.answer().await.ok()?;
        let before = written_value(&before, part.as_str(), field.as_str());
        let after = written_value(&after, part.as_str(), field.as_str())?;
        if before.as_ref() == Some(&after) || !self.sent.contains(&after) {
            return None;
        }
        let things = vec![self.thing];
        Some(match before {
            Some(value) => SceneEdit::SetValue {
                things,
                part,
                field,
                value: value.into(),
            },
            None => SceneEdit::ResetValue {
                things,
                part,
                field,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use futures_lite::future::block_on;
    use wrensmith_desk::{Desk, Project, Unsaved};
    use wrensmith_link::message::{
        EditScene, LoadScene, PathInProject, ProjectFolder, ReadThing, SceneAuthor, SceneCommand,
        SceneEdit, Text, ThingNumber,
    };
    use wrensmith_project::ProjectRoot;
    use wrensmith_project::trust::FolderMark;

    use super::First;

    const THING: ThingNumber = ThingNumber(1);

    fn scene() -> PathInProject {
        PathInProject::try_from("assets/a.bsn".to_owned()).unwrap()
    }

    fn set(field: &str, value: &str) -> SceneEdit {
        SceneEdit::SetValue {
            things: vec![THING],
            part: "village::House".into(),
            field: field.into(),
            value: value.into(),
        }
    }

    fn ask(project: &Project, author: SceneAuthor, edit: SceneEdit) {
        let gesture = (author == SceneAuthor::Person).then_some(7);
        let command = SceneCommand {
            name: None,
            author,
            edits: vec![edit],
            gesture,
        };
        let scene = scene();
        project.ask(EditScene { scene, command }).wait().unwrap();
    }

    /// Drags the height to 3 and to 4, with an edit of an AI tool between them or behind them. Returns the scene after
    /// Escape.
    fn after_escape(text: &str, edit: Option<&SceneEdit>, is_last: bool) -> String {
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir_all(folder.path().join("assets")).unwrap();
        fs::write(folder.path().join("assets/a.bsn"), text).unwrap();
        let root = ProjectRoot::open(folder.path()).unwrap();
        let mark = FolderMark::of(root.folder(), false).unwrap();
        let desk = Desk::open(None).unwrap();
        let opened = desk.open_project(
            ProjectFolder::new(root.folder(), mark).unwrap(),
            Unsaved::Keep,
        );
        let (project, _news) = opened.wait().unwrap();
        project.ask(LoadScene { scene: scene() }).wait().unwrap();
        let look = || {
            project.ask(ReadThing {
                scene: scene(),
                thing: THING,
            })
        };
        let mut first = First::new(THING, Some(look()));
        let by_tool = || {
            if let Some(edit) = edit {
                let author = SceneAuthor::Agent {
                    tool: Text::shortened("a tool"),
                    task: Text::shortened("a task"),
                };
                ask(&project, author, edit.clone());
            }
        };
        for value in ["3.0", "4.0"] {
            let edit = set("height", value);
            first.sends(&edit);
            ask(&project, SceneAuthor::Person, edit);
            if is_last == (value == "4.0") {
                by_tool();
            }
        }
        project.call_off(scene(), 7).wait().unwrap();
        if let Some(edit) = block_on(first.rest(Some(look()))) {
            ask(&project, SceneAuthor::Person, edit);
        }
        let parts = look().wait().unwrap().parts;
        parts.last().unwrap().text.as_str().to_owned()
    }

    #[test]
    fn escape_leaves_what_an_ai_tool_did() {
        let with = "#Inn village::House { height: 2, rooms: 3 }";
        for (edit, is_last, expected) in [
            (None, false, "height: 2, rooms: 3"),
            (Some(set("rooms", "5")), false, "height: 2, rooms: 5"),
            (Some(set("rooms", "5")), true, "height: 2, rooms: 5"),
            (Some(set("height", "9.0")), true, "height: 9.0, rooms: 3"),
            (Some(set("height", "9.0")), false, "height: 9.0, rooms: 3"),
        ] {
            let text = after_escape(with, edit.as_ref(), is_last);
            assert_eq!(text, format!("village::House {{ {expected} }}"), "{edit:?}");
        }
        // The file did not have the height before.
        let without = "#Inn village::House { rooms: 3 }";
        let text = after_escape(without, Some(&set("rooms", "5")), true);
        assert!(
            !text.contains("height") && text.contains("rooms: 5"),
            "{text}"
        );
        let text = after_escape(without, Some(&set("height", "9.0")), true);
        assert!(text.contains("height: 9.0"), "{text}");
    }
}
