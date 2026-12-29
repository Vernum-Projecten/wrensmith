// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io::{self, Read, Write};

/// The most bytes in one message. A path is written as numbers, which takes up to four bytes for
/// one, and up to six for each letter on Windows. So 64 paths of 4,000 bytes fit, or five of the
/// longest that Windows has. [`super::Request`] refuses more when it is made.
pub(super) const LARGEST: u32 = 1024 * 1024;

/// Writes the length in four bytes, and then the message.
pub(super) fn send(stream: &mut impl Write, message: &[u8]) -> io::Result<()> {
    let length = u32::try_from(message.len())
        .ok()
        .filter(|length| *length <= LARGEST)
        .ok_or(io::ErrorKind::FileTooLarge)?;
    let mut whole = length.to_be_bytes().to_vec();
    whole.extend_from_slice(message);
    stream.write_all(&whole)
}

/// Reads one message, and refuses a long one before it takes any memory.
pub(super) fn receive(stream: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut length = [0; 4];
    stream.read_exact(&mut length)?;
    let length = u32::from_be_bytes(length);
    if length > LARGEST {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    let mut message = Vec::new();
    stream.take(length.into()).read_to_end(&mut message)?;
    if u32::try_from(message.len()).is_ok_and(|received| received == length) {
        Ok(message)
    } else {
        Err(io::ErrorKind::UnexpectedEof.into())
    }
}
