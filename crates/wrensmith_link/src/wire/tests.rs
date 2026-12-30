// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io::{Cursor, Read};

use proptest::prelude::{any, prop, prop_assert, prop_assert_eq, proptest};
use serde::{Deserialize, Serialize};

use super::{
    DEEPEST_MESSAGE, Kind, LARGEST_MESSAGE, ReadError, Reader, Rubbish, WriteError, Writer,
    read_body, write_body,
};

#[derive(Debug, Deserialize, PartialEq, Serialize)]
enum Nested {
    End,
    List(Vec<Self>),
}

fn written(kind: Kind, number: u64, body: &impl Serialize) -> Vec<u8> {
    let mut bytes = Vec::new();
    Writer::new(&mut bytes, LARGEST_MESSAGE)
        .write(kind, number, body)
        .expect("it fits");
    bytes
}

/// Reads one message, and returns why that does not work.
fn problem(bytes: &[u8]) -> Option<Rubbish> {
    let read = Reader::new(bytes, 1000).read().map(|_| ());
    match read {
        Err(ReadError::Rubbish(rubbish)) => Some(rubbish),
        Ok(()) | Err(ReadError::Gone(_)) => None,
    }
}

#[test]
fn every_kind_has_a_number_of_its_own() {
    for (byte, kind) in Kind::ALL {
        assert_eq!(kind.byte(), byte);
        assert_eq!(Kind::of(byte), Some(kind));
    }
    assert_eq!(Kind::of(0), None);
}

#[test]
fn a_length_without_a_message_takes_no_memory() {
    /// Fails when somebody asks for more than was announced to be there.
    struct Start(Cursor<[u8; 4]>);
    impl Read for Start {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            assert!(buffer.len() <= 64 * 1024, "asked for {}", buffer.len());
            self.0.read(buffer)
        }
    }
    let length = u32::try_from(LARGEST_MESSAGE).expect("small enough");
    let from = Start(Cursor::new(length.to_be_bytes()));
    let read = Reader::new(from, LARGEST_MESSAGE).read().map(|_| ());
    assert!(matches!(read, Err(ReadError::Gone(_))));
}

#[test]
fn rubbish_is_told_apart() {
    assert_eq!(problem(&[0xff; 4]), Some(Rubbish::TooLong(0xffff_ffff)));
    assert_eq!(
        problem(&1001_u32.to_be_bytes()),
        Some(Rubbish::TooLong(1001))
    );
    assert_eq!(problem(&[0, 0, 0, 0]), Some(Rubbish::TooShort(0)));
    let mut unknown = written(Kind::Ping, 1, &());
    unknown[4] = 99;
    assert_eq!(problem(&unknown), Some(Rubbish::UnknownKind(99)));
}

#[test]
fn a_message_that_is_cut_off_is_a_broken_connection() {
    let whole = written(Kind::Input, 5, &"some text");
    for end in 0..whole.len() {
        let read = Reader::new(&whole[..end], 1000).read().map(|_| ());
        assert!(matches!(read, Err(ReadError::Gone(_))), "after {end} bytes");
    }
}

#[test]
fn a_message_that_does_not_fit_leaves_the_connection_as_it_was() {
    let mut bytes = Vec::new();
    let mut writer = Writer::new(&mut bytes, 100);
    let long = writer.write(Kind::Event, 0, &"x".repeat(200));
    assert!(matches!(long, Err(WriteError::DoesNotFit)));
    let half = writer.write_with(Kind::Event, 0, |buffer| {
        buffer.push(1);
        false
    });
    assert!(matches!(half, Err(WriteError::DoesNotFit)));
    writer.write(Kind::Event, 2, &"short").expect("it fits");
    let mut reader = Reader::new(bytes.as_slice(), 100);
    let frame = reader.read().expect("the short one");
    assert_eq!(
        (frame.number, read_body(frame.body)),
        (2, Some("short".to_owned()))
    );
}

#[test]
fn a_message_can_be_deep_and_not_endless() {
    let deep = |levels: usize| {
        let mut value = Nested::End;
        for _ in 0..levels {
            value = Nested::List(vec![value]);
        }
        let mut bytes = Vec::new();
        write_body(&mut bytes, &value).expect("not too deep to write");
        bytes
    };
    assert!(read_body::<Nested>(&deep(32)).is_some());
    assert!(read_body::<Nested>(&deep(DEEPEST_MESSAGE + 1)).is_none());
    // Without the limit this ends the process, because the stack is full.
    let bomb = [b"\x81\xa4List".as_slice(), b"\x91"]
        .concat()
        .repeat(1_000_000);
    assert!(read_body::<Nested>(&bomb).is_none());
}

#[test]
fn a_body_with_something_behind_it_is_refused() {
    let mut bytes = Vec::new();
    write_body(&mut bytes, &7_u8).expect("a number");
    assert_eq!(read_body::<u8>(&bytes), Some(7));
    for more in [
        7, 0xc0, 0xc1, 0x81, 0x92, 0xa5, 0xc4, 0xcd, 0xd9, 0xdd, 0xdf,
    ] {
        let bytes = [bytes.as_slice(), &[more]].concat();
        assert_eq!(read_body::<u8>(&bytes), None, "{more}");
    }
}

#[test]
fn a_promise_of_many_values_takes_no_memory() {
    // A list, a text and a table that say they have four billion parts.
    for start in [0xdd, 0xdb, 0xdf] {
        let bytes = [start, 0xff, 0xff, 0xff, 0xff, 1];
        assert_eq!(read_body::<Vec<u64>>(&bytes), None);
        assert_eq!(read_body::<String>(&bytes), None);
    }
}

proptest! {
    #[test]
    fn messages_come_back_the_same_and_in_order(
        all in prop::collection::vec((0..12_usize, any::<u64>(), any::<String>()), 0..20),
    ) {
        let mut bytes = Vec::new();
        let mut writer = Writer::new(&mut bytes, LARGEST_MESSAGE);
        for (kind, number, text) in &all {
            writer.write(Kind::ALL[*kind].1, *number, text).expect("it fits");
        }
        let mut reader = Reader::new(bytes.as_slice(), LARGEST_MESSAGE);
        for (kind, number, text) in all {
            let frame = reader.read().expect("a message");
            prop_assert_eq!(frame.kind, Kind::ALL[kind].1);
            prop_assert_eq!(frame.number, number);
            prop_assert_eq!(read_body::<String>(frame.body), Some(text));
        }
        prop_assert!(matches!(reader.read(), Err(ReadError::Gone(_))));
    }

    #[test]
    fn any_bytes_are_a_message_or_an_error(bytes in prop::collection::vec(any::<u8>(), 0..300)) {
        let mut reader = Reader::new(bytes.as_slice(), 200);
        while let Ok(frame) = reader.read() {
            prop_assert!(frame.body.len() <= 200);
        }
    }
}
