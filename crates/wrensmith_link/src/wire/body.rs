// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::{fmt, io};

use rmp_serde::{Deserializer, decode};
use serde::de::{DeserializeOwned, Visitor};
use serde::{Deserializer as _, Serialize};

use super::DEEPEST_MESSAGE;

/// Adds the body to a message, with names, so that another version can read it.
pub(crate) fn write_body(
    to: &mut Vec<u8>,
    body: &impl Serialize,
) -> Result<(), rmp_serde::encode::Error> {
    let mut writer = rmp_serde::Serializer::new(to).with_struct_map();
    body.serialize(&mut writer)
}

/// Reads a body, and finds nothing when it is not exactly one.
///
/// The reason would repeat parts of a message that we do not trust.
pub(crate) fn read_body<T: DeserializeOwned>(bytes: &[u8]) -> Option<T> {
    let mut reader = Deserializer::from_read_ref(bytes);
    reader.set_max_depth(DEEPEST_MESSAGE);
    // NOTE: our own design; the caller refuses the message, which is all it can do.
    let body = T::deserialize(&mut reader).ok()?;
    let rest = reader.deserialize_any(End);
    let at_the_end = matches!(
        rest,
        Err(decode::Error::InvalidMarkerRead(error))
            if error.kind() == io::ErrorKind::UnexpectedEof
    );
    at_the_end.then_some(body)
}

/// Takes no value at all, so a look for the next one only fails with the end of the bytes when
/// they really end there. The reader has no other way to say where it is.
struct End;

impl Visitor<'_> for End {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("nothing more")
    }
}
