// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! One file, with each part found in the registry of Bevy. The scenes in it are only named.

use std::any::TypeId;
use std::sync::Arc;

use bevy::asset::AssetPath;
use bevy::ecs::name::Name;
use bevy::ecs::reflect::{ReflectComponent, ReflectResource};
use bevy::reflect::{TypeRegistration, TypeRegistry};
use wrensmith_bsn::{Fields, Mistake, PartKind, Path, Thing, ValueKind};

use crate::left_out::{LeftOut, Notes, Why};
use crate::parts::missing_feature;
use crate::relation::Relation;
use crate::settings::SceneSettings;
use crate::size::Size;
use crate::values::Files;
use crate::values::find_type;

/// The things of a file. Each one stands behind the one that it is in.
#[derive(Debug, Default)]
pub(crate) struct Source {
    pub(crate) things: Vec<SourceThing>,
    pub(crate) left_out: Notes,
    /// The file is not there, so nothing says when it comes.
    pub(crate) is_missing: bool,
    /// The file is there and is no scene now.
    pub(crate) has_mistake: bool,
    /// The file has no bytes, as one that a program is about to write. A scene that somebody emptied has an empty line.
    pub(crate) is_blank: bool,
}

#[derive(Debug, Default)]
pub(crate) struct SourceThing {
    /// The thing that it is in, and how. Those at the top have none.
    pub(crate) owner: Option<(usize, Relation)>,
    /// The names that other things point to. The last one is its name in the game.
    pub(crate) marks: Vec<Arc<str>>,
    /// The name that the game sees.
    pub(crate) name: Option<Arc<str>>,
    pub(crate) base: Option<Base>,
    pub(crate) components: Vec<SourceComponent>,
    /// The resources beside [`SceneSettings`].
    pub(crate) settings: Vec<SourceComponent>,
    has_settings: bool,
}

impl SourceThing {
    /// Counts itself, its names and its parts, with their text.
    pub(crate) fn size(&self) -> Size {
        let all = self.components.iter().chain(&self.settings);
        let parts = all.flat_map(|it| &it.parts);
        let texts = parts.map(|part| &part.text).chain(&self.marks);
        // Every use of the thing gets a copy of its name.
        let name = self.name.as_ref().map_or(0, |name| name.len());
        let start = Size {
            parts: 1,
            bytes: name,
        };
        texts.fold(start, |size, text| Size {
            parts: size.parts.saturating_add(1),
            bytes: size.bytes.saturating_add(text.len()),
        })
    }
}

/// The scene that a thing starts from.
#[derive(Clone, Debug)]
pub(crate) struct Base {
    pub(crate) path: AssetPath<'static>,
    pub(crate) line: usize,
}

/// A component, and the parts that make it, in their order.
#[derive(Debug)]
pub(crate) struct SourceComponent {
    pub(crate) kind: TypeId,
    pub(crate) parts: Vec<Text>,
}

/// A part as it is written.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Text {
    pub(crate) text: Arc<str>,
    pub(crate) line: usize,
}

impl Source {
    /// Reads a file, and notes what is left out.
    pub(crate) fn read(
        path: &AssetPath<'static>,
        text: &str,
        registry: &TypeRegistry,
        files: &Files,
        keeps_unknown_lists: bool,
    ) -> Result<Self, Mistake> {
        let scene = wrensmith_bsn::read(text)?;
        let mut reader = Reader {
            path,
            lines: Lines::of(text),
            registry,
            files,
            source: Self {
                is_blank: text.is_empty(),
                ..Self::default()
            },
        };
        // A list from the end, so that the things come out in the order of the file.
        let mut waiting: Vec<(&Thing<'_>, Option<(usize, Relation)>)> = scene
            .things
            .iter()
            .rev()
            .map(|thing| (thing, None))
            .collect();
        while let Some((thing, owner)) = waiting.pop() {
            let at = reader.source.things.len();
            reader.thing(thing, owner);
            for (related, things) in thing.lists.iter().rev() {
                let name = related.path.type_path();
                let relation = Relation::find(registry, &name).or_else(|problem| {
                    let why = Why::Relationship(problem);
                    reader.leave_out(related.start, &name, why);
                    keeps_unknown_lists.then_some(Relation::Unknown).ok_or(())
                });
                if let Ok(relation) = relation {
                    let owner = Some((at, relation));
                    waiting.extend(things.iter().rev().map(|thing| (thing, owner)));
                }
            }
        }
        Ok(reader.source)
    }

    /// Counts the things and their parts.
    pub(crate) fn size(&self) -> Size {
        let things = self.things.iter().map(SourceThing::size);
        things.fold(Size::default(), Size::with)
    }

    /// Returns the other scenes that this one uses, with its own path and the line.
    pub(crate) fn uses(&self, path: &AssetPath<'static>) -> Vec<(AssetPath<'static>, Base)> {
        let bases = self.things.iter().filter_map(|thing| thing.base.as_ref());
        bases.map(|base| (path.clone(), base.clone())).collect()
    }

    /// Returns the other scenes that this one needs.
    pub(crate) fn bases(&self) -> impl Iterator<Item = &AssetPath<'static>> {
        let bases = self.things.iter().filter_map(|thing| thing.base.as_ref());
        bases.map(|base| &base.path)
    }
}

struct Reader<'a> {
    path: &'a AssetPath<'static>,
    lines: Lines,
    registry: &'a TypeRegistry,
    files: &'a Files,
    source: Source,
}

impl Reader<'_> {
    fn thing(&mut self, thing: &Thing<'_>, owner: Option<(usize, Relation)>) {
        let mut made = SourceThing {
            owner,
            has_settings: self.has_settings(thing),
            ..SourceThing::default()
        };
        for part in &thing.parts {
            match &part.kind {
                PartKind::Name(name) => {
                    let name: Arc<str> = (*name).into();
                    made.marks.push(Arc::clone(&name));
                    made.name = Some(name);
                }
                PartKind::Scene { file, .. } => match self.files.scene(file, self.path.source()) {
                    Ok(_) if made.base.is_some() => {
                        self.leave_out(part.start, file, Why::SecondScene);
                    }
                    Ok(base) => {
                        made.base = Some(Base {
                            path: base,
                            line: self.lines.at(part.start),
                        });
                    }
                    Err(why) => self.leave_out(part.start, file, why),
                },
                PartKind::Component { path, fields } => {
                    let text = Text {
                        text: part.text.into(),
                        line: self.lines.at(part.start),
                    };
                    self.component(&mut made, path, fields, text);
                }
                PartKind::Template { path, .. } | PartKind::TemplateValue { path, .. } => {
                    self.leave_out(part.start, path.text, Why::Template);
                }
                _ => self.leave_out(part.start, part.text, Why::UnknownKind),
            }
        }
        self.source.things.push(made);
    }

    fn has_settings(&self, thing: &Thing<'_>) -> bool {
        thing.parts.iter().any(|part| {
            let PartKind::Component { path, .. } = &part.kind else {
                return false;
            };
            let name = path.type_path();
            let kind = find_type(self.registry, &name);
            kind.is_some_and(|(kind, _)| kind.type_id() == TypeId::of::<SceneSettings>())
        })
    }

    fn component(
        &mut self,
        thing: &mut SourceThing,
        path: &Path<'_>,
        fields: &Fields<'_>,
        text: Text,
    ) {
        let name = path.type_path();
        let kind = find_type(self.registry, &name).map(|(kind, _)| kind);
        // A game can list the part itself, and then it needs no feature.
        if kind.is_none_or(|kind| kind.data::<ReflectComponent>().is_none())
            && let Some(feature) = missing_feature(&name)
        {
            return self.leave_out(path.start, &name, Why::Feature(feature));
        }
        let Some(kind) = kind else {
            return self.leave_out(path.start, &name, Why::UnknownType);
        };
        if kind.type_id() == TypeId::of::<Name>() {
            // Bevy keeps more in a name than its text.
            return match name_in(fields) {
                Some(name) => thing.name = Some(name),
                None => self.leave_out(path.start, &name, Why::Name),
            };
        }
        let is_setting = thing.has_settings && kind.data::<ReflectResource>().is_some();
        if !is_setting && let Err(why) = is_component(kind) {
            return self.leave_out(path.start, &name, why);
        }
        let kind = kind.type_id();
        let all = if is_setting {
            &mut thing.settings
        } else {
            &mut thing.components
        };
        let known = all.iter_mut();
        match known.into_iter().find(|known| known.kind == kind) {
            Some(known) => known.parts.push(text),
            None => all.push(SourceComponent {
                kind,
                parts: vec![text],
            }),
        }
    }

    fn leave_out(&mut self, at: usize, what: &str, why: Why) {
        self.source.left_out.add(LeftOut {
            file: self.path.clone(),
            line: self.lines.at(at),
            what: what.to_owned(),
            why,
            times: 1,
        });
    }
}

fn name_in(fields: &Fields<'_>) -> Option<Arc<str>> {
    let Fields::Listed { values, .. } = fields else {
        return None;
    };
    match &values[..] {
        [name] => match &name.value.kind {
            ValueKind::Text(name) => Some(Arc::from(&**name)),
            _ => None,
        },
        _ => None,
    }
}

/// Whether a thing can have it.
fn is_component(kind: &TypeRegistration) -> Result<(), Why> {
    if kind.data::<ReflectComponent>().is_none() {
        return Err(Why::NoComponent);
    }
    crate::values::is_part_of_a_thing(kind)
        .then_some(())
        .ok_or(Why::OfTheGame)
}

/// Finds the line of a place in a text.
struct Lines(Vec<usize>);

impl Lines {
    fn of(text: &str) -> Self {
        let ends = text.bytes().enumerate();
        let ends = ends.filter(|(_, byte)| *byte == b'\n').map(|(at, _)| at);
        Self(ends.collect())
    }

    fn at(&self, place: usize) -> usize {
        self.0.partition_point(|end| *end < place).saturating_add(1)
    }
}
