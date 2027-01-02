// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The first paragraph of what stands above something in the code, which Rust takes as its summary.
//!
//! `TextView` of GPUI Kit 1.2.0 shows Markdown too. It opens its links and loads its pictures from the web, and this text
//! can come from a stranger. So only words come out of here, and nothing that leads somewhere.

use std::ops::Range;

use gpui_kit::base::TestSupportExt;
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::{
    App, InteractiveElement, ParentElement, Role, SharedString, StatefulInteractiveElement, Styled,
    StyledText, TextRun, TextStyle, Window, div, rems,
};
use pulldown_cmark::{BrokenLink, CowStr, Event, Options, Parser, Tag, TagEnd};
use unicode_segmentation::UnicodeSegmentation;
use wrensmith_project::Foreign;

use super::TIP;

/// How much of a text is read at all, in bytes. The longest one of Bevy 0.20.1 has fewer.
const READ: usize = 16 * 1024;

/// The most letters that are kept. More never fit in the lines of a tip.
const LETTERS: usize = 600;

/// What stands at the end of a text that goes on.
const DOTS: &str = "…";

/// The most lines of a tip.
const LINES: u16 = 6;

/// The height of a line, in root sizes.
const LINE: f32 = 1.25;

/// A text ends behind a whole word when that leaves out no more letters than this. Chinese and Japanese have no spaces.
const NEAR: usize = 20;

/// The most of the height of the window that the lines take. With large text in a small window, this leaves fewer of them.
const SHARE: f32 = 0.35;

/// What something in the code is, in short.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct Summary {
    words: SharedString,
    /// Where the words of code stand in it.
    code: Vec<Range<usize>>,
}

impl Summary {
    /// Takes the first paragraph with words out of the Markdown above something in the code.
    pub(crate) fn of(markdown: &str) -> Option<Self> {
        let read = markdown.get(..markdown.floor_char_boundary(READ))?;
        // The same ones as rustdoc, so that both take the same piece for the first paragraph.
        let options = Options::ENABLE_TABLES
            | Options::ENABLE_FOOTNOTES
            | Options::ENABLE_STRIKETHROUGH
            | Options::ENABLE_TASKLISTS;
        let name_of_code = |link: BrokenLink<'_>| {
            is_link(read, &link).then_some((CowStr::Borrowed(""), CowStr::Borrowed("")))
        };
        let events = Parser::new_with_broken_link_callback(read, options, Some(name_of_code));
        let mut now = Words::default();
        // How many lists, quotes and the like are open, and how many pictures.
        let (mut around, mut pictures) = (0_usize, 0_usize);
        let mut is_inside = false;
        for event in events {
            match event {
                Event::Start(Tag::Paragraph) if around == 0 => is_inside = true,
                Event::End(TagEnd::Paragraph) if around == 0 => {
                    is_inside = false;
                    if let Some(found) = now.end() {
                        return Some(found);
                    }
                }
                Event::Start(Tag::Image { .. }) => pictures = pictures.saturating_add(1),
                Event::End(TagEnd::Image) => pictures = pictures.saturating_sub(1),
                Event::Start(_) if !is_inside => around = around.saturating_add(1),
                Event::End(_) if !is_inside => around = around.saturating_sub(1),
                _ if !is_inside || pictures > 0 => {}
                Event::Text(text) => now.add(&text, false),
                Event::Code(text) => now.add(&text, true),
                Event::SoftBreak | Event::HardBreak => now.add(" ", false),
                // The signs of HTML say nothing to a person.
                _ => {}
            }
        }
        None
    }

    /// Makes the tip that says it.
    pub(crate) fn tip(&self) -> Tooltip {
        let this = self.clone();
        Tooltip::element(move |window, cx| {
            let line = rems(LINE).to_pixels(window.rem_size());
            let room = window.viewport_size().height * SHARE;
            let lines = (1..=LINES).rfind(|lines| line * f32::from(*lines) <= room);
            let (words, runs) = this.in_lines(lines.unwrap_or(1).into(), window, cx);
            div()
                .id("summary")
                .test_support()
                // A text with fonts of its own says nothing to a screen reader.
                .role(Role::Label)
                .aria_label(this.words.clone())
                .line_height(line)
                .child(StyledText::new(words).with_runs(runs))
        })
        .max_w(rems(TIP))
    }

    /// Returns as much as fits in so many lines, with dots at the end when that is not all.
    ///
    /// The `line_clamp` of GPUI 0.3.0 measures every letter in one font. The one for code is wider, so the end was cut off
    /// without dots.
    fn in_lines(&self, most: usize, window: &Window, cx: &App) -> (SharedString, Vec<TextRun>) {
        let rem = window.rem_size();
        // The size that `Tooltip` gives its words, and the room inside its edges.
        let size = rems(0.875).to_pixels(rem);
        let room = rems(TIP - 1.25).to_pixels(rem);
        let fits = |words: &SharedString, runs: &[TextRun]| {
            let shaped =
                window
                    .text_system()
                    .shape_text(words.clone(), size, runs, Some(room), None);
            shaped.is_ok_and(|lines| {
                let rows = lines.iter().map(|line| line.wrap_boundaries().len() + 1);
                rows.sum::<usize>() <= most
            })
        };
        let runs = self.runs(self.words.len(), 0, cx);
        if fits(&self.words, &runs) {
            return (self.words.clone(), runs);
        }
        let until = |end: usize| {
            let words = self.words.get(..end).unwrap_or_default().trim_end();
            let runs = self.runs(words.len(), DOTS.len(), cx);
            (SharedString::from(format!("{words}{DOTS}")), runs)
        };
        until(end_in(&self.words, &|end| {
            let (words, runs) = until(end);
            fits(&words, &runs)
        }))
    }

    /// Returns the fonts of the first so many bytes, and of some more that follow.
    fn runs(&self, end: usize, more: usize, cx: &App) -> Vec<TextRun> {
        let theme = cx.theme();
        let style = |family: &SharedString| TextStyle {
            color: theme.popover_foreground,
            font_family: family.clone(),
            ..TextStyle::default()
        };
        let (words, code) = (style(&theme.font_family), style(&theme.mono_font_family));
        let (mut all, mut at) = (Vec::new(), 0);
        for range in &self.code {
            let (start, stop) = (range.start.min(end), range.end.min(end));
            all.push(words.to_run(start.saturating_sub(at)));
            all.push(code.to_run(stop.saturating_sub(start)));
            at = stop;
        }
        all.push(words.to_run(end.saturating_sub(at).saturating_add(more)));
        all.retain(|run| run.len > 0);
        all
    }

    #[cfg(test)]
    pub(crate) fn words(&self) -> &str {
        &self.words
    }
}

/// Returns where a text ends that is too long. `fits` says whether it can go on until there.
fn end_in(words: &str, fits: &dyn Fn(usize) -> bool) -> usize {
    // What a person sees as one letter can have several signs, such as an emoji of a family.
    let ends: Vec<_> = words.grapheme_indices(true).map(|(at, _)| at).collect();
    let count = ends.partition_point(|end| fits(*end));
    let end = ends.get(count.saturating_sub(1)).copied().unwrap_or(0);
    let before = words.get(..end).unwrap_or_default();
    let space = before.rfind(' ').filter(|space| {
        let left_out = before.get(*space..).unwrap_or_default();
        left_out.graphemes(true).count() <= NEAR
    });
    space.unwrap_or(end)
}

/// Whether brackets without an address lead to something in the code, as [`Name`] does. Others are only brackets, such as
/// those of `grid[row][col]` and of a range `[min, max]`.
fn is_link(all: &str, link: &BrokenLink<'_>) -> bool {
    let before = all.get(..link.span.start).and_then(|it| it.chars().last());
    let is_index = before.is_some_and(|sign| sign.is_alphanumeric() || "_)]`".contains(sign));
    !is_index && is_name_of_code(link.reference.trim_matches('`'))
}

/// Whether this can be the name of something in the code. Only what stands inside other brackets has a comma or a space.
fn is_name_of_code(name: &str) -> bool {
    let begins = name.chars().next();
    let mut inside = 0_usize;
    begins.is_some_and(|sign| sign.is_alphabetic() || sign == '_')
        && name.chars().all(|sign| match sign {
            '<' | '(' => {
                inside = inside.saturating_add(1);
                true
            }
            '>' | ')' => {
                inside = inside.saturating_sub(1);
                true
            }
            ',' | ' ' => inside > 0,
            _ => sign.is_alphanumeric() || "_:!@&*".contains(sign),
        })
}

/// What nobody sees and what emoji and words of Persian and Hindi are written with. It turns nothing around.
const JOINERS: [char; 3] = ['\u{200c}', '\u{200d}', '\u{fe0f}'];

/// Makes a text of a stranger safe for the screen, as one line of readable words.
fn safe(text: &str) -> String {
    let text = text.replace(['\t', '\u{a0}'], " ");
    let parts = text.split_inclusive(JOINERS).map(|part| {
        let words = part.trim_end_matches(JOINERS);
        let joiner = part.get(words.len()..).unwrap_or_default();
        Foreign::<String>::from(words).to_string() + joiner
    });
    parts.collect()
}

/// The words of a paragraph while it is read.
#[derive(Default)]
struct Words {
    text: String,
    code: Vec<Range<usize>>,
    letters: usize,
    is_full: bool,
}

impl Words {
    fn add(&mut self, text: &str, is_code: bool) {
        let text = safe(text);
        let start = self.text.len();
        for sign in text.chars() {
            if sign == ' ' && (self.text.is_empty() || self.text.ends_with(' ')) {
                continue;
            }
            if self.letters == LETTERS {
                self.is_full = true;
                break;
            }
            self.text.push(sign);
            self.letters = self.letters.saturating_add(1);
        }
        if is_code && start < self.text.len() {
            self.code.push(start..self.text.len());
        }
    }

    /// Returns what it read, and is empty again.
    fn end(&mut self) -> Option<Summary> {
        let mut now = std::mem::take(self);
        let end = now.text.trim_end().len();
        now.text.truncate(end);
        for range in &mut now.code {
            range.end = range.end.min(end);
        }
        now.code.retain(|range| range.start < range.end);
        if now.is_full {
            now.text.push_str(DOTS);
        }
        (!now.text.is_empty()).then(|| Summary {
            words: now.text.into(),
            code: now.code,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(markdown: &str) -> String {
        let found = Summary::of(markdown);
        found.map_or_else(String::new, |it| it.words().to_owned())
    }

    fn code(markdown: &str) -> Vec<String> {
        let found = Summary::of(markdown).unwrap_or_default();
        let all = found
            .code
            .iter()
            .map(|it| found.words.get(it.clone()).unwrap().into());
        all.collect()
    }

    #[test]
    fn only_the_first_paragraph_comes() {
        let place = "Describe the position of an entity. If the entity has a parent, the position is relative\n\
            to its parent position.\n\n\
            * To place or move an entity, you should set its [`Transform`].\n\n\
            ## [`Transform`] and [`GlobalTransform`]\n\n[`ChildOf`](bevy_ecs::hierarchy::ChildOf)\n";
        assert_eq!(
            words(place),
            "Describe the position of an entity. If the entity has a parent, the position is relative to its parent \
             position."
        );
        for before in [
            "# A heading\n\n",
            "* one\n\n  of a list\n\n",
            "> a quote\n\n",
            "```\nlet a = 1;\n```\n\n",
            "| a | b |\n|---|---|\n| c | d |\n\n",
            "<div>\n\n",
            "![A badge](https://a.example/b.png)\n\n",
            "[way]: https://a.example\n\n",
        ] {
            assert_eq!(
                words(&format!("{before}How wide it is.")),
                "How wide it is."
            );
        }
        for nothing in [
            "",
            " \n\n ",
            "# A heading",
            "```\nlet a = 1;\n```",
            "<!-- a -->",
        ] {
            assert_eq!(Summary::of(nothing), None, "{nothing}");
        }
    }

    #[test]
    fn a_link_shows_only_its_words() {
        for (from, to, of_code) in [
            ("Set [`Name`] now.", "Set Name now.", &["Name"][..]),
            ("Set [Name] now.", "Set Name now.", &[]),
            ("Set [`Name`](a::Name) now.", "Set Name now.", &["Name"]),
            ("Set [the name][`a::Name`].", "Set the name.", &[]),
            (
                "Set [the name][way].\n\n[way]: a::Name",
                "Set the name.",
                &[],
            ),
            ("See [this](https://a.example \"b\").", "See this.", &[]),
            (
                "Call [`Vec::push()`].",
                "Call Vec::push().",
                &["Vec::push()"],
            ),
            ("A [`Handle<Mesh>`].", "A Handle<Mesh>.", &["Handle<Mesh>"]),
            (
                "*Very* **strong** ~~old~~ `a*b`",
                "Very strong old a*b",
                &["a*b"],
            ),
            (
                "From [0, 1], row[i] and `row[2]`.",
                "From [0, 1], row[i] and row[2].",
                &["row[2]"],
            ),
        ] {
            assert_eq!(
                (words(from).as_str(), code(from)),
                (to, of_code.iter().map(|it| (*it).into()).collect())
            );
        }
    }

    #[test]
    fn brackets_that_are_no_link_stay() {
        for text in [
            "The cell grid[row][col] of it.",
            "In the range [min, max] of it.",
            "One of [a b] or row[2].",
        ] {
            assert_eq!(words(text), text);
        }
        assert_eq!(
            words("A [`Query<A, B>`] and [`go(a, b)`]."),
            "A Query<A, B> and go(a, b)."
        );
    }

    #[test]
    fn a_text_in_any_language_stays_readable() {
        for text in [
            "A family \u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467} and a heart \u{2764}\u{fe0f}.",
            "\u{645}\u{6cc}\u{200c}\u{62e}\u{648}\u{627}\u{647}\u{645}",
            "\u{915}\u{94d}\u{200d}\u{937}",
        ] {
            assert_eq!(words(text), text);
        }
    }

    #[test]
    fn a_text_of_a_stranger_gives_only_words() {
        for (from, to) in [
            ("An [open bracket", "An [open bracket"),
            ("An [open](bracket", "An open(bracket"),
            ("A `mark", "A `mark"),
            ("A <b>bold</b> <img src=\"file:///a\"> word", "A bold word"),
            ("A ![secret](file:///etc/passwd) word", "A word"),
            ("A&nbsp;b &lt;i&gt;", "A b <i>"),
            ("An \u{202e}txt", "An \\u{202e}txt"),
            (
                "A\ttab and a zero\u{200b}width",
                "A tab and a zero\\u{200b}width",
            ),
            ("<https://a.example> is one", "https://a.example is one"),
        ] {
            assert_eq!(words(from), to, "{from}");
        }
    }

    #[test]
    fn a_very_long_text_ends_with_dots() {
        for long in [
            "a".repeat(1_000_000),
            "é ".repeat(1_000_000),
            "[".repeat(1_000_000),
            "`ü` ".repeat(100_000),
        ] {
            let found = words(&long);
            assert!(found.ends_with('…'), "{found}");
            assert!(found.chars().count() <= LETTERS + 1);
        }
    }

    #[test]
    fn a_cut_text_ends_behind_a_word_or_where_it_is_full() {
        let cut = |words: &str, most: usize| {
            let end = end_in(words, &|end| {
                words.get(..end).unwrap().graphemes(true).count() <= most
            });
            words.get(..end).unwrap().to_owned()
        };
        assert_eq!(cut("How wide the picture is", 15), "How wide the");
        let japanese = "Bevy \u{306e}\u{30ab}\u{30e1}\u{30e9}\u{306e}\u{5411}\u{304d}".to_owned()
            + &"\u{306e}".repeat(60);
        assert_eq!(cut(&japanese, 40).chars().count(), 40);
        let family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}";
        assert_eq!(cut(&family.repeat(5), 3), family.repeat(3));
    }

    /// Our own texts go the same way, and they are no Markdown.
    #[test]
    fn our_own_texts_stay_as_they_are() {
        let all = crate::bevy_names::own_texts();
        assert!(all.len() > 100);
        for text in all {
            assert_eq!(words(text), text);
        }
    }

    proptest::proptest! {
        #[test]
        fn no_text_breaks_it(text in ".{0,200}", signs in "[\\[\\]()`<>!*_#\\n a:|~\\\\-]{0,200}") {
            for text in [text, signs] {
                if let Some(found) = Summary::of(&text) {
                    let is_right = |range: &Range<usize>| found.words.get(range.clone()).is_some();
                    assert!(found.code.iter().all(is_right));
                    assert!(!found.words.contains('\n'));
                }
            }
        }
    }
}
