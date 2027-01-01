// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Choices that a later version can add to, also with something inside.
//!
//! `#[serde(other)]` takes an unknown name only when nothing stands behind it. Else the whole message could not be
//! read, and with it everything that this version knows.

use std::fmt;
use std::marker::PhantomData;

use serde::de::value::{MapAccessDeserializer, StrDeserializer, StringDeserializer};
use serde::de::{DeserializeSeed, Deserializer, IgnoredAny, MapAccess, Visitor};

/// A choice of which a later version can have more.
pub(super) trait Grows: Sized {
    /// The names on the wire that this version knows.
    const NAMES: &'static [&'static str];

    /// What stands for one of a later version.
    fn unknown() -> Self;

    /// Reads one that this version knows.
    fn known<'de, D: Deserializer<'de>>(from: D) -> Result<Self, D::Error>;
}

/// Makes an enum one that grows. It needs `#[serde(remote = "Self")]` and its names in snake case.
macro_rules! grows {
    ($kind:ty, $unknown:expr, [$($name:literal),* $(,)?]) => {
        impl $crate::message::later::Grows for $kind {
            const NAMES: &'static [&'static str] = &[$($name),*];

            fn unknown() -> Self {
                $unknown
            }

            fn known<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
                // The one that `remote` made.
                <$kind>::deserialize(from)
            }
        }

        impl<'de> serde::Deserialize<'de> for $kind {
            fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
                $crate::message::later::read(from)
            }
        }

        impl serde::Serialize for $kind {
            fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
                <$kind>::serialize(self, to)
            }
        }
    };
}
pub(super) use grows;

pub(super) fn read<'de, T: Grows, D: Deserializer<'de>>(from: D) -> Result<T, D::Error> {
    from.deserialize_any(Choice(PhantomData))
}

struct Choice<T>(PhantomData<T>);

impl<'de, T: Grows> Visitor<'de> for Choice<T> {
    type Value = T;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the name of a choice, or a map with one")
    }

    fn visit_str<E: serde::de::Error>(self, name: &str) -> Result<T, E> {
        if T::NAMES.contains(&name) {
            T::known(StrDeserializer::new(name))
        } else {
            Ok(T::unknown())
        }
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<T, A::Error> {
        let Some(name) = map.next_key::<String>()? else {
            return Err(serde::de::Error::custom("a choice without a name"));
        };
        if T::NAMES.contains(&&*name) {
            return T::known(MapAccessDeserializer::new(WithName {
                name: Some(name),
                map,
            }));
        }
        map.next_value::<IgnoredAny>()?;
        Ok(T::unknown())
    }
}

/// A map whose first name was read already.
struct WithName<A> {
    name: Option<String>,
    map: A,
}

impl<'de, A: MapAccess<'de>> MapAccess<'de> for WithName<A> {
    type Error = A::Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, A::Error> {
        match self.name.take() {
            Some(name) => seed.deserialize(StringDeserializer::new(name)).map(Some),
            None => self.map.next_key_seed(seed),
        }
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, A::Error> {
        self.map.next_value_seed(seed)
    }
}
