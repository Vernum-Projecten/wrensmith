// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::error::Error;
use std::io;

use jackdaw_bsn::syntax::lex::Token;
use jackdaw_bsn::syntax::parse_stream::{ParseError, ParseStream};
use jackdaw_bsn::syntax::span::Span;
use jackdaw_bsn::syntax::types::BsnListRoot;
use jackdaw_bsn::{BsnPatch, BsnStructFields, BsnValue, SceneBsnAst, emit_scene, parse_bsn_text};
use wrensmith_link::message::{PathInProject, ReasonCode, Refusal};
use wrensmith_project::{PathError, ProjectRoot};

use super::limits::{Beyond, LARGEST_SCENE, read_at_most};
use super::shown::tell_names;
use crate::trouble::Trouble;

/// The deepest brackets in a scene, also the ones of a type inside a type. The reader and the
/// things that are made from it call themselves for each one, and a file could otherwise use up
/// the stack. The writer leaves out what stands deeper than this, without a word.
const DEEPEST: usize = 254;

/// The most things, names and components in a scene. The reader needs about 400 bytes for each, and
/// the smallest one takes three signs in the file. Ordinary things have four or five.
const MOST_PARTS: usize = 1_000_000;

/// A scene as it stands in its file.
pub(crate) struct Document {
    pub(super) syntax: SceneBsnAst,
    /// The names of relationships that the reader keeps as `Children`.
    pub(super) other_relationships: BTreeSet<String>,
    /// The lines with something else that the reader does not keep.
    pub(super) lost: Lost,
}

/// Finds what the reader drops, or takes for something else, without a word: comments, `@"a.bsn"`,
/// `@village::House(1)`, and every `@` inside a value.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct Lost {
    /// The first lines, which are enough to find the others.
    lines: BTreeSet<u32>,
    template: Template,
}

/// Where the name of a template can stand.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Template {
    #[default]
    None,
    /// In its name, which began at this line. Another name can follow when this one is `whole`.
    Name { at: u32, whole: bool },
    /// After the bracket for its values.
    Values(u32),
}

impl Lost {
    const MOST: usize = 10;

    /// Looks at the text before the next sign. Only space and comments can stand there.
    fn see_before(&mut self, rest: &str, line: u32) {
        let after = rest.trim_ascii_start();
        if after.starts_with("//") || after.starts_with("/*") {
            let space = rest.len().saturating_sub(after.len());
            let space = rest.as_bytes().get(..space).unwrap_or_default();
            self.note(line.saturating_add(line_after(space)).saturating_sub(1));
        }
    }

    /// Looks at a sign that stands in so many brackets for values.
    fn see(&mut self, token: &Token, inside: usize, line: u32) {
        self.template = match (self.template, token) {
            (_, Token::At) if inside > 0 => {
                self.note(line);
                Template::None
            }
            (_, Token::At) => Template::Name {
                at: line,
                whole: false,
            },
            // `{ 0: 1 }` is the same to the reader as `(1)`.
            (Template::Name { at, .. }, Token::StringLit(_))
            | (Template::Values(at), Token::Int(_)) => {
                self.note(at);
                Template::None
            }
            (Template::Name { at, .. }, Token::LParen) if inside == 0 => {
                self.note(at);
                Template::None
            }
            (Template::Name { at, .. }, Token::LBrace) => Template::Values(at),
            // These stand in the types of a type.
            (Template::Name { at, .. }, _) if inside > 0 => Template::Name { at, whole: true },
            (Template::Name { at, whole: false }, Token::Ident(_)) => {
                Template::Name { at, whole: true }
            }
            (Template::Name { at, .. }, Token::DoubleColon) => Template::Name { at, whole: false },
            (name @ Template::Name { .. }, Token::Less) => name,
            _ => Template::None,
        };
    }

    fn note(&mut self, line: u32) {
        if self.lines.len() < Self::MOST {
            self.lines.insert(line);
        }
    }

    fn explain(&self) -> Option<Trouble> {
        if self.lines.is_empty() {
            return None;
        }
        let lines: Vec<String> = self.lines.iter().map(u32::to_string).collect();
        let more = if self.lines.len() < Self::MOST {
            ""
        } else {
            ", and maybe more"
        };
        let text = format!(
            "The engine cannot save this scene, because it would lose a comment or a template with \
             values from these lines: {}{more}.",
            lines.join(", ")
        );
        let trouble = Trouble::new(ReasonCode::WouldGetLost, text);
        Some(
            lines
                .iter()
                .fold(trouble, |trouble, line| trouble.with(line)),
        )
    }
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
    let bytes = read_at_most(file, LARGEST_SCENE, || {}).map_err(|error| refuse_file(&error))?;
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
    let (other_relationships, lost) = check_signs(text)?;
    match parse_bsn_text(text) {
        Ok(syntax) => Ok(Document {
            syntax,
            other_relationships,
            lost,
        }),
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

/// Refuses a scene that would take too much memory, with the line where it goes too far. Returns
/// the names of its relationships other than `Children`, which the reader forgets, and what else
/// it loses.
///
/// The signs come from the reader itself, so a bracket in a text or a comment does not count.
fn check_signs(text: &str) -> Result<(BTreeSet<String>, Lost), Refusal> {
    let too_much = |code, limit: usize, problem: String, line| {
        Err(Trouble::new(code, problem)
            .with(&limit.to_string())
            .in_scene(Some(line)))
    };
    let (mut depth, mut inside, mut parts) = (0_usize, 0_usize, 0_usize);
    let mut in_path = false;
    // The last name that stands outside of all values.
    let (mut path, mut relationships) = (String::new(), BTreeSet::new());
    let (mut rest, mut lost) = (Span::from(text), Lost::default());
    loop {
        lost.see_before(rest.fragment, rest.line);
        // The reader finds a mistake again and explains it.
        let Some(Ok(sign)) = rest.next() else {
            return Ok((relationships, lost));
        };
        let token = &sign.token;
        lost.see(token, inside, sign.span.line);
        if matches!(token, Token::LBrace | Token::LParen | Token::Less) {
            inside = inside.saturating_add(1);
        }
        if inside == 0 {
            match token {
                Token::Ident(name) if in_path => path.push_str(name),
                Token::Ident(name) => path.clone_from(name),
                Token::DoubleColon => path.push_str("::"),
                Token::Greater => {}
                Token::LBracket if !path.is_empty() && !is_children(&path) => {
                    relationships.insert(std::mem::take(&mut path));
                }
                _ => path.clear(),
            }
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
}

fn is_children(relationship: &str) -> bool {
    let of_bevy = relationship.starts_with("bevy") && relationship.ends_with("::Children");
    relationship == "Children" || of_bevy
}

impl Document {
    /// Writes the scene as text, with everything that the engine does not know.
    ///
    /// The reader makes `Children` of every relationship, and does not keep all that [`Lost`]
    /// finds. Writing that would change the scene, so such a document is refused.
    #[cfg_attr(not(test), expect(dead_code, reason = "#95 saves scenes with it"))]
    pub(crate) fn write(&self) -> Result<String, Trouble> {
        self.explain_relationships()
            .or_else(|| self.lost.explain())
            .map_or_else(|| Ok(emit_scene(&self.syntax)), Err)
    }

    /// Explains why the scene cannot be written, when that is so.
    pub(super) fn explain_relationships(&self) -> Option<Trouble> {
        tell_names(
            ReasonCode::OtherRelationships,
            &self.other_relationships,
            |names| {
                format!(
                    "The view shows these relationships as if they were `Children`: {names}. The \
                     engine cannot save this scene, because they would get lost."
                )
            },
        )
    }

    /// Returns every text in the values of the scene. Some of them are the paths of its files.
    pub(super) fn texts(&mut self) -> BTreeSet<String> {
        fn add(value: &BsnValue, texts: &mut BTreeSet<String>) {
            let mut fields = |fields: &BsnStructFields| {
                let values = fields.0.iter().map(|field| &field.value);
                values.for_each(|value| add(value, texts));
            };
            match value {
                BsnValue::String(text) => {
                    texts.insert(text.clone());
                }
                BsnValue::Struct(part) => fields(&part.fields),
                BsnValue::TupleStruct(part) => {
                    part.values.iter().for_each(|value| add(value, texts));
                }
                BsnValue::List(list) => list.iter().for_each(|value| add(value, texts)),
                BsnValue::Map(map) => map.iter().for_each(|(key, value)| {
                    add(key, texts);
                    add(value, texts);
                }),
                _ => {}
            }
        }
        let mut texts = BTreeSet::new();
        let mut patches = self.syntax.world.query::<&BsnPatch>();
        for patch in patches.iter(&self.syntax.world) {
            match patch {
                BsnPatch::Struct(part) => {
                    let values = part.fields.0.iter().map(|field| &field.value);
                    values.for_each(|value| add(value, &mut texts));
                }
                BsnPatch::TupleStruct(part) => {
                    part.values.iter().for_each(|value| add(value, &mut texts));
                }
                _ => {}
            }
        }
        texts
    }

    /// Returns each part of the things in this scene that names a type, or another scene.
    pub(super) fn parts(&mut self) -> Vec<Part> {
        let mut patches = self.syntax.world.query::<&BsnPatch>();
        patches
            .iter(&self.syntax.world)
            .filter_map(|patch| match patch {
                BsnPatch::Type(name) => Some(Part::Component(name.clone(), Values::None)),
                BsnPatch::Struct(part) => {
                    let names = part.fields.0.iter().map(|field| field.name.clone());
                    let values = Values::Named(names.collect());
                    Some(Part::Component(part.type_path.clone(), values))
                }
                BsnPatch::TupleStruct(part) => {
                    Some(Part::Component(part.type_path.clone(), Values::Listed))
                }
                BsnPatch::Template(name, _) => Some(Part::Template(name.clone())),
                BsnPatch::Base(scene) => Some(Part::OtherScene(scene.clone())),
                BsnPatch::Name(_) | BsnPatch::Children(_) => None,
            })
            .collect()
    }
}

/// How the values of a component are written.
#[derive(Debug, Eq, PartialEq)]
pub(super) enum Values {
    None,
    /// `{ name: value }`
    Named(Vec<String>),
    /// `(value)`
    Listed,
}

/// What a thing in a scene is made of.
#[derive(Debug, Eq, PartialEq)]
pub(super) enum Part {
    /// A component, by the name of its type, and the values that it gets.
    Component(String, Values),
    /// A template that makes components.
    Template(String),
    /// Another scene that this one starts from.
    OtherScene(String),
}
