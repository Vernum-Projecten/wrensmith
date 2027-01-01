// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Puts `windows.rc` of a crate into its program. The build scripts of the app and of the engine share this.

#[cfg(windows)]
pub(crate) fn put_in() {
    println!("cargo::rerun-if-changed=windows.rc");
    println!("cargo::rerun-if-changed=../wrensmith/build/version.rc");
    let numbers = ["MAJOR", "MINOR", "PATCH"].map(|part| {
        let number = std::env::var(format!("CARGO_PKG_VERSION_{part}")).unwrap_or_default();
        format!("{part}={number}")
    });
    if let Err(error) = embed_resource::compile("windows.rc", numbers).manifest_required() {
        println!("cargo::error=the version could not be put in the program: {error}");
    }
}

#[cfg(not(windows))]
pub(crate) fn put_in() {}
