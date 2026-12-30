// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use wrensmith_project::Foreign;

use super::messages::{BuildMessage, Weight};

/// Why Cargo could not build a game.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Failure {
    /// The code has mistakes. The messages say which.
    Code,
    /// A crate has to be downloaded, and the server does not answer.
    NoNetwork,
    /// The disk is full, or the user has used all that they may.
    DiskFull,
    /// The project has several programs, and does not say which one is the game.
    SeveralPrograms,
    /// Cargo may not write in the folder of the project.
    ReadOnly,
    /// The project asks for a toolchain that is not installed, such as `1.95.0`.
    ///
    /// The app installs nothing. `rustup toolchain install` in the folder of the project does.
    ToolchainMissing(Foreign<String>),
    /// The linker is missing. Show the check of the computer.
    LinkerMissing,
    /// The linker could not put the program together. The message has its words.
    Linking,
    /// A library of the system is missing, by the name that `pkg-config` has for it.
    LibraryMissing(Foreign<String>),
    /// Something else. The details of the build have the words of Cargo.
    Other,
}

/// Finds out why a build failed, from the words of Cargo and the messages without a place.
///
/// A project can write any of these words, for example in a build script. The answer decides
/// what the app advises, and nothing more.
pub(crate) fn find(words: &str, general: &[String], has_errors: bool) -> Failure {
    let lines = words
        .lines()
        .chain(general.iter().flat_map(|message| message.lines()));
    let has = |test: &dyn Fn(&str) -> bool| lines.clone().any(test);
    if has(&is_disk_full) {
        return Failure::DiskFull;
    }
    // NOTE: Cargo 1.101 `src/ops/cargo_run.rs`.
    if has(&|line| line.contains("`cargo run` could not determine which binary to run")) {
        return Failure::SeveralPrograms;
    }
    if is_read_only(lines.clone()) {
        return Failure::ReadOnly;
    }
    if let Some(name) = lines.clone().find_map(missing_toolchain) {
        return Failure::ToolchainMissing(name.into());
    }
    if has(&is_no_network) {
        return Failure::NoNetwork;
    }
    if has(&is_linker_missing) {
        return Failure::LinkerMissing;
    }
    if let Some(name) = lines.clone().find_map(missing_library) {
        return Failure::LibraryMissing(name.into());
    }
    if lines.clone().any(|line| linker_ended(line).is_some()) {
        return Failure::Linking;
    }
    if has_errors {
        Failure::Code
    } else {
        Failure::Other
    }
}

/// Keeps the text of an error that belongs to no place in the code, such as a full disk.
pub(super) fn general(message: &BuildMessage) -> Option<String> {
    (message.weight == Weight::Error && message.place.is_none()).then(|| {
        let whole = if message.whole.raw().is_empty() {
            &message.message
        } else {
            &message.whole
        };
        whole.raw().chars().take(4_000).collect()
    })
}

fn is_disk_full(line: &str) -> bool {
    // The numbers stay the same in every language of the system.
    let numbers: &[&str] = if cfg!(windows) {
        &["(os error 112)", "(os error 39)"]
    } else if cfg!(target_os = "macos") {
        &["(os error 28)", "(os error 69)", "errno=28"]
    } else {
        &["(os error 28)", "(os error 122)"]
    };
    numbers.iter().any(|number| line.contains(number))
        || line.contains("No space left on device")
        || line.contains("LNK1180")
}

/// Knows the errors of Cargo and the compiler about a file that they may not write.
///
/// The number can stand some lines below, under "Caused by". A build script can lack rights for
/// reasons of its own, so its words do not count.
fn is_read_only<'a>(lines: impl Iterator<Item = &'a str>) -> bool {
    let numbers: &[&str] = if cfg!(windows) {
        &["(os error 5)", "(os error 19)"]
    } else {
        &["(os error 1)", "(os error 13)", "(os error 30)"]
    };
    let writes = [
        "failed to write",
        "failed to open",
        "failed to create",
        "failed to remove",
        "couldn't create",
        "could not write",
    ];
    let mut is_about_writing = false;
    for line in lines {
        let has_number = numbers.iter().any(|number| line.contains(number));
        if let Some(error) = line.strip_prefix("error: ") {
            is_about_writing = has_number || writes.iter().any(|words| error.contains(words));
        }
        if is_about_writing && has_number {
            return true;
        }
    }
    false
}

fn missing_toolchain(line: &str) -> Option<String> {
    // NOTE: rustup 1.29 `src/errors.rs`: "toolchain '{name}' is not installed".
    let (_, rest) = line.split_once("error: toolchain '")?;
    let (name, rest) = rest.split_once('\'')?;
    rest.contains("is not installed").then(|| name.to_owned())
}

/// Knows the numbers that curl has for a connection that fails, and the words of the two others
/// that Cargo can fetch with, libgit2 and Git.
///
/// <https://curl.se/libcurl/c/libcurl-errors.html>
fn is_no_network(line: &str) -> bool {
    let line = line.trim();
    let number = line
        .strip_prefix('[')
        .and_then(|rest| rest.split_once("] "))
        .and_then(|(number, _)| number.parse::<u32>().ok());
    matches!(number, Some(5 | 6 | 7 | 28 | 35 | 52 | 55 | 56 | 92))
        || line.starts_with("failed to resolve address for ")
        || line.starts_with("network failure seems to have happened")
        || line.contains("Could not resolve host")
}

fn is_linker_missing(line: &str) -> bool {
    (line.contains("linker `") && line.contains("` not found"))
        || line.contains("invalid active developer path")
        || linker_ended(line).is_some_and(|(linker, status)| {
            // The `link.exe` of Git is another program. Numbers of Microsoft have four digits.
            // https://learn.microsoft.com/en-us/cpp/error-messages/tool-errors/linker-tools-errors-and-warnings
            let code = status.strip_prefix("exit code: ");
            let code = code.and_then(|code| code.trim().parse::<u32>().ok());
            linker == "link.exe" && code.is_some_and(|code| !(1000..=9999).contains(&code))
        })
}

/// Reads which linker failed, and how it ended.
fn linker_ended(line: &str) -> Option<(&str, &str)> {
    // NOTE: rustc 1.101 `rustc_codegen_ssa/src/diagnostics.rs` writes this in `LinkingFailed`.
    let (_, rest) = line.split_once("linking with `")?;
    rest.split_once("` failed: ")
}

fn missing_library(line: &str) -> Option<String> {
    // NOTE: the crate `pkg-config` 0.3 writes the first, and the program itself the second.
    let name = if let Some((_, rest)) = line.split_once("The system library `") {
        rest.split_once("` required by crate ")?.0
    } else {
        let (_, rest) = line.split_once("Package ")?;
        rest.split_once(" was not found in the pkg-config search path")?
            .0
    };
    Some(name.trim_matches(['\'', '"']).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_of_each_tool_lead_to_the_right_advice() {
        let full = if cfg!(windows) {
            "error: failed to write `C:\\game\\target\\x`: Es steht nicht genug Speicherplatz zur Verfügung. (os error 112)"
        } else {
            "error: failed to write /game/target/x: No space left on device (os error 28)"
        };
        for (words, failure) in [
            (full, Failure::DiskFull),
            (
                if cfg!(windows) {
                    "error: failed to create directory `C:\\game\\target\\debug`\n\nCaused by:\n  Access is denied. (os error 5)"
                } else {
                    "error: failed to create directory `/game/target/debug`\n\nCaused by:\n  Permission denied (os error 13)"
                },
                Failure::ReadOnly,
            ),
            (
                "error: failed to run custom build command\n  thread 'main' panicked at build.rs: Permission denied (os error 13) (os error 5)",
                Failure::Other,
            ),
            (
                "Caused by:\n  [6] Could not resolve hostname (Could not resolve host: index.crates.io)",
                Failure::NoNetwork,
            ),
            (
                "  [28] Timeout was reached (Connection timed out)",
                Failure::NoNetwork,
            ),
            (
                "error: toolchain '1.80.0-aarch64-apple-darwin' is not installed\nhelp: run",
                Failure::ToolchainMissing("1.80.0-aarch64-apple-darwin".into()),
            ),
            ("error: linker `link.exe` not found", Failure::LinkerMissing),
            (
                "error: linking with `link.exe` failed: exit code: 1\nlink: extra operand",
                Failure::LinkerMissing,
            ),
            (
                "error: linking with `link.exe` failed: exit code: 1104",
                Failure::Linking,
            ),
            (
                "error: linking with `cc` failed: exit status: 1",
                Failure::Linking,
            ),
            (
                "The system library `alsa` required by crate `alsa-sys` was not found.",
                Failure::LibraryMissing("alsa".into()),
            ),
            (
                "Package libudev was not found in the pkg-config search path.",
                Failure::LibraryMissing("libudev".into()),
            ),
            (
                "error: no matching package named `bevvy` found",
                Failure::Other,
            ),
            ("  [404] not a number of curl", Failure::Other),
        ] {
            assert_eq!(find(words, &[], false), failure, "{words}");
            // The compiler can say it too.
            assert_eq!(find("", &[words.to_owned()], false), failure, "{words}");
        }
        assert_eq!(find("error: could not compile", &[], true), Failure::Code);
    }
}
