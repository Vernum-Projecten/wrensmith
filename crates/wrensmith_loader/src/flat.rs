// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A scene with the scenes in it, ready to be spawned.

use std::any::TypeId;
use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use bevy::asset::AssetPath;
use bevy::ecs::entity::Entity;
use bevy::reflect::{PartialReflect, TypeRegistry};
use wrensmith_bsn::{Fields, Limits, PartKind, read_part};

use crate::compile::{Source, SourceComponent, SourceThing, Text};
use crate::left_out::{LeftOut, Notes, Why};
use crate::loader::Sources;
use crate::relation::Relation;
use crate::settings::Setting;
use crate::size::{Size, TooLarge, check_depth};
use crate::values::{Files, Maker};

/// A scene. The first thing is the one that the game spawns, and each other one stands behind the
/// one that it is in.
pub(crate) struct Flat {
    pub(crate) path: AssetPath<'static>,
    pub(crate) things: Vec<FlatThing>,
    /// The resources that the scene sets, which are those of its own file.
    settings: Vec<FlatComponent>,
    /// The things that values can point to, for each file.
    marks: HashMap<(usize, Arc<str>), usize>,
    /// The files that were put together here, which is one for each use of a scene.
    files: usize,
    pub(crate) left_out: Notes,
    /// Its own file and every scene in it, also one that cannot be read.
    pub(crate) needs: Vec<AssetPath<'static>>,
    /// The scenes in it that are not there.
    pub(crate) missing: Vec<AssetPath<'static>>,
    /// Its own file has no bytes now.
    pub(crate) is_blank: bool,
    /// The scenes in it that are empty or no scenes now, so somebody can be in the middle of writing them.
    pub(crate) unfinished: Vec<AssetPath<'static>>,
    /// Loads the files that its values name.
    pub(crate) loads: Files,
    pub(crate) size: Size,
    /// How many things stand inside each other.
    pub(crate) depth: usize,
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
        self.words().eq(other.words())
    }

    /// Returns what the files say about it, the one below first.
    pub(crate) fn words(&self) -> impl Iterator<Item = &Arc<str>> {
        let layers = self.layers.iter();
        layers.flat_map(|layer| layer.parts.iter().map(|part| &part.text))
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
        files: Files,
    ) -> Result<Self, TooLarge> {
        let mut flat = Self {
            path: path.clone(),
            things: vec![FlatThing::default()],
            settings: Vec::new(),
            marks: HashMap::new(),
            files: 0,
            loads: files,
            left_out: Notes::default(),
            needs: sources.keys().cloned().collect(),
            missing: Vec::new(),
            is_blank: sources.get(path).is_some_and(|source| source.is_blank),
            unfinished: Vec::new(),
            size: Size::default(),
            depth: 1,
        };
        let mut flattener = Flattener {
            sources,
            registry,
            depths: vec![1],
            around: 0,
        };
        flattener.add(&mut flat, path, 0)?;
        let mut read: Vec<(String, &Source)> = sources
            .iter()
            .map(|(path, source)| (path.to_string(), source))
            .collect();
        read.sort_unstable_by(|(one, _), (other, _)| one.cmp(other));
        for (_, source) in read {
            flat.left_out.add_all(&source.left_out);
        }
        let missing = sources.iter().filter(|(_, source)| source.is_missing);
        flat.missing = missing.map(|(path, _)| path.clone()).collect();
        let unfinished = sources
            .iter()
            .filter(|(inside, source)| *inside != path && (source.is_blank || source.has_mistake));
        flat.unfinished = unfinished.map(|(path, _)| path.clone()).collect();
        flat.make_values(registry);
        for left_out in &mut flat.left_out.list {
            left_out.file = flat.loads.as_written(&left_out.file);
        }
        Ok(flat)
    }

    /// Makes what can be made before the scene is spawned, and notes what does not fit.
    fn make_values(&mut self, registry: &TypeRegistry) {
        let mut things = std::mem::take(&mut self.things);
        let mut left_out = std::mem::take(&mut self.left_out);
        // The things have no entities yet, and any one shows whether the rest fits. Each has its own, because a list
        // can have one of them only once.
        let nobody = |at: usize| Entity::from_raw_u32(u32::try_from(at).ok()?);
        let mut settings = std::mem::take(&mut self.settings);
        let components = things.iter_mut().flat_map(|thing| &mut thing.components);
        for component in components.chain(&mut settings) {
            let made = self.make(registry, component, &self.loads, &nobody, &mut left_out);
            let mut parts = component.layers.iter().flat_map(|layer| &layer.parts);
            // A `#` in a text only costs a little time.
            if let Some(made) = made
                && !parts.any(|part| part.text.contains('#'))
            {
                component.value = FlatValue::Made(made.into());
            }
        }
        self.things = things;
        self.settings = settings;
        self.left_out = left_out;
    }

    /// Returns what the scene sets, for the things that it has as `entities`.
    pub(crate) fn settings(
        &self,
        registry: &TypeRegistry,
        entities: &[Option<Entity>],
    ) -> Vec<Setting> {
        let find = |at: usize| entities.get(at).copied().flatten();
        let all = self.settings.iter().filter_map(|setting| {
            let notes = &mut Notes::default();
            let whole = self.make(registry, setting, &self.loads, &find, notes)?;
            let parts = setting.words().filter_map(|text| {
                match read_part(text, Limits::default()).ok()?.kind {
                    PartKind::Component { fields, .. } => Some(fields),
                    _ => None,
                }
            });
            let parts: Vec<Fields<'_>> = parts.collect();
            Some(Setting::new(setting.kind, whole, &parts))
        });
        all.collect()
    }

    /// Returns the entities that a component points to, in the order of its text.
    pub(crate) fn targets(
        &self,
        component: &FlatComponent,
        entities: &[Option<Entity>],
    ) -> Vec<Option<Entity>> {
        let mut targets = Vec::new();
        for layer in &component.layers {
            for part in &layer.parts {
                // A `#` in a text only costs a little time.
                for name in part.text.split('#').skip(1) {
                    let is_in_name = |sign: char| sign.is_alphanumeric() || sign == '_';
                    let end = name.find(|sign| !is_in_name(sign)).unwrap_or(name.len());
                    let name = name.get(..end).unwrap_or_default();
                    let at = self.marks.get(&(layer.file, Arc::from(name)));
                    targets.push(at.and_then(|at| *entities.get(*at)?));
                }
            }
        }
        targets
    }

    /// Makes a component from its parts. `find` knows the entity of each thing.
    pub(crate) fn make(
        &self,
        registry: &TypeRegistry,
        component: &FlatComponent,
        loads: &Files,
        find: &dyn Fn(usize) -> Option<Entity>,
        left_out: &mut Notes,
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
                let mut maker = Maker::new(registry, loads, &find);
                maker.needs_loader = true;
                made = maker.component(kind, &[(path, fields)], made);
                let mut note = |what, why, times| {
                    left_out.add(LeftOut {
                        file: layer.path.clone(),
                        line: *line,
                        what,
                        why,
                        times,
                    });
                };
                for file in maker.not_loaded {
                    note(file, Why::NoLoader, 1);
                }
                for (misfit, times) in maker.misfits {
                    note(what.clone(), Why::Value(misfit), times);
                }
                left_out.more = left_out.more.saturating_add(maker.more_misfits);
            }
        }
        made
    }
}

struct Flattener<'a> {
    sources: &'a Sources,
    registry: &'a TypeRegistry,
    /// How deep each thing stands.
    depths: Vec<usize>,
    /// The thing around several ones at the top of the first file, which stands in no file.
    around: usize,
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
            if file == 0 {
                self.around = 1;
            }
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
                let owner = owner.unwrap_or((root, Relation::Child));
                self.goes_into(flat, owner.0)?;
                flat.things.push(FlatThing {
                    owner: Some(owner),
                    ..FlatThing::default()
                });
                flat.things.len().saturating_sub(1)
            };
            places.push(at);
            flat.size = flat.size.with(thing.size());
            flat.size.check()?;
            for mark in &thing.marks {
                flat.marks.entry((file, Arc::clone(mark))).or_insert(at);
            }
            if let Some(base) = &thing.base {
                self.add(flat, &base.path, at)?;
            }
            put(flat, path, file, thing, at);
            put_settings(flat, path, file, thing);
        }
        Ok(())
    }

    /// Notes how deep the next thing stands, over all files.
    fn goes_into(&mut self, flat: &mut Flat, owner: usize) -> Result<(), TooLarge> {
        let depth = self.depths.get(owner).copied().unwrap_or(1);
        let depth = depth.saturating_add(1);
        check_depth(depth.saturating_sub(self.around))?;
        self.depths.push(depth);
        flat.depth = flat.depth.max(depth);
        Ok(())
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

/// Keeps the settings of the file that the game spawns, and notes those of a scene inside it.
fn put_settings(flat: &mut Flat, path: &AssetPath<'static>, file: usize, thing: &SourceThing) {
    for SourceComponent { kind, parts } in &thing.settings {
        if file > 0 {
            for part in parts {
                let what = part.text.split(['(', '{']).next().unwrap_or_default();
                flat.left_out.add(LeftOut {
                    file: path.clone(),
                    line: part.line,
                    what: what.trim_end().to_owned(),
                    why: Why::InsideAnotherScene,
                    times: 1,
                });
            }
            continue;
        }
        let layer = Layer {
            file,
            path: path.clone(),
            parts: parts.clone(),
        };
        let mut known = flat.settings.iter_mut();
        match known.find(|known| known.kind == *kind) {
            Some(known) => known.layers.push(layer),
            None => flat.settings.push(FlatComponent {
                kind: *kind,
                value: FlatValue::Points,
                layers: vec![layer],
            }),
        }
    }
}
