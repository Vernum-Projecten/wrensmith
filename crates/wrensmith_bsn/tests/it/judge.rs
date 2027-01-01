// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Our reader against the one that Bevy merged, which decides what a scene is.

use std::panic::catch_unwind;

use proptest::prelude::*;
use wrensmith_bsn::{
    Fields, Limits, Mistake, NotYet, Part, PartKind, Path, Related, Sink, Value, ValueKind,
    not_yet, read_into,
};

use crate::bevy_bsn::parse_stream::ParseStream;
use crate::bevy_bsn::span::Span;
use crate::bevy_bsn::types::{
    Bsn, BsnEntry, BsnFields, BsnNamedField, BsnRoot, BsnScene, BsnSceneList, BsnSceneListItems,
    BsnType, BsnValue, Ident, Path as BevyPath, PathSegment, StringLit,
};
use crate::soup;

/// Reads a text with the reader of Bevy. Nothing comes back when it refuses the text, leaves a
/// part of it out, or ends the program.
pub(crate) fn bevy_reads(text: &str) -> Option<BsnRoot> {
    let read = || {
        let mut stream = ParseStream::from(Span::from(text));
        let root = stream.parse::<BsnRoot>().ok()?;
        matches!(stream.next_token(), Ok(None)).then_some(root)
    };
    catch_unwind(read).ok().flatten()
}

/// Reads a text with ours, into the tree of Bevy.
fn ours_reads(text: &str) -> Result<BsnRoot, Mistake> {
    let mut tree = Tree::default();
    read_into(text, Limits::default(), &mut tree)?;
    let first = tree.done.into_iter().next();
    Ok(BsnRoot(first.unwrap_or(Bsn {
        entries: Vec::new(),
    })))
}

#[derive(Default)]
struct Tree {
    done: Vec<Bsn>,
    entries: Vec<BsnEntry>,
    outside: Vec<(Vec<Bsn>, Vec<BsnEntry>, BevyPath)>,
}

impl<'t> Sink<'t> for Tree {
    fn part(&mut self, part: Part<'t>) {
        self.entries.push(match part.kind {
            PartKind::Name(name) => BsnEntry::Name(name.into()),
            PartKind::Scene { file, .. } => {
                BsnEntry::CachedScene(BsnScene::Asset(StringLit(file.into_owned())))
            }
            PartKind::Component { path, fields } => {
                BsnEntry::FromTemplatePatch(kind(&path, &fields))
            }
            other => panic!("Bevy does not read {other:?}"),
        });
    }

    fn list_starts(&mut self, related: Related<'t>) {
        let done = std::mem::take(&mut self.done);
        let entries = std::mem::take(&mut self.entries);
        self.outside.push((done, entries, path(&related.path)));
    }

    fn list_ends(&mut self, _: usize) {
        let (done, entries, relationship_target_path) = self.outside.pop().unwrap();
        let things = std::mem::replace(&mut self.done, done);
        self.entries = entries;
        self.entries.push(BsnEntry::RelatedSceneList {
            relationship_target_path,
            scene_list: BsnSceneList(BsnSceneListItems(things)),
        });
    }

    fn thing_ends(&mut self, _: Option<usize>) {
        let entries = std::mem::take(&mut self.entries);
        self.done.push(Bsn { entries });
    }
}

fn path(path: &Path<'_>) -> BevyPath {
    let written = path.type_path();
    BevyPath {
        leading_colon: path.text.starts_with("::"),
        segments: written.split("::").map(PathSegment::from).collect(),
    }
}

fn kind(name: &Path<'_>, fields: &Fields<'_>) -> BsnType {
    BsnType {
        path: path(name),
        variant: None::<Ident>,
        fields: match fields {
            Fields::None => BsnFields::Unit,
            Fields::Named { values, .. } => BsnFields::NamedFields(
                values
                    .iter()
                    .map(|field| BsnNamedField::new(field.name, value(&field.value)))
                    .collect(),
            ),
            Fields::Listed { values, .. } => {
                BsnFields::UnnamedFields(values.iter().map(|field| value(&field.value)).collect())
            }
        },
    }
}

fn value(ours: &Value<'_>) -> BsnValue {
    match &ours.kind {
        ValueKind::Int(number) => BsnValue::Int(*number),
        ValueKind::Float(number) => BsnValue::Float(*number),
        ValueKind::Bool(answer) => BsnValue::Bool(*answer),
        ValueKind::Text(text) => BsnValue::String(text.clone().into_owned()),
        ValueKind::Type { path, fields } => BsnValue::Type(kind(path, fields)),
        other => panic!("Bevy does not read {other:?}"),
    }
}

/// Holds one text against both readers.
pub(crate) fn compare(text: &str) -> Result<(), TestCaseError> {
    // Bevy reads this as endless, and its repair refuses it as we do.
    if text.contains("e999") {
        return Ok(());
    }
    let ours = not_yet(text, Limits::default());
    match (bevy_reads(text), ours) {
        // Both leave such an escape as it is written, and only the macro does not.
        (Some(bevy), Ok(more)) if more.keys().all(|what| *what == NotYet::RustEscape) => {
            prop_assert_eq!(ours_reads(text).unwrap(), bevy);
        }
        (Some(_), ours) => prop_assert!(false, "only Bevy reads all of it: {:?}", ours),
        (None, Ok(more)) => prop_assert!(!more.is_empty(), "only we read it"),
        (None, Err(_)) => {}
    }
    Ok(())
}

proptest! {
    #[test]
    fn a_scene_means_the_same_to_both(text in soup::scene()) {
        prop_assert!(not_yet(&text, Limits::default()).is_ok());
        compare(&text)?;
    }

    #[test]
    fn both_refuse_the_same_texts(text in soup::any_signs()) {
        compare(&text)?;
    }
}
