// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Windows gets a number for each version that puts them in the right order.

#[path = "../../build/number.rs"]
mod script;

use script::for_windows;
use wrensmith_update::Version;

fn number(version: &str) -> Option<[u32; 3]> {
    let version: Version = version.parse().ok()?;
    let numbers = [version.major, version.minor, version.patch].map(u32::try_from);
    let [major, minor, patch] = numbers.map(Result::ok);
    for_windows([major?, minor?, patch?], version.pre.as_str())
}

#[test]
fn every_version_comes_after_the_one_before_it() {
    let all = [
        ("0.0.1", [0, 0, 1]),
        ("0.0.2", [0, 0, 2]),
        ("0.1.0", [0, 1, 0]),
        ("0.2.0-rc.1", [0, 1, 60_001]),
        ("0.2.0", [0, 2, 0]),
        ("0.2.1", [0, 2, 1]),
        ("0.3.0-alpha.1", [0, 2, 50_001]),
        ("0.3.0-alpha.999", [0, 2, 50_999]),
        ("0.3.0-beta.1", [0, 2, 55_001]),
        ("0.3.0-beta.2", [0, 2, 55_002]),
        ("0.3.0-beta.10", [0, 2, 55_010]),
        ("0.3.0-rc.1", [0, 2, 60_001]),
        ("0.3.0", [0, 3, 0]),
        ("0.3.1", [0, 3, 1]),
        ("1.0.0-rc.1", [0, 255, 60_001]),
        ("1.0.0", [1, 0, 0]),
    ];
    for (version, expected) in all {
        assert_eq!(number(version), Some(expected), "{version}");
        let [major, minor, patch] = expected;
        assert!(major < 256 && minor < 256 && patch < 65_536, "{version}");
    }
    assert!(all.is_sorted_by_key(|(_, number)| *number));
    assert!(all.is_sorted_by_key(|(version, _)| version.parse::<Version>().ok()));
}

#[test]
fn a_version_that_we_never_make_has_no_number() {
    for version in [
        "0.3.1-beta.1",
        "0.3.0-beta",
        "0.3.0-beta.0",
        "0.3.0-beta.1000",
        "0.3.0-beta.1.2",
        "0.3.0-preview.1",
        "0.0.0-rc.1",
    ] {
        assert_eq!(number(version), None, "{version}");
    }
}
