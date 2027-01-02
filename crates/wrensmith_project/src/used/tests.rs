// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{MOST, UsedFile};
use crate::folders::{Build, Folders};

#[test]
fn the_last_ones_come_first_and_each_one_once() {
    let around = tempfile::tempdir().unwrap();
    let file = UsedFile::new(&Folders::inside(around.path(), Build::Release));
    assert_eq!(file.read().unwrap(), Vec::<String>::new());
    for name in ["a", "b", "a"] {
        file.add(name).unwrap();
    }
    assert_eq!(file.read().unwrap(), ["a", "b"]);
    for count in 0..MOST {
        file.add(&format!("c{count}")).unwrap();
    }
    let all = file.read().unwrap();
    assert_eq!(all.len(), MOST);
    assert!(!all.contains(&"a".to_owned()), "{all:?}");
}
