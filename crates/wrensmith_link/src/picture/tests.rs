// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io::{Cursor, Read};
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

use proptest::prelude::{any, prop_assert_eq, proptest};

use super::header::{HEADER, Header, row_bytes, rows};
use super::{Drawing, DrawingError, Numbered, Picture, PixelFormat, receive, send};
use crate::message::{InputNumber, PixelSize};
use crate::queue::{Next, Queue};
use crate::wire::{ReadError, Rubbish};

const FORMAT: PixelFormat = PixelFormat::Bgra8Srgb;

fn size(width: u32, height: u32) -> PixelSize {
    PixelSize::new(width, height).expect("a size")
}

/// Makes a picture whose bytes are all different, with `space` bytes after each row.
fn drawing(size: PixelSize, space: usize, input: u64) -> (Drawing, Vec<u8>) {
    let row = row_bytes(size);
    let tight: Vec<u8> = (0..row * rows(size))
        .map(|at| u8::try_from(at % 251).expect("less than 251"))
        .collect();
    let mut padded = Vec::new();
    for line in tight.chunks(row) {
        padded.extend_from_slice(line);
        padded.resize(padded.len() + space, 0xee);
    }
    let drawing = Drawing::new(size, FORMAT, row + space, padded, InputNumber(input));
    (drawing.expect("it fits"), tight)
}

/// Sends pictures over bytes in memory, and returns the ones that arrive.
fn over(pictures: Vec<Drawing>) -> Vec<Picture> {
    let mut arrived = Vec::new();
    for (number, drawing) in (1..).zip(pictures) {
        let (waiting, newest) = (Queue::new(1), Queue::new(1));
        assert!(waiting.put(Numbered { number, drawing }).is_ok());
        waiting.close();
        let mut bytes = Vec::new();
        send(&mut bytes, &waiting).expect("a list takes everything");
        assert!(matches!(
            receive(bytes.as_slice(), &newest, |_| {}),
            ReadError::Gone(_)
        ));
        if let Next::Item(picture) = newest.take() {
            arrived.push(picture);
        }
    }
    arrived
}

#[test]
fn a_picture_arrives_without_the_space_between_its_rows() {
    // The second one is larger than what is packed at once.
    for (size, space) in [(size(3, 5), 0), (size(700, 900), 56), (size(700, 900), 0)] {
        let (drawing, tight) = drawing(size, space, 7);
        let [picture] = &over(vec![drawing])[..] else {
            panic!("one picture");
        };
        assert_eq!((picture.number(), picture.input()), (1, InputNumber(7)));
        assert_eq!((picture.size(), picture.format()), (size, FORMAT));
        assert_eq!(picture.pixels(), tight);
    }
}

#[test]
fn a_picture_whose_pixels_do_not_fit_is_refused() {
    let size = size(2, 3);
    let make =
        |step, bytes| Drawing::new(size, FORMAT, step, vec![0; bytes], InputNumber(0)).map(|_| ());
    assert_eq!(make(8, 24), Ok(()));
    // Nothing has to come after the last row.
    assert_eq!(make(12, 32), Ok(()));
    for (step, bytes) in [(8, 23), (12, 31), (4, 24), (9, 100), (usize::MAX - 3, 100)] {
        assert_eq!(make(step, bytes), Err(DrawingError), "{step} {bytes}");
    }
}

#[test]
fn only_the_newest_picture_waits_for_a_slow_app() {
    /// Takes the first bytes, and then waits until it may go on.
    struct Slow<'a>(std::sync::mpsc::Receiver<()>, &'a mut Vec<u8>);
    impl std::io::Write for Slow<'_> {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if self.1.is_empty() {
                self.0
                    .recv_timeout(Duration::from_secs(30))
                    .map_err(std::io::Error::other)?;
            }
            self.1.extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let waiting = Queue::new(1);
    let show = |number| {
        let (drawing, _) = drawing(size(2, 2), 0, number);
        waiting
            .put_newest(Numbered { number, drawing })
            .map(|old| old.number)
    };
    let (go, may_go) = channel();
    let mut bytes = Vec::new();
    thread::scope(|scope| {
        let sender = scope.spawn(|| send(Slow(may_go, &mut bytes), &waiting));
        assert_eq!(show(1), None);
        // The sender has the first one in its hands when a new one replaces nothing.
        while show(2).is_some() {
            thread::yield_now();
        }
        assert_eq!(show(3), Some(2));
        assert_eq!(show(4), Some(3));
        waiting.close();
        go.send(()).expect("the sender waits");
        sender.join().expect("no panic").expect("it was written");
    });
    let one = HEADER + 16;
    assert_eq!(bytes.len(), 2 * one, "one was on its way, and one waited");
    let header = bytes[one..one + HEADER].try_into().expect("a header");
    assert_eq!(Header::read(&header).map(|header| header.number), Ok(4));
}

#[test]
fn a_view_that_changes_needs_no_agreement() {
    let sizes = [size(4, 4), size(9, 2), size(1, 1), size(5, 5)];
    let mut bytes = Vec::new();
    let mut expected = Vec::new();
    for size in sizes {
        let waiting = Queue::new(1);
        let (drawing, tight) = drawing(size, 0, 0);
        assert!(waiting.put(Numbered { number: 1, drawing }).is_ok());
        waiting.close();
        send(&mut bytes, &waiting).expect("a list takes everything");
        expected = tight;
    }
    let newest = Queue::new(1);
    assert!(matches!(
        receive(bytes.as_slice(), &newest, |_| {}),
        ReadError::Gone(_)
    ));
    let Next::Item(last) = newest.take() else {
        panic!("a picture");
    };
    assert_eq!(
        (last.size(), last.pixels()),
        (sizes[3], expected.as_slice())
    );
}

#[test]
fn a_picture_that_lies_about_itself_is_rubbish() {
    let good = Header {
        format: FORMAT,
        size: size(2, 2),
        number: 1,
        input: InputNumber(1),
    }
    .write();
    assert!(Header::read(&good).is_ok());
    // The mark at the start, the format, the width and the height.
    for (at, byte) in [(0, b'X'), (7, 2), (8, 0xff), (11, 0), (12, 0xff), (15, 0)] {
        let mut bad = good;
        bad[at] = byte;
        let ended = receive(bad.as_slice(), &Queue::new(1), |_| {});
        assert!(
            matches!(ended, ReadError::Rubbish(Rubbish::NoPicture)),
            "{at}"
        );
    }
}

#[test]
fn a_picture_that_is_cut_off_never_shows() {
    let header = Header {
        format: FORMAT,
        size: size(8192, 8192),
        number: 1,
        input: InputNumber(1),
    };
    let newest = Queue::new(1);
    let from = Cursor::new(header.write()).chain(&[1_u8; 100][..]);
    assert!(matches!(receive(from, &newest, |_| {}), ReadError::Gone(_)));
    assert_eq!(newest.take(), Next::Nothing);
}

/// Every version has to find these in the same places.
#[test]
fn a_header_is_written_as_it_always_was() {
    let header = Header {
        format: FORMAT,
        size: size(3200, 2000),
        number: 258,
        input: InputNumber(3),
    };
    let expected = b"WPIC\0\0\0\x01\0\0\x0c\x80\0\0\x07\xd0\0\0\0\0\0\0\x01\x02\0\0\0\0\0\0\0\x03";
    assert_eq!(&header.write(), expected);
}

proptest! {
    #[test]
    fn a_header_comes_back_the_same(
        width in 1..=8192_u32, height in 1..=8192_u32, number: u64, input: u64,
    ) {
        let header = Header {
            format: FORMAT,
            size: size(width, height),
            number,
            input: InputNumber(input),
        };
        prop_assert_eq!(Header::read(&header.write()), Ok(header));
    }

    #[test]
    fn any_bytes_are_a_picture_or_an_error(bytes in any::<Vec<u8>>()) {
        drop(receive(bytes.as_slice(), &Queue::new(1), |_| {}));
    }
}
