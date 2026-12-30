// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::error::Error;
use std::io;

use jackdaw_bsn::syntax::parse_stream::{ParseError, ParseStream};
use jackdaw_bsn::syntax::span::Span;
use jackdaw_bsn::syntax::types::BsnListRoot;
use jackdaw_bsn::{BsnPatch, SceneBsnAst, parse_bsn_text};
use wrensmith_link::message::{PathInProject, ReasonCode, Refusal};
use wrensmith_project::{PathError, ProjectRoot};

use super::limits::{Beyond, LARGEST_SCENE, read_at_most};
use crate::trouble::Trouble;

/// The deepest brackets in a scene, also the ones of a type inside a type. The reader and the
/// things that are made from it call themselves for each one, and a file could otherwise use up
/// the stack.
const DEEPEST: usize = 256;

/// The most things, names and components in a scene. The reader needs about 400 bytes for each, and
/// the smallest one takes three signs in the file. Ordinary things have four or five.
const MOST_PARTS: usize = 1_000_000;

/// A scene as it stands in its file.
pub(crate) struct Document {
    pub(super) syntax: SceneBsnAst,
}

/// Reads the file of a scene. It waits for the disk, so call it on a thread for that.
pub(crate) fn read(path: &PathInProject, project: &ProjectRoot) -> Result<Document, Refusal> {
    let place = path.resolve(project).map_err(|error| match error {
        PathError::Lookup { source, .. } if source.kind() == io::ErrorKind::NotFound => {
            Refusal::SceneNotFound
        }
        error => explain_path(&error).in_scene(None),
    })?;
    let is_scene = place
        .relative()
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("bsn"));
    let file = place.absolute();
    match file.metadata() {
        Ok(about) if !about.is_file() => {
            return Err(Trouble::new(ReasonCode::NotAFile, "This is not a file.").in_scene(None));
        }
        Ok(_) if !is_scene => {
            let problem = "This is not a scene. The name of a scene ends in `.bsn`.";
            return Err(Trouble::new(ReasonCode::NotAScene, problem).in_scene(None));
        }
        Ok(_) => {}
        Err(error) => return Err(refuse_file(&error)),
    }
    let bytes = read_at_most(file, LARGEST_SCENE).map_err(|error| refuse_file(&error))?;
    let text = std::str::from_utf8(&bytes).map_err(|error| {
        let before = bytes.get(..error.valid_up_to()).unwrap_or_default();
        Trouble::new(ReasonCode::NotUtf8, "The file is not text in UTF-8.")
            .in_scene(Some(line_after(before)))
    })?;
    parse(text)
}

/// Turns the text of a scene into a document.
pub(crate) fn parse(text: &str) -> Result<Document, Refusal> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    check_size(text)?;
    match parse_bsn_text(text) {
        Ok(syntax) => Ok(Document { syntax }),
        Err(error) => {
            let (trouble, line) =
                find_mistake(text).unwrap_or_else(|| (broken(&error.to_string()), None));
            Err(trouble.in_scene(line))
        }
    }
}

fn broken(why: &str) -> Trouble {
    Trouble::new(ReasonCode::SceneBroken, why).with(why)
}

fn refuse_file(error: &io::Error) -> Refusal {
    if error.kind() == io::ErrorKind::NotFound {
        Refusal::SceneNotFound
    } else {
        explain_file(error).in_scene(None)
    }
}

/// Explains why a place of the project cannot be used.
pub(crate) fn explain_path(error: &PathError) -> Trouble {
    let text = describe(error);
    match error {
        PathError::Outside(_) => Trouble::new(ReasonCode::FileOutside, text),
        _ => Trouble::new(ReasonCode::FileRefused, text.clone()).with(&text),
    }
}

/// Explains why the system does not give a file.
pub(super) fn explain_file(error: &io::Error) -> Trouble {
    if let Some(beyond) = Beyond::find(error) {
        return beyond.explain();
    }
    let text = describe(error);
    Trouble::new(ReasonCode::FileRefused, text.clone()).with(&text)
}

/// Writes an error with everything that caused it, for the user.
pub(super) fn describe(error: &dyn Error) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(error) = cause {
        text.push_str(": ");
        text.push_str(&error.to_string());
        cause = error.source();
    }
    text
}

/// Reads the text once more to find the line of a mistake, which the reader leaves out of its
/// error.
fn find_mistake(text: &str) -> Option<(Trouble, Option<u32>)> {
    let error = ParseStream::from(Span::from(text))
        .parse::<BsnListRoot>()
        .err()?;
    Some(match &error {
        ParseError::UnexpectedToken(token) => {
            let sign = token.span.as_span().fragment;
            (
                Trouble::new(
                    ReasonCode::WrongSign,
                    format!("`{sign}` does not belong here."),
                )
                .with(sign),
                Some(token.span.line),
            )
        }
        ParseError::SpannedMessage { message, token } => (broken(message), Some(token.span.line)),
        ParseError::EndOfInput => {
            let problem = "The file ends too early. A bracket may be missing.";
            let trouble = Trouble::new(ReasonCode::EndsTooEarly, problem);
            (trouble, Some(line_after(text.trim_end().as_bytes())))
        }
        // It names no place when a sign is the problem that belongs to no word.
        ParseError::LexError(_) | ParseError::Message(_) => {
            let mut signs = Span::from(text);
            let wrong = signs.by_ref().find_map(Result::err);
            let line = wrong.as_ref().map(|_| signs.line);
            let why = wrong.map_or_else(|| error.to_string(), |sign| sign.to_string());
            (broken(&why), line)
        }
    })
}

/// Returns the number of the line that stands behind this text.
fn line_after(text: &[u8]) -> u32 {
    let lines = text.split(|byte| *byte == b'\n').count();
    u32::try_from(lines).unwrap_or(u32::MAX)
}

/// Refuses a scene that would take too much memory, with the line where it goes too far.
///
/// The signs come from the reader itself, so a bracket in a text or a comment does not count.
fn check_size(text: &str) -> Result<(), Refusal> {
    use jackdaw_bsn::syntax::lex::Token;
    let too_much = |code, limit: usize, problem: String, line| {
        Err(Trouble::new(code, problem)
            .with(&limit.to_string())
            .in_scene(Some(line)))
    };
    let (mut depth, mut inside, mut parts) = (0_usize, 0_usize, 0_usize);
    let mut in_path = false;
    for sign in Span::from(text) {
        // The reader finds this mistake again and explains it.
        let Ok(sign) = sign else {
            return Ok(());
        };
        let token = &sign.token;
        if matches!(token, Token::LBrace | Token::LParen | Token::Less) {
            inside = inside.saturating_add(1);
        }
        match token {
            Token::LBrace | Token::LBracket | Token::LParen | Token::Less => {
                depth = depth.saturating_add(1);
            }
            Token::RBrace | Token::RBracket | Token::RParen | Token::Greater => {
                depth = depth.saturating_sub(1);
            }
            // Each thing, name and component is one, and what is in a component is part of it.
            Token::DoubleMinus => parts = parts.saturating_add(1),
            Token::Ident(_) if inside == 0 && !in_path => parts = parts.saturating_add(1),
            _ => {}
        }
        if matches!(token, Token::RBrace | Token::RParen | Token::Greater) {
            inside = inside.saturating_sub(1);
        }
        in_path = matches!(token, Token::DoubleColon);
        if depth > DEEPEST {
            let problem = format!("The scene has more than {DEEPEST} brackets inside each other.");
            return too_much(ReasonCode::SceneTooDeep, DEEPEST, problem, sign.span.line);
        }
        if parts > MOST_PARTS {
            let problem = format!("The scene has more than {MOST_PARTS} things and components.");
            return too_much(
                ReasonCode::SceneTooLarge,
                MOST_PARTS,
                problem,
                sign.span.line,
            );
        }
    }
    Ok(())
}

impl Document {
    /// Returns each part of the things in this scene that names a type, or another scene.
    pub(super) fn parts(&mut self) -> Vec<Part> {
        let mut patches = self.syntax.world.query::<&BsnPatch>();
        patches
            .iter(&self.syntax.world)
            .filter_map(|patch| match patch {
                BsnPatch::Type(name) => Some(Part::Component(name.clone())),
                BsnPatch::Struct(part) => Some(Part::Component(part.type_path.clone())),
                BsnPatch::TupleStruct(part) => Some(Part::Component(part.type_path.clone())),
                BsnPatch::Template(name, _) => Some(Part::Template(name.clone())),
                BsnPatch::Base(scene) => Some(Part::OtherScene(scene.clone())),
                BsnPatch::Name(_) | BsnPatch::Children(_) => None,
            })
            .collect()
    }
}

/// What a thing in a scene is made of.
#[derive(Debug, Eq, PartialEq)]
pub(super) enum Part {
    /// A component, by the name of its type.
    Component(String),
    /// A template that makes components.
    Template(String),
    /// Another scene that this one starts from.
    OtherScene(String),
}
