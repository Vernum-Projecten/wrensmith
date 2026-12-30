// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::task::{Poll, Waker};
use std::time::{Duration, Instant};

use bevy::asset::io::{Reader, VecReader};
use bevy::tasks::block_on;
use bevy::tasks::futures_lite::AsyncReadExt as _;
use wrensmith_link::message::PathInProject;

use super::{
    Beyond, Content, FILE_THREADS, LARGE, Loading, NO_ROOM, NOT_DRAWN, ON_THE_CARD, SILENT_DISK,
    SLOW, SLOWEST, STUCK, STUCK_WITH_OTHERS, Signal, Underway,
};

fn scene(name: &str) -> PathInProject {
    name.to_owned().try_into().expect("a path")
}

/// Shows a scene that waits for a file, or for none.
fn show(loading: &Loading, name: &str, waits: bool) {
    loading.show(Some(scene(name)), &BTreeSet::new());
    loading.ask_whether_it_waits(Arc::new(move || waits));
}

/// Files that their reader has, each of this size.
fn unpack(loading: &Loading, count: usize, size: u64) -> Vec<Underway> {
    let files = (0..count).map(|file| {
        let file = loading.begins(file.to_string());
        assert!(file.unpacks(size, BTreeSet::new()));
        file
    });
    files.collect()
}

/// Asks once, as Bevy does each time that the file is woken.
fn ask(file: &Underway, size: u64) -> Poll<Result<(), Beyond>> {
    let mut now = file.loading.now();
    now.ask_for_room(file.number, size, Waker::noop())
}

fn look(loading: &Loading, room: u64) {
    loading.look_begins();
    loading.look_ends(room);
}

#[test]
fn a_slow_file_is_told_once() {
    let loading = Loading::default();
    show(&loading, "a.bsn", true);
    let _slow = loading.begins("slow".to_owned());
    drop(loading.begins("quick".to_owned()));
    let start = Instant::now();
    let told = |at, takes| {
        let mut told = Vec::new();
        loading.tell_slow(at, |name| {
            told.push(name.to_owned());
            takes
        });
        told
    };
    assert_eq!(told(start, true).len(), 0);
    let late = start + SLOW;
    assert_eq!(told(late, false), ["slow"]);
    assert_eq!(told(late, true), ["slow"], "the app did not take it before");
    assert_eq!(told(late, true).len(), 0);
    let much_later = late + SILENT_DISK;
    assert_eq!(loading.find_stuck(much_later), None, "it is wanted");
}

#[test]
fn old_files_do_not_keep_a_new_scene_waiting() {
    let loading = Loading::default();
    show(&loading, "a.bsn", true);
    let mut old = unpack(&loading, FILE_THREADS, 0);
    loading.show(None, &BTreeSet::new());
    let much_later = Instant::now() + Duration::from_secs(3600);
    assert_eq!(loading.find_stuck(much_later), None, "nothing waits");
    show(&loading, "b.bsn", false);
    assert_eq!(loading.find_stuck(much_later), None, "it needs no file");
    show(&loading, "b.bsn", true);
    assert_eq!(
        loading.find_stuck(Instant::now()),
        None,
        "they may still end"
    );
    let at = Instant::now() + STUCK;
    let stuck = loading.find_stuck(at).expect("they are stuck");
    assert_eq!((stuck.scene, stuck.files.len()), (Some(scene("a.bsn")), 4));
    assert_eq!(loading.hungry().0, Some(scene("a.bsn")));
    assert_eq!(loading.shown(), Some(scene("b.bsn")));
    old.pop();
    assert_eq!(loading.find_stuck(much_later), None, "a thread is free");
    old.extend(unpack(&loading, 1, 0));
    assert_eq!(loading.hungry().0, Some(scene("b.bsn")));
    assert_eq!(loading.find_stuck(at), None, "this one may be new");
    let later = Instant::now() + STUCK_WITH_OTHERS;
    assert!(loading.find_stuck(later).is_some());
    old.clear();
    assert_eq!(loading.find_stuck(much_later), None);
    assert_eq!(loading.hungry(), (Some(scene("b.bsn")), Vec::new()));
    loading.read_scene(&scene("c.bsn"), || {
        assert_eq!(loading.hungry().0, Some(scene("c.bsn")));
    });
}

#[test]
fn large_files_and_slow_disks_get_their_time() {
    let loading = Loading::default();
    show(&loading, "a.bsn", true);
    let mut old = unpack(&loading, FILE_THREADS - 1, 0);
    old.extend(unpack(&loading, 1, 100 * SLOWEST));
    show(&loading, "b.bsn", true);
    let start = Instant::now();
    let after = |seconds| loading.find_stuck(start + Duration::from_secs(seconds));
    assert_eq!(after(100), None, "one of them is large");
    assert!(after(107).is_some());
    let last = old.last().expect("the large one");
    last.moves();
    assert_eq!(after(55), None, "the disk just gave a part");
    assert!(after(65).is_some(), "the disk gives nothing any more");
}

#[test]
fn a_file_of_both_scenes_is_not_old() {
    let loading = Loading::default();
    show(&loading, "a.bsn", true);
    let _files = unpack(&loading, FILE_THREADS, 0);
    let names = (0..FILE_THREADS).map(|file| file.to_string()).collect();
    loading.show(Some(scene("b.bsn")), &names);
    loading.ask_whether_it_waits(Arc::new(|| true));
    let much_later = Instant::now() + Duration::from_secs(3600);
    assert_eq!(loading.find_stuck(much_later), None);
    assert_eq!(loading.hungry().0, Some(scene("b.bsn")));
}

/// Bevy keeps the model, so it would never ask for the pictures again.
#[test]
fn the_pictures_of_a_shared_model_belong_to_both_scenes() {
    let loading = Loading::default();
    let scene_with = |name: &str, model: &str| {
        loading.show(None, &BTreeSet::new());
        loading.show(Some(scene(name)), &BTreeSet::from([model.to_owned()]));
    };
    scene_with("a.bsn", "town.gltf");
    look(&loading, 100);
    let model = loading.begins("town.gltf".to_owned());
    model.names(BTreeSet::from(["wall.png".to_owned()]));
    drop(model);
    let picture = loading.begins("wall.png".to_owned());
    assert!(ask(&picture, 200).is_pending());
    scene_with("b.bsn", "town.gltf");
    assert!(ask(&picture, 200).is_pending(), "it is wanted");
    look(&loading, 200);
    assert_eq!(ask(&picture, 200), Poll::Ready(Ok(())));
    let picture = loading.begins("wall.png".to_owned());
    assert!(ask(&picture, 300).is_pending());
    scene_with("c.bsn", "other.gltf");
    assert_eq!(ask(&picture, 300), Poll::Ready(Err(Beyond::NotWanted)));
}

#[test]
fn a_reader_gets_the_bytes_without_a_copy() {
    let loading = Loading::default();
    let content = |bytes: &[u8]| {
        let underway = loading.begins("a".to_owned());
        Content::new(VecReader::new(bytes.to_vec()), underway)
    };
    let mut bytes = Vec::new();
    let mut whole = content(b"abc");
    let place = whole.bytes.bytes.as_ptr();
    assert_eq!(
        block_on(Reader::read_to_end(&mut whole, &mut bytes)).ok(),
        Some(3)
    );
    assert_eq!((&*bytes, bytes.as_ptr()), (&b"abc"[..], place));
    assert_eq!(
        block_on(Reader::read_to_end(&mut whole, &mut bytes)).ok(),
        Some(0)
    );
    let (mut first, mut rest) = ([0; 1], Vec::new());
    let mut parts = content(b"abc");
    assert_eq!(block_on(parts.read(&mut first)).ok(), Some(1));
    assert_eq!(
        block_on(Reader::read_to_end(&mut parts, &mut rest)).ok(),
        Some(2)
    );
    assert_eq!((&first, &*rest), (b"a", &b"bc"[..]));
}

#[test]
fn files_wait_for_each_other_when_there_is_little_memory() {
    let loading = Loading::default();
    show(&loading, "a.bsn", true);
    look(&loading, 100);
    let first = loading.begins("first".to_owned());
    assert_eq!(ask(&first, 10), Poll::Ready(Ok(())));
    assert!(first.unpacks(70, BTreeSet::from(["data".to_owned()])));
    let second = loading.begins("second".to_owned());
    assert_eq!(ask(&second, 10), Poll::Ready(Ok(())));
    assert!(!second.unpacks(70, BTreeSet::new()));
    assert!(ask(&second, 70).is_pending());
    let small = loading.begins("small".to_owned());
    assert_eq!(ask(&small, 30), Poll::Ready(Ok(())), "it still fits");
    let data = loading.begins("data".to_owned());
    let counted = "the first file waits for it, and counted it";
    assert_eq!(ask(&data, 60), Poll::Ready(Ok(())), "{counted}");
    assert!(data.unpacks(60, BTreeSet::new()), "{counted}");
    drop((first, data));
    look(&loading, 100);
    let counted = "it is on its way to the graphics card";
    assert!(ask(&second, 70).is_pending(), "{counted}");
    (0..ON_THE_CARD).for_each(|_| loading.drew());
    assert!(ask(&second, 70).is_pending(), "nobody looked since");
    loading.look_begins();
    drop(small);
    loading.look_ends(100);
    assert!(ask(&second, 80).is_pending(), "the look can lack the small");
    assert_eq!(ask(&second, 70), Poll::Ready(Ok(())));
    assert!(second.unpacks(70, BTreeSet::new()));
}

#[test]
fn large_files_are_read_one_after_the_other() {
    let loading = Loading::default();
    show(&loading, "a.bsn", true);
    let (first, second) = (loading.begins("1".into()), loading.begins("2".into()));
    assert_eq!(ask(&first, 2 * LARGE), Poll::Ready(Ok(())));
    assert!(ask(&second, 2 * LARGE).is_pending());
    let small = loading.begins("small".into());
    assert_eq!(ask(&small, LARGE), Poll::Ready(Ok(())));
    assert!(first.unpacks(4 * LARGE, BTreeSet::new()));
    assert_eq!(ask(&second, 2 * LARGE), Poll::Ready(Ok(())));
}

#[test]
fn a_file_that_never_fits_is_refused() {
    let loading = Loading::default();
    show(&loading, "a.bsn", true);
    look(&loading, 100);
    let other = loading.begins("other".to_owned());
    assert_eq!(ask(&other, 10), Poll::Ready(Ok(())));
    let large = loading.begins("large".to_owned());
    assert!(ask(&large, 200).is_pending());
    std::thread::sleep(NO_ROOM);
    assert!(ask(&large, 200).is_pending(), "the other may free some");
    drop(other);
    assert!(ask(&large, 200).is_pending());
    std::thread::sleep(NOT_DRAWN);
    look(&loading, 100);
    assert!(ask(&large, 200).is_pending());
    std::thread::sleep(NO_ROOM);
    let refused = Poll::Ready(Err(Beyond::Memory { needs: 200 }));
    assert_eq!(ask(&large, 200), refused);
}

#[test]
fn an_old_file_that_keeps_the_memory_is_found() {
    let loading = Loading::default();
    show(&loading, "a.bsn", true);
    let _old = unpack(&loading, 1, 0);
    show(&loading, "b.bsn", true);
    look(&loading, 100);
    let at = Instant::now() + STUCK_WITH_OTHERS;
    assert_eq!(loading.find_stuck(at), None, "three threads are free");
    let new = loading.begins("new".to_owned());
    assert!(ask(&new, 200).is_pending());
    assert!(loading.find_stuck(at).is_some());
}

#[test]
fn a_file_stops_waiting_when_its_scene_is_gone() {
    let loading = Loading::default();
    show(&loading, "a.bsn", true);
    look(&loading, 100);
    let (first, second) = (loading.begins("1".into()), loading.begins("2".into()));
    assert!(ask(&first, 200).is_pending());
    assert!(ask(&second, 200).is_pending());
    loading.show(None, &BTreeSet::new());
    assert!(ask(&first, 200).is_pending(), "the next scene can name it");
    loading.show(Some(scene("b.bsn")), &BTreeSet::from(["1".into()]));
    assert!(ask(&first, 200).is_pending());
    assert_eq!(ask(&second, 200), Poll::Ready(Err(Beyond::NotWanted)));
}

#[test]
fn the_watch_looks_when_a_file_begins() {
    let loading = Loading::default();
    let (signals, watched) = channel();
    loading.tell_watch(signals);
    assert!(!loading.is_reading());
    let first = loading.begins("first".to_owned());
    let second = loading.begins("second".to_owned());
    assert!(loading.is_reading());
    drop((first, second));
    let heard: Vec<Signal> = watched.try_iter().collect();
    assert_eq!(heard, [Signal::Look]);
}
