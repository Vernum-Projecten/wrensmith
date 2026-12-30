// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A scene with the scenes in it, ready to be spawned.

use std::any::TypeId;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

use bevy::asset::{AssetPath, AssetServer};
use bevy::ecs::entity::Entity;
use bevy::reflect::{PartialReflect, TypeRegistry};
use wrensmith_bsn::{Limits, PartKind, read_part};

use crate::compile::{SourceThing, Text};
use crate::left_out::{LeftOut, Why};
use crate::loader::Sources;
use crate::relation::Relation;
use crate::values::Maker;

/// A scene. The first thing is the one that the game spawns, and each other one stands behind the
/// one that it is in.
pub(crate) struct Flat {
    pub(crate) path: AssetPath<'static>,
    pub(crate) things: Vec<FlatThing>,
    /// The things that values can point to, for each file.
    marks: HashMap<(usize, Arc<str>), usize>,
    /// The files that were put together here, which is one for each use of a scene.
    files: usize,
    pub(crate) left_out: Vec<LeftOut>,
    /// The endings of files that this program has no loader for.
    no_loader: HashSet<String>,
}

#[derive(Default)]
pub(crate) struct FlatThing {
    pub(crate) owner: Option<(usize, Relation)>,
    pub(crate) name: Option<Arc<str>>,
    pub(crate) components: Vec<FlatComponent>,
}

pub(crate) struct FlatComponent {
    pub(crate) kind: TypeId,
    pub(crate) value: FlatValue,
    /// What it is made from. The same parts give the same value.
    pub(crate) layers: Vec<Layer>,
}

#[derive(Clone)]
pub(crate) enum FlatValue {
    Made(Arc<dyn PartialReflect>),
    /// It points to other things, so each spawn makes its own.
    Points,
}

/// Parts of one file, that go over those of the file that it starts from.
#[derive(Clone)]
pub(crate) struct Layer {
    file: usize,
    path: AssetPath<'static>,
    parts: Vec<Text>,
}

impl FlatComponent {
    /// Whether two files say the same about it.
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        fn parts(component: &FlatComponent) -> impl Iterator<Item = &Arc<str>> {
            let layers = component.layers.iter();
            layers.flat_map(|layer| layer.parts.iter().map(|part| &part.text))
        }
        parts(self).eq(parts(other))
    }
}

/// The scenes in a scene make too many things.
#[derive(Clone, Copy, Debug, thiserror::Error)]
#[error("with the scenes in it, the scene has more than {0} parts")]
pub struct TooLarge(usize);

impl TooLarge {
    pub(crate) fn check(parts: usize) -> Result<(), Self> {
        let most = Limits::default().parts;
        if parts > most {
            return Err(Self(most));
        }
        Ok(())
    }
}

impl fmt::Debug for Flat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let things = self.things.len();
        write!(f, "{} with {things} things", self.path)
    }
}

impl Flat {
    pub(crate) fn of(
        path: &AssetPath<'static>,
        sources: &Sources,
        registry: &TypeRegistry,
        server: &AssetServer,
        no_loader: HashSet<String>,
    ) -> Result<Self, TooLarge> {
        let mut flat = Self {
            path: path.clone(),
            things: vec![FlatThing::default()],
            marks: HashMap::new(),
            files: 0,
            left_out: Vec::new(),
            no_loader,
        };
        let mut flattener = Flattener {
            sources,
            registry,
            parts: 0,
        };
        flattener.add(&mut flat, path, 0)?;
        let left_out = sources.values().flat_map(|source| &source.left_out);
        flat.left_out.extend(left_out.cloned());
        flat.make_values(registry, server);
        Ok(flat)
    }

    /// Makes what can be made before the scene is spawned, and notes what does not fit.
    fn make_values(&mut self, registry: &TypeRegistry, server: &AssetServer) {
        let mut things = std::mem::take(&mut self.things);
        // The things have no entities yet, and any one shows whether the rest fits.
        let nobody = |_: usize| Some(Entity::PLACEHOLDER);
        for component in things.iter_mut().flat_map(|thing| &mut thing.components) {
            let mut left_out = Vec::new();
            let made = self.make(registry, server, component, &nobody, &mut left_out);
            self.left_out.append(&mut left_out);
            let mut parts = component.layers.iter().flat_map(|layer| &layer.parts);
            // A `#` in a text only costs a little time.
            if let Some(made) = made
                && !parts.any(|part| part.text.contains('#'))
            {
                component.value = FlatValue::Made(made.into());
            }
        }
        self.things = things;
    }

    /// Makes a component from its parts. `find` knows the entity of each thing.
    pub(crate) fn make(
        &self,
        registry: &TypeRegistry,
        server: &AssetServer,
        component: &FlatComponent,
        find: &dyn Fn(usize) -> Option<Entity>,
        left_out: &mut Vec<LeftOut>,
    ) -> Option<Box<dyn PartialReflect>> {
        let kind = registry.get(component.kind)?;
        let mut made = None;
        for layer in &component.layers {
            let find = |name: &str| find(*self.marks.get(&(layer.file, Arc::from(name)))?);
            for Text { text, line } in &layer.parts {
                let Ok(part) = read_part(text, Limits::default()) else {
                    continue;
                };
                let PartKind::Component { path, fields } = part.kind else {
                    continue;
                };
                let what = path.type_path().into_owned();
                let mut maker = Maker::new(registry, server, &find);
                maker.no_loader = Some(&self.no_loader);
                made = maker.component(kind, &[(path, fields)], made);
                left_out.extend(maker.not_loaded.into_iter().map(|file| LeftOut {
                    file: layer.path.clone(),
                    line: *line,
                    what: file,
                    why: Why::NoLoader,
                }));
                left_out.extend(maker.misfits.into_iter().map(|misfit| LeftOut {
                    file: layer.path.clone(),
                    line: *line,
                    what: what.clone(),
                    why: Why::Value(misfit),
                }));
            }
        }
        made
    }
}

struct Flattener<'a> {
    sources: &'a Sources,
    registry: &'a TypeRegistry,
    parts: usize,
}

impl Flattener<'_> {
    /// Adds the things of a file. Its top goes into the thing `root`.
    ///
    /// It calls itself for each scene in a scene, and the loader limits how deep these stand.
    fn add(
        &mut self,
        flat: &mut Flat,
        path: &AssetPath<'static>,
        root: usize,
    ) -> Result<(), TooLarge> {
        let sources = self.sources;
        let Some(source) = sources.get(path) else {
            return Ok(());
        };
        let file = flat.files;
        flat.files = file.saturating_add(1);
        let tops = source.things.iter().filter(|thing| thing.owner.is_none());
        let tops = tops.count();
        let has_one = tops == 1;
        if tops > 1
            && let Some(root) = flat.things.get_mut(root)
        {
            self.give_place(root, path, file);
        }
        let mut places: Vec<usize> = Vec::with_capacity(source.things.len());
        for thing in &source.things {
            let owner = thing.owner.and_then(|(owner, relation)| {
                let owner = places.get(owner).copied();
                owner.map(|owner| (owner, relation))
            });
            let at = if has_one && owner.is_none() {
                root
            } else {
                flat.things.push(FlatThing {
                    owner: Some(owner.unwrap_or((root, Relation::Child))),
                    ..FlatThing::default()
                });
                flat.things.len().saturating_sub(1)
            };
            places.push(at);
            self.count(thing)?;
            if let Some(mark) = &thing.mark {
                flat.marks.entry((file, Arc::clone(mark))).or_insert(at);
            }
            if let Some(base) = &thing.base {
                self.add(flat, &base.path, at)?;
            }
            put(flat, path, file, thing, at);
        }
        Ok(())
    }

    fn count(&mut self, thing: &SourceThing) -> Result<(), TooLarge> {
        self.parts = self.parts.saturating_add(thing.size());
        TooLarge::check(self.parts)
    }

    /// Several things at the top of a file stand where they say, and can be seen, only when what they
    /// are in has a place and can be seen too.
    fn give_place(&self, thing: &mut FlatThing, path: &AssetPath<'static>, file: usize) {
        for name in PLACE {
            // A game without pictures has only the first one.
            let Some(kind) = self.registry.get_with_type_path(name) else {
                continue;
            };
            let part = Text {
                text: name.into(),
                line: 1,
            };
            thing.components.push(FlatComponent {
                kind: kind.type_id(),
                value: FlatValue::Points,
                layers: vec![Layer {
                    file,
                    path: path.clone(),
                    parts: vec![part],
                }],
            });
        }
    }
}

/// What a thing needs so that others can stand in it.
const PLACE: [&str; 2] = [
    "bevy_transform::components::transform::Transform",
    "bevy_camera::visibility::Visibility",
];

/// Puts the parts of a thing over what a scene brought.
fn put(flat: &mut Flat, path: &AssetPath<'static>, file: usize, thing: &SourceThing, at: usize) {
    let Some(target) = flat.things.get_mut(at) else {
        return;
    };
    if thing.name.is_some() {
        target.name.clone_from(&thing.name);
    }
    for component in &thing.components {
        let layer = Layer {
            file,
            path: path.clone(),
            parts: component.parts.clone(),
        };
        let known = target.components.iter_mut();
        match known.into_iter().find(|known| known.kind == component.kind) {
            Some(known) => known.layers.push(layer),
            None => target.components.push(FlatComponent {
                kind: component.kind,
                value: FlatValue::Points,
                layers: vec![layer],
            }),
        }
    }
}
