// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! From the values in a scene to those of Bevy, and back.
//!
//! Bevy 0.20 has no loader for scene files. Its registry knows each type by its name, with its
//! fields and its default, so nothing here knows a type of its own but the numbers of a range.
//! A value that the file leaves out keeps what is there, which is the default at first.

mod files;
mod leaf;
mod lists;
#[cfg(test)]
mod tests;
mod texts;
mod types;
mod write;

use std::any::TypeId;
use std::collections::{BTreeMap, HashSet};
use std::fmt;

use bevy::asset::{AssetPath, ReflectAsset, ReflectHandle, UntypedAssetId, UntypedHandle};
use bevy::ecs::entity::Entity;
use bevy::ecs::reflect::{ReflectComponent, ReflectResource};
use bevy::ecs::resource::IsResource;
use bevy::reflect::enums::{DynamicEnum, DynamicVariant, Enum, EnumInfo, VariantInfo, VariantType};
use bevy::reflect::std_traits::ReflectDefault;
use bevy::reflect::structs::DynamicStruct;
use bevy::reflect::tuple::DynamicTuple;
use bevy::reflect::tuple_struct::DynamicTupleStruct;
use bevy::reflect::{
    NamedField, PartialReflect, Reflect, ReflectFromReflect, ReflectMut, TypeInfo,
    TypeRegistration, TypeRegistry,
};
use wrensmith_bsn::{Fields, LIST, ListedValue, NamedValue, PAIR, Path, Value, ValueKind};

pub use files::Files;
use lists::{is_list, put, tuple_values};
pub use texts::texts_in;
pub use types::{find_type, split};
pub use write::write;

/// The most signs of a value in a message.
const MOST_SIGNS: usize = 60;

/// The most different misfits that one component keeps. Nobody reads more.
const MOST_MISFITS: usize = 1000;

/// Why a value is left out, for the user.
pub type Misfit = String;

/// Turns the values of a scene into those of Bevy.
pub struct Maker<'a> {
    registry: &'a TypeRegistry,
    loads: &'a Files,
    /// Finds a thing by the name behind `#`.
    find: &'a dyn Fn(&str) -> Option<Entity>,
    /// The files that the values name.
    pub files: HashSet<UntypedAssetId>,
    /// The values that did not fit, each with how often that was.
    pub misfits: BTreeMap<Misfit, usize>,
    /// How many others did not fit.
    pub(crate) more_misfits: usize,
    /// Leaves out each file that nothing in this program loads. Without its plugins, a type of Bevy is
    /// there and its files are not, and Bevy panics when it is asked for one.
    pub(crate) needs_loader: bool,
    /// The files that were left out for that.
    pub(crate) not_loaded: Vec<String>,
    /// The way to the value that is being made, for messages.
    way: Vec<String>,
}

impl fmt::Debug for Maker<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Maker")
            .field("files", &self.files)
            .field("misfits", &self.misfits)
            .finish_non_exhaustive()
    }
}

impl<'a> Maker<'a> {
    /// Starts one that knows the types of a game. `find` knows the things in the same file.
    pub fn new(
        registry: &'a TypeRegistry,
        loads: &'a Files,
        find: &'a dyn Fn(&str) -> Option<Entity>,
    ) -> Self {
        Self {
            registry,
            loads,
            find,
            files: HashSet::new(),
            misfits: BTreeMap::new(),
            more_misfits: 0,
            needs_loader: false,
            not_loaded: Vec::new(),
            way: Vec::new(),
        }
    }

    /// Makes a component from its parts, of which a later one goes over an earlier one.
    ///
    /// Returns nothing when none of them fits. A single value that does not fit is only left out.
    /// `start` is the value from another scene that this one goes over.
    pub fn component(
        &mut self,
        kind: &TypeRegistration,
        parts: &[(Path<'_>, Fields<'_>)],
        start: Option<Box<dyn PartialReflect>>,
    ) -> Option<Box<dyn PartialReflect>> {
        let mut made = start;
        for (path, fields) in parts {
            self.way = vec![path.type_path().into_owned()];
            let start = match &mut made {
                Some(made) => self.write_typed(&mut **made, kind, path, fields),
                None => self.make_from_default(kind, path, fields).map(|new| {
                    made = Some(new);
                }),
            };
            if let Err(misfit) = start {
                self.note(&misfit);
            }
        }
        made
    }

    /// Makes a value that starts from the default of its type, when it has one.
    fn make_from_default(
        &mut self,
        kind: &TypeRegistration,
        path: &Path<'_>,
        fields: &Fields<'_>,
    ) -> Result<Box<dyn PartialReflect>, Misfit> {
        let Some(made) = default_of(kind) else {
            return self.make_typed(kind, path, fields);
        };
        let mut made = made.into_partial_reflect();
        self.write_typed(&mut *made, kind, path, fields)?;
        Ok(made)
    }

    /// Notes that the value at the way of now is left out.
    fn note(&mut self, misfit: &str) {
        let way = self.way.join(".");
        let misfit = format!("`{way}`: {misfit}");
        let has_room = self.misfits.len() < MOST_MISFITS;
        let times = if let Some(times) = self.misfits.get_mut(&misfit) {
            times
        } else if has_room {
            self.misfits.entry(misfit).or_default()
        } else {
            &mut self.more_misfits
        };
        *times = times.saturating_add(1);
    }

    /// Writes a value over one that is there. A value inside it that does not fit is noted and
    /// left out.
    ///
    /// # Errors
    ///
    /// Returns why the whole value does not fit.
    pub fn write_value(
        &mut self,
        target: &mut dyn PartialReflect,
        value: &Value<'_>,
    ) -> Result<(), Misfit> {
        let info = target.get_represented_type_info();
        let info = info.ok_or("Bevy does not know this type")?;
        let kind = self.kind(info.type_id())?;
        if is_whole(kind) || is_option(kind) || is_list(kind) {
            let made = self.make_value(kind.type_id(), value)?;
            return put(target, made);
        }
        if let TypeInfo::Tuple(info) = info
            && let Some(values) = tuple_values(value, info.field_len())
        {
            check_count(values.len(), info.field_len())?;
            self.write_listed(&values, &mut target.reflect_mut());
            return Ok(());
        }
        match (&value.kind, info) {
            (ValueKind::Type { path, fields }, _) => self.write_typed(target, kind, path, fields),
            (ValueKind::Tuple { values, .. }, TypeInfo::Tuple(info)) => {
                check_count(values.len(), info.field_len())?;
                self.write_listed(values, &mut target.reflect_mut());
                Ok(())
            }
            _ => {
                let made = self.make_value(kind.type_id(), value)?;
                put(target, made)
            }
        }
    }

    /// Writes the values behind the name of a type over one that is there.
    fn write_typed(
        &mut self,
        target: &mut dyn PartialReflect,
        kind: &TypeRegistration,
        path: &Path<'_>,
        fields: &Fields<'_>,
    ) -> Result<(), Misfit> {
        let choice = self.choice_of(kind, path)?;
        if matches!(fields, Fields::None) {
            if choice.is_none() {
                // As in Bevy, the name of a type alone changes nothing in what is there.
                return Ok(());
            }
            let made = self.make_typed(kind, path, fields)?;
            return put(target, made);
        }
        let is_same_choice = |target: &dyn Enum| choice.as_deref() == Some(target.variant_name());
        let mut there = target.reflect_mut();
        // The same choice keeps the values that the file leaves out.
        match (&there, fields) {
            (ReflectMut::Struct(_), Fields::Named { values, .. }) => {
                self.write_named(values, &mut there);
            }
            (ReflectMut::Enum(choice), Fields::Named { values, .. })
                if is_same_choice(&**choice)
                    && values.iter().all(|it| choice.index_of(it.name).is_some()) =>
            {
                self.write_named(values, &mut there);
            }
            (ReflectMut::TupleStruct(parts), Fields::Listed { values, .. }) => {
                check_count(values.len(), parts.field_len())?;
                self.write_listed(values, &mut there);
            }
            (ReflectMut::Enum(choice), Fields::Listed { values, .. })
                if is_same_choice(&**choice)
                    && choice.is_variant(VariantType::Tuple)
                    && values.len() == choice.field_len() =>
            {
                self.write_listed(values, &mut there);
            }
            _ => {
                let made = self.make_typed(kind, path, fields)?;
                return put(target, made);
            }
        }
        Ok(())
    }

    fn write_named(&mut self, values: &[NamedValue<'_>], target: &mut ReflectMut<'_>) {
        for named in values {
            self.way.push(named.name.to_owned());
            let field = match target {
                ReflectMut::Struct(target) => target.field_mut(named.name),
                ReflectMut::Enum(target) => target.field_mut(named.name),
                _ => None,
            };
            let done = match field {
                _ if named.is_property => Err("only a template has values with `@`".to_owned()),
                Some(target) => self.write_value(target, &named.value),
                None => Err("the type has no such field".to_owned()),
            };
            if let Err(misfit) = done {
                self.note(&misfit);
            }
            self.way.pop();
        }
    }

    fn write_listed(&mut self, values: &[ListedValue<'_>], target: &mut ReflectMut<'_>) {
        for (at, listed) in values.iter().enumerate() {
            self.way.push(at.to_string());
            let field = match target {
                ReflectMut::TupleStruct(target) => target.field_mut(at),
                ReflectMut::Tuple(target) => target.field_mut(at),
                ReflectMut::Enum(target) => target.field_at_mut(at),
                _ => None,
            };
            let done = match field {
                Some(target) => self.write_value(target, &listed.value),
                None => Err("the type has no such value".to_owned()),
            };
            if let Err(misfit) = done {
                self.note(&misfit);
            }
            self.way.pop();
        }
    }

    /// Makes a new value of a type.
    fn make_value(
        &mut self,
        wanted: TypeId,
        value: &Value<'_>,
    ) -> Result<Box<dyn PartialReflect>, Misfit> {
        let kind = self.kind(wanted)?;
        if let Some(handle) = kind.data::<ReflectHandle>() {
            return self.make_handle(kind, handle, value);
        }
        if let Some(inner) = inner_of_option(kind)
            && !names_choice_of_option(value)
        {
            return self.make_option(kind, inner, value);
        }
        if is_list(kind) {
            return self.make_list(kind, value);
        }
        if let TypeInfo::Tuple(info) = kind.type_info()
            && let Some(values) = tuple_values(value, info.field_len())
        {
            return self.make_tuple(kind, &values, value.text);
        }
        match &value.kind {
            ValueKind::Type { path, fields } => self.make_from_default(kind, path, fields),
            ValueKind::Reference(name) if wanted == TypeId::of::<Entity>() => {
                let thing = (self.find)(name);
                let thing = thing.ok_or_else(|| format!("no thing has the name `#{name}`"))?;
                Ok(Box::new(thing))
            }
            ValueKind::Range { from, to, with_end } => {
                leaf::make_range(self.registry, wanted, from, to, *with_end)
                    .ok_or_else(|| misfit(value.text, kind))
            }
            ValueKind::Tuple { values, .. } => self.make_tuple(kind, values, value.text),
            _ => leaf::make(kind, value).ok_or_else(|| misfit(value.text, kind)),
        }
    }

    /// Makes a value from the name of its type and the values behind it.
    fn make_typed(
        &mut self,
        kind: &TypeRegistration,
        path: &Path<'_>,
        fields: &Fields<'_>,
    ) -> Result<Box<dyn PartialReflect>, Misfit> {
        let choice = self.choice_of(kind, path)?;
        match (kind.type_info(), choice, fields) {
            (TypeInfo::Enum(info), Some(choice), _) => {
                self.make_choice(kind, info, &choice, fields)
            }
            (_, _, Fields::None) => {
                let made =
                    default_of(kind).ok_or("it needs its values, because it has no default")?;
                Ok(made.into_partial_reflect())
            }
            (TypeInfo::Enum(_), None, _) => {
                Err("the name of a choice has to stand here".to_owned())
            }
            (TypeInfo::Struct(info), _, Fields::Named { values, .. }) => {
                let field = |name: &str| info.field(name).map(NamedField::type_id);
                let mut made = self.make_named(values, field)?;
                made.set_represented_type(Some(kind.type_info()));
                whole(kind, &made)
            }
            (TypeInfo::TupleStruct(info), _, Fields::Listed { values, .. }) => {
                check_count(values.len(), info.field_len())?;
                let mut made = DynamicTupleStruct::default();
                for part in self.make_listed(values, |at| Some(info.field_at(at)?.type_id()))? {
                    made.insert_boxed(part);
                }
                made.set_represented_type(Some(kind.type_info()));
                whole(kind, &made)
            }
            (TypeInfo::Opaque(_), _, Fields::Named { values, .. }) => {
                leaf::make_from_named(kind, values).ok_or_else(|| misfit(path.text, kind))
            }
            (_, _, Fields::Named { .. }) => Err("this type has no values with names".to_owned()),
            (_, _, Fields::Listed { .. }) => {
                Err("this type has no values without names".to_owned())
            }
        }
    }

    fn make_choice(
        &mut self,
        kind: &TypeRegistration,
        info: &EnumInfo,
        choice: &str,
        fields: &Fields<'_>,
    ) -> Result<Box<dyn PartialReflect>, Misfit> {
        let Some(variant) = info.variant(choice) else {
            let all = info.variant_names().join(", ");
            return Err(format!("there is no choice `{choice}`, only {all}"));
        };
        let made = match (variant, fields) {
            (VariantInfo::Unit(_), Fields::None) => DynamicVariant::Unit,
            (VariantInfo::Struct(info), Fields::Named { values, .. }) => {
                let field = |name: &str| info.field(name).map(NamedField::type_id);
                DynamicVariant::Struct(self.make_named(values, field)?)
            }
            (VariantInfo::Tuple(info), Fields::Listed { values, .. }) => {
                check_count(values.len(), info.field_len())?;
                let mut made = DynamicTuple::default();
                for part in self.make_listed(values, |at| Some(info.field_at(at)?.type_id()))? {
                    made.insert_boxed(part);
                }
                DynamicVariant::Tuple(made)
            }
            (VariantInfo::Unit(_), _) => {
                return Err(format!("the choice `{choice}` takes no values"));
            }
            (VariantInfo::Struct(_), _) => {
                return Err(format!("the values of the choice `{choice}` have names"));
            }
            (VariantInfo::Tuple(_), _) => {
                return Err(format!("the choice `{choice}` takes values without names"));
            }
        };
        let mut made = DynamicEnum::new(choice, made);
        made.set_represented_type(Some(kind.type_info()));
        whole(kind, &made)
    }

    fn make_named(
        &mut self,
        values: &[NamedValue<'_>],
        field: impl Fn(&str) -> Option<TypeId>,
    ) -> Result<DynamicStruct, Misfit> {
        let mut made = DynamicStruct::default();
        for named in values {
            let wanted = field(named.name).filter(|_| !named.is_property);
            let wanted = wanted.ok_or_else(|| format!("the type has no field `{}`", named.name))?;
            made.insert_boxed(named.name, self.make_value(wanted, &named.value)?);
        }
        Ok(made)
    }

    fn make_listed(
        &mut self,
        values: &[ListedValue<'_>],
        field: impl Fn(usize) -> Option<TypeId>,
    ) -> Result<Vec<Box<dyn PartialReflect>>, Misfit> {
        let values = values.iter().enumerate();
        values
            .map(|(at, listed)| {
                let wanted = field(at).ok_or("there are too many values")?;
                self.make_value(wanted, &listed.value)
            })
            .collect()
    }

    fn make_tuple(
        &mut self,
        kind: &TypeRegistration,
        values: &[ListedValue<'_>],
        text: &str,
    ) -> Result<Box<dyn PartialReflect>, Misfit> {
        let TypeInfo::Tuple(info) = kind.type_info() else {
            return Err(misfit(text, kind));
        };
        check_count(values.len(), info.field_len())?;
        if values.len() < info.field_len() {
            return Err("a value is missing, and it has no default".to_owned());
        }
        let mut made = DynamicTuple::default();
        for part in self.make_listed(values, |at| Some(info.field_at(at)?.type_id()))? {
            made.insert_boxed(part);
        }
        // Bevy has no way to make a tuple itself, and what it is in takes this one.
        made.set_represented_type(Some(kind.type_info()));
        Ok(Box::new(made))
    }

    /// Bevy takes a value for an optional one too.
    fn make_option(
        &mut self,
        kind: &TypeRegistration,
        inner: TypeId,
        value: &Value<'_>,
    ) -> Result<Box<dyn PartialReflect>, Misfit> {
        let is_empty = matches!(&value.kind, ValueKind::Text(text) if text.is_empty());
        let is_handle = self.kind(inner)?.data::<ReflectHandle>().is_some();
        let (choice, made) = if is_empty && is_handle {
            ("None", DynamicVariant::Unit)
        } else {
            let mut some = DynamicTuple::default();
            some.insert_boxed(self.make_value(inner, value)?);
            ("Some", DynamicVariant::Tuple(some))
        };
        let mut made = DynamicEnum::new(choice, made);
        made.set_represented_type(Some(kind.type_info()));
        whole(kind, &made)
    }

    /// Makes a handle from the path of a file, and lets Bevy load it.
    fn make_handle(
        &mut self,
        kind: &TypeRegistration,
        handle: &ReflectHandle,
        value: &Value<'_>,
    ) -> Result<Box<dyn PartialReflect>, Misfit> {
        let ValueKind::Text(path) = &value.kind else {
            return Err(misfit(value.text, kind));
        };
        let asset = handle.asset_type_id();
        let made = if path.is_empty() {
            UntypedHandle::default_for_type(asset)
        } else {
            let file = file_path(path).ok_or("this is no path of a file")?;
            if self.needs_loader && !self.is_loaded(asset, &file) {
                self.not_loaded.push(path.clone().into_owned());
                UntypedHandle::default_for_type(asset)
            } else {
                let made = self.loads.load(asset, file);
                if matches!(made, UntypedHandle::Strong(_)) {
                    self.files.insert(made.id());
                }
                made
            }
        };
        Ok(handle.typed(made).into_partial_reflect())
    }

    fn is_loaded(&self, asset: TypeId, file: &AssetPath<'static>) -> bool {
        // A plugin that brings files of its own says so here, with or without a loader.
        if self.registry.get_type_data::<ReflectAsset>(asset).is_some() {
            return true;
        }
        // A kind that is known without that has no plugin here. Bevy panics then, whatever loads the file.
        let has_no_plugin = file.label().is_some() && self.registry.get(asset).is_some();
        !has_no_plugin && self.loads.has_loader(asset, file)
    }

    /// Returns the choice that a name ends with, when the type has choices. Refuses the name of
    /// another type.
    fn choice_of(
        &self,
        kind: &TypeRegistration,
        path: &Path<'_>,
    ) -> Result<Option<String>, Misfit> {
        let name = path.type_path();
        if [LIST, PAIR].contains(&&*name) {
            return Err(misfit(path.text, kind));
        }
        let other = |name: &str| {
            let found = self.registry.get_with_type_path(name);
            found.is_some_and(|found| found.type_id() != kind.type_id())
        };
        if matches!(kind.type_info(), TypeInfo::Enum(_)) {
            if name == kind.type_info().type_path() {
                return Ok(None);
            }
            let (owner, choice) = split(&name);
            if owner.is_some_and(other) {
                return Err(misfit(path.text, kind));
            }
            return Ok(Some(choice.to_owned()));
        }
        if other(&name) {
            return Err(misfit(path.text, kind));
        }
        // A constant such as `Vec3::ONE` and a choice look the same.
        match split(&name) {
            (Some(owner), choice) if owner == kind.type_info().type_path() => Err(format!(
                "the type has no choices, and here stands `{choice}`"
            )),
            _ => Ok(None),
        }
    }

    fn kind(&self, wanted: TypeId) -> Result<&'a TypeRegistration, Misfit> {
        let found = self.registry.get(wanted);
        found.ok_or_else(|| "Bevy does not know the type of this value".to_owned())
    }
}

/// Reads the path of a file. A part of a file needs the file too.
#[must_use]
pub fn file_path(text: &str) -> Option<AssetPath<'static>> {
    let path = AssetPath::try_parse(text).ok()?;
    (!path.path().as_os_str().is_empty()).then(|| path.into_owned())
}

/// Whether a component can belong to a thing. Bevy keeps a resource as a component of an entity of
/// its own, and there is only one for the whole game.
#[must_use]
pub fn is_part_of_a_thing(kind: &TypeRegistration) -> bool {
    kind.data::<ReflectComponent>().is_some()
        && kind.data::<ReflectResource>().is_none()
        && kind.type_id() != TypeId::of::<IsResource>()
}

/// Whether a value is written as one, and its fields cannot be changed one by one.
fn is_whole(kind: &TypeRegistration) -> bool {
    kind.data::<ReflectHandle>().is_some() || matches!(kind.type_info(), TypeInfo::Opaque(_))
}

fn is_option(kind: &TypeRegistration) -> bool {
    inner_of_option(kind).is_some()
}

/// Returns the type in an `Option`.
#[must_use]
pub fn inner_of_option(kind: &TypeRegistration) -> Option<TypeId> {
    let info = kind.type_info();
    if !info.type_path().starts_with("core::option::Option<") {
        return None;
    }
    let some = info.as_enum().ok()?.variant("Some")?;
    let VariantInfo::Tuple(some) = some else {
        return None;
    };
    Some(some.field_at(0)?.type_id())
}

fn names_choice_of_option(value: &Value<'_>) -> bool {
    let ValueKind::Type { path, .. } = &value.kind else {
        return false;
    };
    let name = path.type_path();
    let (owner, choice) = split(&name);
    matches!(choice, "Some" | "None") && owner.is_none_or(|owner| owner.contains("Option"))
}

/// Returns the start value of a type. One with nothing inside has only one value.
#[must_use]
pub fn default_of(kind: &TypeRegistration) -> Option<Box<dyn Reflect>> {
    if let Some(default) = kind.data::<ReflectDefault>() {
        return Some(default.default());
    }
    let info = kind.type_info().as_struct().ok()?;
    let make = kind.data::<ReflectFromReflect>()?;
    (info.field_len() == 0).then(|| make.from_reflect(&DynamicStruct::default()))?
}

/// Makes a value of the type itself from one that only looks like it. Bevy panics when it has to
/// do that later and a field is missing.
fn whole(
    kind: &TypeRegistration,
    made: &dyn PartialReflect,
) -> Result<Box<dyn PartialReflect>, Misfit> {
    let from = kind.data::<ReflectFromReflect>();
    let from = from.ok_or("Bevy cannot make a value of this type")?;
    let made = from.from_reflect(made);
    let made = made.ok_or("a value is missing, and it has no default")?;
    Ok(made.into_partial_reflect())
}

fn check_count(there: usize, takes: usize) -> Result<(), Misfit> {
    if there > takes {
        return Err(format!("it has {there} values, and the type takes {takes}"));
    }
    Ok(())
}

fn misfit(text: &str, kind: &TypeRegistration) -> Misfit {
    let mut short: String = text.chars().take(MOST_SIGNS).collect();
    if short.len() < text.len() {
        short.push_str("...");
    }
    let wanted = kind.type_info().type_path_table().short_path();
    format!("`{short}` does not fit, because this is a `{wanted}`")
}
