// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person has to know before they trust a project.
//!
//! Each row says one thing in plain words, and holds the names behind it. What nobody could read
//! is never called harmless. Every name comes from the project, so it only goes through
//! [`Foreign`](wrensmith_project::Foreign) to the screen.

use std::collections::BTreeMap;

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::{ActiveTheme, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, Entity, InteractiveElement, IntoElement, ParentElement, SharedString, Styled,
};
use wrensmith_project::look::{FileProblem, LocalCode, RunsCode};
use wrensmith_project::trust::{
    AnswerLasts, AskBecause, Origin, ProgramSetting, SettingKind, TrustQuestion,
};

use super::details::{self, Detail};
use super::look::{Asked, Because};
use super::refusal::file_with_problem;
use super::{Opening, git};
use crate::language::Text;
use crate::pieces::{button, card, heading, mark, muted, text};
use crate::project::about_bevy;
use crate::projects::{self, words};
use crate::theme::TextSizes;

/// So many addresses stand in the row itself. The others are behind it.
const MOST_PLACES: usize = 3;

/// One thing that the question says.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Row {
    Unreadable,
    Origin,
    Code,
    Programs,
    Adapters,
    Git,
    AiFiles,
    Toolchain,
    Problems,
    /// The question about Git alone.
    GitAlone,
}

impl Row {
    fn id(self) -> &'static str {
        match self {
            Self::Unreadable => "row-unreadable",
            Self::Origin => "row-origin",
            Self::Code => "row-code",
            Self::Programs => "row-programs",
            Self::Adapters => "row-adapters",
            Self::Git => "row-git",
            Self::AiFiles => "row-ai-files",
            Self::Toolchain => "row-toolchain",
            Self::Problems => "row-problems",
            Self::GitAlone => "row-git-alone",
        }
    }
}

/// How much a person should look at a row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Weight {
    /// It says something without a warning.
    Plain,
    /// Something runs, or nobody knows.
    Care,
    /// The project cannot be trusted because of it.
    Stops,
}

struct Told {
    row: Row,
    icon: IconName,
    weight: Weight,
    title: SharedString,
    text: SharedString,
    /// The names behind it.
    details: Vec<Detail>,
}

pub(super) fn parts(
    asked: &Asked,
    open: &BTreeMap<Row, usize>,
    opening: &Entity<Opening>,
    cx: &App,
) -> Vec<AnyElement> {
    let question = &*asked.question;
    let told = rows(asked).into_iter().enumerate();
    let rows = told.map(|(place, told)| {
        let pages = open.get(&told.row).copied();
        draw(told, place > 0, pages, opening, cx)
    });
    let mut parts = vec![text("what", Text::new("trust.what")).into_any_element()];
    if let Some(words) = because(asked.because) {
        parts.push(
            text("because", words)
                .text_color(cx.theme().warning)
                .into_any_element(),
        );
    }
    if let Some(words) = lasts(question.answer_lasts()) {
        parts.push(
            text("lasts", words)
                .text_color(cx.theme().warning)
                .into_any_element(),
        );
    }
    if let Some(words) = about_bevy(asked.game.bevy.support) {
        parts.push(
            text("bevy", words)
                .text_color(cx.theme().warning)
                .into_any_element(),
        );
    }
    let folder = projects::folder_words(question.root.folder(), cx);
    parts.push(muted("folder", folder, cx).text_small().into_any_element());
    parts.push(
        card(cx)
            .id("question")
            .test_support()
            .bg_field(cx)
            .children(rows)
            .into_any_element(),
    );
    if question.incomplete {
        parts.push(
            text("incomplete", Text::new("trust.incomplete"))
                .text_color(cx.theme().warning)
                .into_any_element(),
        );
    }
    parts.push(
        muted("downloads", Text::new("trust.downloads"), cx)
            .text_small()
            .into_any_element(),
    );
    parts
}

/// Says how long the answer will count, when that is not always.
fn lasts(answer: AnswerLasts) -> Option<Text> {
    match answer {
        AnswerLasts::Always => None,
        AnswerLasts::UntilTheDiskGoes => Some(Text::new("trust.lasts.until_the_disk_goes")),
        AnswerLasts::WhileItIsHeld => Some(Text::new("trust.lasts.while_it_is_held")),
        AnswerLasts::Never => Some(Text::new("trust.lasts.never")),
    }
}

/// Says why the app asks when there was an answer before.
fn because(because: Because) -> Option<Text> {
    match because {
        Because::Asked(AskBecause::NeverAsked) => None,
        Because::Asked(AskBecause::AnotherProject) => Some(Text::new("trust.because.another")),
        Because::Asked(AskBecause::ProgramsChanged) => Some(Text::new("trust.because.changed")),
        Because::Asked(AskBecause::DiskWasAway) => Some(Text::new("trust.because.disk_was_away")),
        Because::Asked(AskBecause::Unreadable) => Some(Text::new("trust.because.unreadable")),
        Because::NoAnswers => Some(Text::new("trust.because.no_answers")),
    }
}

/// Returns what there is to say, the most important first.
fn rows(asked: &Asked) -> Vec<Told> {
    let question = &*asked.question;
    let mut rows = Vec::new();
    rows.extend(unreadable(&question.unreadable));
    rows.push(origin(&question.origin));
    rows.push(code(&question.code));
    rows.extend(programs(question));
    rows.extend(adapters(asked));
    rows.extend(git_row(asked));
    rows.extend(ai_files(question));
    if let Some(name) = &question.toolchain {
        rows.push(Told {
            row: Row::Toolchain,
            icon: IconName::Wrench,
            weight: Weight::Plain,
            title: Text::new("trust.toolchain.title").with(&[("name", &name.to_string())]),
            text: Text::new("trust.toolchain.text").into(),
            details: Vec::new(),
        });
    }
    rows.extend(problems(&question.problems));
    rows
}

fn count(length: usize) -> u64 {
    u64::try_from(length).unwrap_or(u64::MAX)
}

fn unreadable(files: &[FileProblem]) -> Option<Told> {
    (!files.is_empty()).then(|| Told {
        row: Row::Unreadable,
        icon: IconName::CircleX,
        weight: Weight::Stops,
        title: Text::new("trust.unreadable.title").count(count(files.len()), &[]),
        text: Text::new("trust.unreadable.text").into(),
        details: files
            .iter()
            .map(file_with_problem)
            .map(Detail::name)
            .collect(),
    })
}

fn problems(files: &[FileProblem]) -> Option<Told> {
    (!files.is_empty()).then(|| Told {
        row: Row::Problems,
        icon: IconName::CircleQuestionMark,
        weight: Weight::Care,
        title: Text::new("trust.problems.title").count(count(files.len()), &[]),
        text: Text::new("trust.problems.text").into(),
        details: files
            .iter()
            .map(file_with_problem)
            .map(Detail::name)
            .collect(),
    })
}

fn origin(origin: &Origin) -> Told {
    let details = match origin {
        Origin::Git(remotes) if remotes.len() > MOST_PLACES => remotes
            .iter()
            .map(|remote| Detail::name(remote.address.to_string()))
            .collect(),
        _ => Vec::new(),
    };
    let (title, text) = match origin {
        Origin::Git(remotes) if !remotes.is_empty() => {
            let places: Vec<_> = remotes
                .iter()
                .take(MOST_PLACES)
                .map(|remote| remote.address.to_string())
                .collect();
            (
                Text::new("trust.origin.git").into(),
                Text::new("trust.origin.says").with(&[("places", &places.join(", "))]),
            )
        }
        Origin::Git(_) => (
            Text::new("trust.origin.local_git").into(),
            Text::new("trust.origin.nothing_says").into(),
        ),
        Origin::NoRepository => (
            Text::new("trust.origin.none").into(),
            Text::new("trust.origin.nothing_says").into(),
        ),
        Origin::Unknown => (
            Text::new("trust.origin.unknown").into(),
            Text::new("trust.origin.unknown_text").into(),
        ),
    };
    Told {
        row: Row::Origin,
        icon: IconName::GitBranch,
        weight: Weight::Plain,
        title,
        text,
        details,
    }
}

fn code(code: &LocalCode) -> Told {
    let folder = |path: &wrensmith_project::Foreign<std::path::PathBuf>| {
        Detail::name(words::folder(path.raw(), None))
    };
    let running = code.build_scripts.iter().chain(&code.macros).map(folder);
    let outside = code.outside.iter().map(|path| {
        let text = Text::new("trust.code.outside");
        Detail::with(words::folder(path.raw(), None), text)
    });
    let unread = code.unread.iter().map(file_with_problem).map(Detail::name);
    let details = running.chain(outside).chain(unread).collect();
    let (weight, title, text) = match code.runs() {
        RunsCode::Yes => {
            let all = code.build_scripts.len().saturating_add(code.macros.len());
            (
                Weight::Care,
                Text::new("trust.code.runs").count(count(all), &[]),
                if code.is_known() {
                    Text::new("trust.code.runs_text")
                } else if code.unread.is_empty() && !code.incomplete {
                    Text::new("trust.code.runs_and_outside")
                } else {
                    Text::new("trust.code.runs_and_unknown")
                },
            )
        }
        RunsCode::No => (
            Weight::Plain,
            Text::new("trust.code.none").into(),
            Text::new("trust.code.none_text"),
        ),
        RunsCode::Unknown => (
            Weight::Care,
            Text::new("trust.code.unknown").into(),
            if code.unread.is_empty() && !code.incomplete {
                Text::new("trust.code.outside_text")
            } else {
                Text::new("trust.code.unknown_text")
            },
        ),
    };
    Told {
        row: Row::Code,
        icon: IconName::CodeXml,
        weight,
        title,
        text: text.into(),
        details,
    }
}

fn programs(question: &TrustQuestion) -> Option<Told> {
    // A file that was not read has a row of its own.
    let has_own_row =
        |kind: SettingKind| matches!(kind, SettingKind::Unreadable | SettingKind::NotReached);
    let settings = question.program_settings.iter();
    let settings: Vec<_> = settings
        .filter(|setting| !has_own_row(setting.kind))
        .collect();
    (!settings.is_empty()).then(|| Told {
        row: Row::Programs,
        icon: IconName::SquareTerminal,
        weight: Weight::Care,
        title: Text::new("trust.programs.title").count(count(settings.len()), &[]),
        text: Text::new("trust.programs.text").into(),
        details: sorted(settings).into_iter().map(setting).collect(),
    })
}

/// Puts what starts a program first, and what is only unknown last.
pub(super) fn sorted(mut settings: Vec<&ProgramSetting>) -> Vec<&ProgramSetting> {
    settings.sort_by_key(|setting| match setting.kind {
        SettingKind::Program => 0,
        SettingKind::Outside => 1,
        SettingKind::Arguments => 2,
        SettingKind::Downloads => 3,
        SettingKind::Environment => 4,
        SettingKind::Other => 5,
        SettingKind::Unreadable | SettingKind::NotReached | SettingKind::TooMany => 6,
    });
    settings
}

/// Writes one setting: what it does, its name and value, and the file that has it.
pub(super) fn setting(setting: &ProgramSetting) -> Detail {
    let (name, text) = setting_words(setting);
    let sign = match setting.kind {
        SettingKind::Outside
        | SettingKind::Unreadable
        | SettingKind::NotReached
        | SettingKind::TooMany => IconName::TriangleAlert,
        _ => IconName::Terminal,
    };
    Detail {
        sign: Some(sign),
        ..Detail::with(name, text)
    }
}

/// Returns the name of a setting with its value, and what it does with the file that has it.
fn setting_words(setting: &ProgramSetting) -> (SharedString, SharedString) {
    let kind = match setting.kind {
        SettingKind::Program => Text::new("trust.setting.program"),
        SettingKind::Outside => Text::new("trust.setting.outside"),
        SettingKind::Arguments => Text::new("trust.setting.arguments"),
        SettingKind::Environment => Text::new("trust.setting.environment"),
        SettingKind::Downloads => Text::new("trust.setting.downloads"),
        SettingKind::Other => Text::new("trust.setting.build"),
        SettingKind::Unreadable => Text::new("trust.setting.unreadable"),
        SettingKind::NotReached => Text::new("trust.setting.not_reached"),
        SettingKind::TooMany => Text::new("trust.setting.too_many"),
    };
    let file = words::folder(setting.file.raw(), None);
    let (key, value) = (setting.key.to_string(), setting.value.with_its_lines());
    let name = match (key.is_empty(), value.is_empty()) {
        // A hook has no name of a setting. Its file says which one it is.
        (true, _) => file.clone(),
        (false, true) => key.into(),
        (false, false) => format!("{key} = {value}").into(),
    };
    (name, kind.with(&[("file", &file)]))
}

fn adapters(asked: &Asked) -> Option<Told> {
    let adapters = &asked.adapters;
    (!adapters.is_empty()).then(|| Told {
        row: Row::Adapters,
        icon: IconName::SquareTerminal,
        weight: Weight::Care,
        title: Text::new("trust.adapters.title").count(count(adapters.len()), &[]),
        text: Text::new("trust.adapters.text").into(),
        details: adapters
            .iter()
            .map(|adapter| {
                let text = match &adapter.text {
                    Some(text) => text.clone(),
                    None => Text::new("trust.adapters.unreadable").into(),
                };
                Detail::with(words::folder(adapter.file.raw(), None), text)
            })
            .collect(),
    })
}

fn git_row(asked: &Asked) -> Option<Told> {
    let settings = &asked.question.git_settings;
    let (title, text) = if !asked.git_is_known {
        (
            Text::new("trust.git.not_known").into(),
            Text::new("project.git.no_answer").into(),
        )
    } else if let Some(why) = &asked.question.git_refuses {
        (
            Text::new("trust.git.refuses").into(),
            git::refuses_words(why),
        )
    } else if settings.is_empty() {
        return None;
    } else {
        let leads_out = |setting: &ProgramSetting| setting.kind == SettingKind::Outside;
        let text = if settings.iter().any(leads_out) {
            Text::new("trust.git.starts_and_leads_out")
        } else {
            Text::new("trust.git.starts_text")
        };
        (
            Text::new("trust.git.starts").count(count(settings.len()), &[]),
            text.into(),
        )
    };
    Some(Told {
        row: Row::Git,
        icon: IconName::GitBranch,
        weight: Weight::Care,
        title,
        text,
        details: sorted(settings.iter().collect())
            .into_iter()
            .map(setting)
            .collect(),
    })
}

fn ai_files(question: &TrustQuestion) -> Option<Told> {
    let files = &question.ai_files;
    if files.is_empty() {
        return None;
    }
    let starts = files.iter().filter(|file| file.can_start_programs).count();
    let (weight, title, text) = if starts > 0 {
        (
            Weight::Care,
            Text::new("trust.ai_files.start").count(count(starts), &[]),
            Text::new("trust.ai_files.start_text"),
        )
    } else {
        (
            Weight::Plain,
            Text::new("trust.ai_files.read").count(count(files.len()), &[]),
            Text::new("trust.ai_files.read_text"),
        )
    };
    let (start, read): (Vec<_>, Vec<_>) = files.iter().partition(|file| file.can_start_programs);
    let details = start.into_iter().chain(read).map(|file| {
        let text = if file.can_start_programs {
            Text::new("trust.ai_files.can_start")
        } else {
            Text::new("trust.ai_files.only_texts")
        };
        Detail::with(words::folder(file.path.raw(), None), text)
    });
    Some(Told {
        row: Row::AiFiles,
        icon: IconName::Bot,
        weight,
        title,
        text: text.into(),
        details: details.collect(),
    })
}

fn draw(
    told: Told,
    has_line: bool,
    pages: Option<usize>,
    opening: &Entity<Opening>,
    cx: &App,
) -> AnyElement {
    let Told {
        row,
        icon,
        weight,
        title,
        text: words,
        details: names,
    } = told;
    let colour = match weight {
        Weight::Plain => cx.theme().muted_foreground,
        Weight::Care => cx.theme().warning,
        Weight::Stops => cx.theme().danger,
    };
    let toggle = (!names.is_empty()).then(|| {
        let name = if pages.is_some() {
            Text::new("trust.hide")
        } else {
            Text::new("trust.look_inside")
        };
        let opening = opening.clone();
        button("look-inside", name)
            // Every row has such a button, so a screen reader says which one this is.
            .accessibility_label(format!("{}: {title}", SharedString::from(name)))
            // So its text has the colour that belongs to its background, also in a contrast theme of Windows.
            .secondary()
            .outline()
            .flex_shrink_0()
            .on_click(move |_, _, cx| {
                opening.update(cx, |opening, cx| {
                    if let Some(now) = &mut opening.now {
                        if now.open_rows.remove(&row).is_none() {
                            now.open_rows.insert(row, 1);
                        }
                        cx.notify();
                    }
                });
            })
    });
    v_flex()
        .id(row.id())
        .test_support()
        .w_full()
        .flex_shrink_0()
        .px_4()
        .py_3()
        .gap_2()
        .when(has_line, |this| {
            this.border_t_1().border_color(cx.theme().border)
        })
        .child(
            h_flex()
                .flex_row_dir(cx)
                .flex_wrap()
                .w_full()
                .gap_3()
                .child(mark(icon).text_color(colour))
                .child(
                    v_flex()
                        .flex_1()
                        // With large text the button goes below the words.
                        .min_w(gpui_kit::rems(12.))
                        .child(heading("title", title))
                        .child(muted("text", words, cx)),
                )
                .children(toggle),
        )
        .children(pages.map(|pages| details::draw(names, row, pages, opening, cx)))
        .into_any_element()
}
