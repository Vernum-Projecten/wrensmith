// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::{OsStr, OsString};
use std::io::{self, Read};
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
use std::path::{Path, PathBuf};

/// The version of the form in which an [`Order`] and its answers are written.
///
/// An update can replace the file of an app that runs. That app then gives its orders to the
/// newer one. So version 1 is never changed: another form gets another number, and the app
/// answers [`UNKNOWN`] to a number that it does not know.
pub(super) const VERSION: &str = "1";
/// The version for a program in a terminal. The order has the form of version 1.
///
/// The error output of the new process is the terminal. The program gets it as its input and output
/// too, and as the one terminal of its session, which passes on Ctrl+C.
pub(super) const IN_TERMINAL: &str = "2";

/// The new process is about to become the program. After it comes the number of the error of the
/// system, or nothing when all went well.
pub(super) const READY: u8 = b'R';
/// The app does not know this form. This is the same for every version.
pub(super) const UNKNOWN: u8 = b'V';

/// Says what the new process has to become.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Order {
    /// The number of the app. The program only starts while the app is there.
    pub(super) app: u32,
    pub(super) folder: PathBuf,
    pub(super) program: PathBuf,
    pub(super) arguments: Vec<OsString>,
    pub(super) environment: Vec<(OsString, OsString)>,
}

impl Order {
    /// Writes the order: numbers of four bytes, the low byte first, and each text behind its
    /// length.
    ///
    /// # Errors
    ///
    /// Returns [`io::ErrorKind::InvalidInput`] when a text has a zero in it, which no program
    /// can get, or when there is too much.
    pub(super) fn written(&self) -> io::Result<Vec<u8>> {
        let mut to = Vec::new();
        to.extend(self.app.to_le_bytes());
        text(&mut to, self.folder.as_os_str())?;
        text(&mut to, self.program.as_os_str())?;
        number(&mut to, self.arguments.len())?;
        for argument in &self.arguments {
            text(&mut to, argument)?;
        }
        number(&mut to, self.environment.len())?;
        for (name, value) in &self.environment {
            text(&mut to, name)?;
            text(&mut to, value)?;
        }
        Ok(to)
    }

    pub(super) fn read(mut from: impl Read) -> io::Result<Self> {
        let from = &mut from;
        Ok(Self {
            app: read_number(from)?,
            folder: read_text(from)?.into(),
            program: read_text(from)?.into(),
            arguments: (0..read_number(from)?)
                .map(|_| read_text(from))
                .collect::<io::Result<_>>()?,
            environment: (0..read_number(from)?)
                .map(|_| Ok((read_text(from)?, read_text(from)?)))
                .collect::<io::Result<_>>()?,
        })
    }
}

/// Makes the list of arguments and variables out of what the app has.
pub(super) fn order(app: u32, blueprint: &crate::launch::Blueprint) -> Order {
    Order {
        app,
        folder: Path::to_path_buf(&blueprint.folder),
        program: blueprint.program.clone(),
        arguments: blueprint.arguments.clone(),
        environment: blueprint
            .environment
            .iter()
            .map(|(name, value)| (name.into(), value.into()))
            .collect(),
    }
}

fn number(to: &mut Vec<u8>, number: usize) -> io::Result<()> {
    let number = u32::try_from(number).map_err(|_long| io::ErrorKind::InvalidInput)?;
    to.extend(number.to_le_bytes());
    Ok(())
}

fn text(to: &mut Vec<u8>, text: &OsStr) -> io::Result<()> {
    let text = text.as_bytes();
    if text.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    number(to, text.len())?;
    to.extend(text);
    Ok(())
}

fn read_number(from: &mut impl Read) -> io::Result<u32> {
    let mut number = [0; 4];
    from.read_exact(&mut number)?;
    Ok(u32::from_le_bytes(number))
}

fn read_text(from: &mut impl Read) -> io::Result<OsString> {
    let length = read_number(from)?;
    let mut text = Vec::new();
    // Only what really comes takes memory, also when the length is wrong.
    let read = from.by_ref().take(length.into()).read_to_end(&mut text)?;
    if u32::try_from(read) == Ok(length) {
        Ok(OsString::from_vec(text))
    } else {
        Err(io::ErrorKind::UnexpectedEof.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> Order {
        Order {
            app: 258,
            folder: "/a".into(),
            program: "/b".into(),
            arguments: vec!["c".into(), "".into()],
            environment: vec![("D".into(), "e".into())],
        }
    }

    /// An app that runs while its file is replaced writes this form to the newer one. Do not
    /// change what is expected here. Make a new version beside it.
    #[test]
    fn the_first_version_of_the_form_never_changes() {
        let written = b"\x02\x01\0\0\x02\0\0\0/a\x02\0\0\0/b\
            \x02\0\0\0\x01\0\0\0c\0\0\0\0\x01\0\0\0\x01\0\0\0D\x01\0\0\0e";
        assert_eq!(example().written().expect("an order"), written);
        assert_eq!(Order::read(&written[..]).expect("an order"), example());
        assert_eq!((READY, UNKNOWN), (b'R', b'V'));
        assert_eq!(crate::guard::BECOMES, "--wrensmith-becomes-program");
        #[cfg(target_os = "macos")]
        assert_eq!(
            (super::super::starter::ORDER, super::super::starter::ANSWER),
            (3, 4)
        );
    }

    #[test]
    fn an_order_that_was_cut_off_is_none() {
        let written = example().written().expect("an order");
        for length in 0..written.len() {
            assert!(Order::read(&written[..length]).is_err(), "{length}");
        }
    }

    #[test]
    fn a_zero_in_a_text_is_refused() {
        let mut order = example();
        order.environment.push(("F".into(), "g\0h".into()));
        let error = order.written().expect_err("a refusal");
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    }
}
