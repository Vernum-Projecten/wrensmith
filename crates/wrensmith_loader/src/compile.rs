// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! One file, with each part found in the registry of Bevy. The scenes in it are only named.

use std::any::TypeId;
use std::sync::Arc;

use bevy::asset::AssetPath;
use bevy::ecs::name::Name;
use bevy::ecs::reflect::ReflectComponent;
use bevy::reflect::{TypeRegistration, TypeRegistry};
use tracing::error;
use wrensmith_bsn::{Fields, Mistake, PartKind, Path, Thing, ValueKind};

use crate::relation::Relation;
use crate::values::find_type;

/// The things of a file. Each one stands behind the one that it is in.
#[derive(Debug, Default)]
pub(crate) struct Source {
    pub(crate) things: Vec<SourceThing>,
}

#[derive(Debug, Default)]
pub(crate) struct SourceThing {
    /// The thing that it is in, and how. Those at the top have none.
    pub(crate) owner: Option<(usize, Relation)>,
    /// The name that other things point to.
    pub(crate) mark: Option<Arc<str>>,
    /// The name that the game sees.
    pub(crate) name: Option<Arc<str>>,
    pub(crate) base: Option<AssetPath<'static>>,
    pub(crate) components: Vec<SourceComponent>,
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
    /// Reads a file, and tells in the log what is left out.
    pub(crate) fn read(
        path: &AssetPath<'static>,
        text: &str,
        registry: &TypeRegistry,
    ) -> Result<Self, Mistake> {
        let scene = wrensmith_bsn::read(text)?;
        let mut reader = Reader {
            path,
            lines: Lines::of(text),
            registry,
            source: Self::default(),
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
                match Relation::find(registry, &name) {
                    Ok(relation) => {
                        let owner = Some((at, relation));
                        waiting.extend(things.iter().rev().map(|thing| (thing, owner)));
                    }
                    Err(problem) => reader.tell(related.start, &name, problem),
                }
            }
        }
        Ok(reader.source)
    }

    /// Returns the other scenes that this one needs.
    pub(crate) fn bases(&self) -> impl Iterator<Item = &AssetPath<'static>> {
        self.things.iter().filter_map(|thing| thing.base.as_ref())
    }
}

struct Reader<'a> {
    path: &'a AssetPath<'static>,
    lines: Lines,
    registry: &'a TypeRegistry,
    source: Source,
}

impl Reader<'_> {
    fn thing(&mut self, thing: &Thing<'_>, owner: Option<(usize, Relation)>) {
        let mut made = SourceThing {
            owner,
            ..SourceThing::default()
        };
        for part in &thing.parts {
            match &part.kind {
                PartKind::Name(name) => {
                    made.mark = Some((*name).into());
                    made.name.clone_from(&made.mark);
                }
                PartKind::Scene { file, .. } => match AssetPath::try_parse(file) {
                    Ok(_) if made.base.is_some() => {
                        self.tell(part.start, file, "a thing can start from one scene only");
                    }
                    Ok(base) => made.base = Some(base.into_owned()),
                    Err(_) => self.tell(part.start, file, "this is no path of a file"),
                },
                PartKind::Component { path, fields } => {
                    let text = Text {
                        text: part.text.into(),
                        line: self.lines.at(part.start),
                    };
                    self.component(&mut made, path, fields, text);
                }
                PartKind::Template { path, .. } | PartKind::TemplateValue { path, .. } => {
                    self.tell(part.start, path.text, "a file cannot use a template");
                }
                _ => self.tell(part.start, part.text, "it is of an unknown kind"),
            }
        }
        self.source.things.push(made);
    }

    fn component(&self, thing: &mut SourceThing, path: &Path<'_>, fields: &Fields<'_>, text: Text) {
        let name = path.type_path();
        let Some((kind, _)) = find_type(self.registry, &name) else {
            let problem = "the game has no such type, or it lacks `#[derive(Reflect)]`";
            return self.tell(path.start, &name, problem);
        };
        if kind.type_id() == TypeId::of::<Name>() {
            // Bevy keeps more in a name than its text.
            return match name_in(fields) {
                Some(name) => thing.name = Some(name),
                None => self.tell(path.start, &name, "the name of a thing is one text"),
            };
        }
        if let Err(problem) = is_component(kind) {
            return self.tell(path.start, &name, problem);
        }
        let kind = kind.type_id();
        let known = thing.components.iter_mut();
        match known.into_iter().find(|known| known.kind == kind) {
            Some(known) => known.parts.push(text),
            None => thing.components.push(SourceComponent {
                kind,
                parts: vec![text],
            }),
        }
    }

    fn tell(&self, at: usize, what: &str, problem: &str) {
        let (path, line) = (self.path, self.lines.at(at));
        error!("{path}, line {line}: `{what}` is left out: {problem}");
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
fn is_component(kind: &TypeRegistration) -> Result<(), &'static str> {
    if kind.data::<ReflectComponent>().is_none() {
        return Err("it is no component, or it lacks `#[reflect(Component)]`");
    }
    crate::values::is_part_of_a_thing(kind)
        .then_some(())
        .ok_or("it belongs to the whole game, and to no thing")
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
