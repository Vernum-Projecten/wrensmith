// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Puts `windows.rc` of a crate into its program. The build scripts of the app and of the engine share this.

#[cfg(windows)]
#[path = "number.rs"]
mod number;

#[cfg(windows)]
pub(crate) fn put_in() {
    println!("cargo::rerun-if-changed=windows.rc");
    println!("cargo::rerun-if-changed=../wrensmith/build/version.rc");
    let given = |part| std::env::var(format!("CARGO_PKG_VERSION_{part}")).unwrap_or_default();
    let version = ["MAJOR", "MINOR", "PATCH"].map(|part| given(part).parse().unwrap_or_default());
    let words = given("PRE");
    let Some(number) = number::for_windows(version, &words) else {
        println!("cargo::error=Windows has no number for the version {version:?} {words}");
        return;
    };
    let names = ["MAJOR", "MINOR", "PATCH", "FIRST", "SECOND", "THIRD"];
    let all = names.iter().zip(version.iter().chain(&number));
    let mut all: Vec<_> = all
        .map(|(name, number)| format!("{name}={number}"))
        .collect();
    if let Some((stage, count)) = words.split_once('.') {
        all.extend([format!("STAGE={stage}"), format!("COUNT={count}")]);
    }
    if let Err(error) = embed_resource::compile("windows.rc", all).manifest_required() {
        println!("cargo::error=the version could not be put in the program: {error}");
    }
}

#[cfg(not(windows))]
pub(crate) fn put_in() {}
