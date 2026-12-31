// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::PathBuf;

use cargo_metadata::diagnostic::{Diagnostic, DiagnosticLevel};
use cargo_metadata::{Message, TargetKind};
use wrensmith_project::Foreign;

/// A mistake or a warning of the compiler. All texts come from the project.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BuildMessage {
    /// How bad it is.
    pub weight: Weight,
    /// What is wrong, in one line and in English.
    pub message: Foreign<String>,
    /// The code of the message, such as `E0308` or `unused_variables`.
    pub code: Option<Foreign<String>>,
    /// Where it is.
    pub place: Option<Place>,
    /// Everything that the compiler has to say about it, as in a terminal and without colors. Show
    /// it with [`Foreign::with_its_lines`].
    pub whole: Foreign<String>,
}

/// How bad a message is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Weight {
    /// The game cannot be built.
    Error,
    /// The game can be built, and something looks wrong.
    Warning,
}

/// A place in the code.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Place {
    /// The file as the compiler names it. A relative one is seen from the folder of the project.
    /// Go through `ProjectRoot::resolve` to open it.
    pub file: Foreign<PathBuf>,
    /// The line, counted from 1.
    pub line: usize,
    /// The column in characters, counted from 1.
    pub column: usize,
}

/// What a line of the output of Cargo says.
#[derive(Debug)]
pub(super) enum Said {
    Message(BuildMessage),
    /// One part is finished.
    Part {
        /// The name of a program with its file, when the part is one.
        program: Option<Program>,
    },
    /// Cargo is done with everything. It says this once, at the end.
    Finished {
        went_well: bool,
    },
}

#[derive(Clone, Debug)]
pub(super) struct Program {
    /// The `Cargo.toml` of its package.
    pub(super) manifest: PathBuf,
    pub(super) name: String,
    pub(super) file: PathBuf,
}

/// Reads a line of JSON. A macro can write other lines there, and those are nothing.
pub(super) fn read(line: &str) -> Option<Said> {
    if !line.starts_with('{') {
        return None;
    }
    match serde_json::from_str::<Message>(line).ok()? {
        Message::CompilerMessage(message) => read_diagnostic(message.message).map(Said::Message),
        Message::CompilerArtifact(artifact) => {
            let is_program = artifact.target.kind.contains(&TargetKind::Bin);
            let file = artifact.executable.filter(|_| is_program);
            Some(Said::Part {
                program: file.map(|file| Program {
                    manifest: artifact.manifest_path.into(),
                    name: artifact.target.name,
                    file: file.into(),
                }),
            })
        }
        Message::BuildFinished(end) => Some(Said::Finished {
            went_well: end.success,
        }),
        _ => None,
    }
}

fn read_diagnostic(diagnostic: Diagnostic) -> Option<BuildMessage> {
    let weight = match diagnostic.level {
        DiagnosticLevel::Ice | DiagnosticLevel::Error => Weight::Error,
        DiagnosticLevel::Warning => Weight::Warning,
        // Advice about the messages before it.
        _ => return None,
    };
    let is_a_sum = diagnostic.spans.is_empty()
        && diagnostic.code.is_none()
        && (diagnostic.message.starts_with("aborting due to")
            || diagnostic.message.ends_with(" emitted"));
    if is_a_sum {
        return None;
    }
    let place = diagnostic.spans.iter().find(|span| span.is_primary);
    Some(BuildMessage {
        weight,
        place: place.map(|span| Place {
            file: PathBuf::from(&span.file_name).into(),
            line: span.line_start,
            column: span.column_start,
        }),
        code: diagnostic.code.map(|code| code.code.into()),
        whole: diagnostic.rendered.unwrap_or_default().into(),
        message: diagnostic.message.into(),
    })
}
