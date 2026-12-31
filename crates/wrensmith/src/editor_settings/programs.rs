// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The page "Programs": which Git and which Cargo the app starts.

use std::path::PathBuf;

use gpui_kit::assets::IconName;
use gpui_kit::base::TestSupportExt;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::group_box::GroupBoxVariant;
use gpui_kit::component::label::Label;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::setting::{SettingGroup, SettingItem, SettingPage};
use gpui_kit::component::{ActiveTheme, WindowExt, v_flex};
use gpui_kit::{
    AnyElement, App, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    PathPromptOptions, SharedString, Styled, Subscription, Task, Window, div,
    prelude::FluentBuilder,
};
use wrensmith_build::computer::{Part, State, WhyUnknown};
use wrensmith_process::{FindError, Program};
use wrensmith_project::Foreign;
use wrensmith_project::settings::{FullPath, ProgramPlace};

use super::row::Row;
use crate::language::Text;
use crate::pieces::button;
use crate::preferences::{self, Edit, Name};
use crate::{computer, projects, tasks, tools};

/// The two programs, by their name in a terminal.
const GIT: &str = "git";
const CARGO: &str = "cargo";

/// What the app knows about the two programs.
pub(super) struct Programs {
    git: Found,
    cargo: Found,
    looks: Option<Task<()>>,
    asks: Option<Task<()>>,
    _changes: Subscription,
}

/// Where one of them is.
#[derive(Clone, Default)]
enum Found {
    /// Nowhere, or nobody looked yet.
    #[default]
    Nowhere,
    At(PathBuf),
    /// The person chose this file, and it is not there or is no program.
    ChosenIsGone(PathBuf),
}

impl Programs {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        let computer = computer::the(cx);
        let mut this = Self {
            git: Found::Nowhere,
            cargo: Found::Nowhere,
            looks: None,
            asks: None,
            // It looks again after every choice, and when a person installed something.
            _changes: cx.observe(&computer, |this, computer, cx| {
                if computer.read(cx).is_checked() {
                    this.look(cx);
                }
                cx.notify();
            }),
        };
        computer.update(cx, |computer, cx| {
            if !computer.is_checked() {
                computer.check(cx);
            }
        });
        this.look(cx);
        this
    }

    /// Finds both without starting them. That can wait for the shell of the person.
    fn look(&mut self, cx: &mut Context<Self>) {
        let programs = tools::programs(cx);
        self.looks = Some(cx.spawn(async move |this, cx| {
            let Some(programs) = programs.await else {
                return;
            };
            let find = move || {
                [GIT, CARGO].map(|name| {
                    match programs.find(&Program::named(name), None) {
                        Ok(found) => Found::At(found.path().to_owned()),
                        Err(FindError::ChosenIsNoProgram(file)) => Found::ChosenIsGone(file),
                        // NOTE: a missing one is a normal answer, and the check of the computer says it.
                        Err(_) => Found::Nowhere,
                    }
                })
            };
            let finding = cx.update(|cx| tasks::on_own_thread("programs", find, cx));
            let [git, cargo] = finding.await;
            // Fails when the window closed.
            drop(this.update(cx, |this, cx| {
                (this.git, this.cargo) = (git, cargo);
                cx.notify();
            }));
        }));
    }

    /// Asks the system for the file of a program.
    fn choose(&mut self, setting: Name, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(Text::new("editor_settings.choose_file").into()),
        });
        self.asks = Some(cx.spawn_in(window, async move |this, cx| {
            let (words, file) = match chosen.await {
                Ok(Ok(Some(files))) => {
                    let file = files.first().and_then(|file| FullPath::new(file));
                    (Text::new("editor_settings.not_as_text"), file)
                }
                Ok(Ok(None)) | Err(_) => return,
                Ok(Err(error)) => {
                    tracing::warn!(%error, "the system shows no dialog for a file");
                    (Text::new("editor_settings.no_dialog"), None)
                }
            };
            // Fails when the window closed.
            drop(this.update_in(cx, |_, window, cx| match (file, setting) {
                (None, _) => window.push_notification(Notification::error(words), cx),
                (Some(file), Name::Cargo) => {
                    preferences::change(Edit::Cargo(ProgramPlace::At(file)), cx);
                }
                (Some(file), _) => {
                    preferences::change(Edit::Git(ProgramPlace::At(file)), cx);
                }
            }));
        }));
    }
}

pub(super) fn page(
    card: GroupBoxVariant,
    programs: &Entity<Programs>,
    is_searching: bool,
) -> SettingPage {
    let git = Row {
        setting: Name::Git,
        id: "git",
        name: Text::new("editor_settings.git"),
        what: Some(Text::new("editor_settings.git_what")),
        is_wide: false,
        is_divided: false,
    };
    let cargo = Row {
        setting: Name::Cargo,
        id: "cargo",
        name: Text::new("editor_settings.cargo"),
        what: Some(Text::new("editor_settings.cargo_what")),
        is_wide: false,
        is_divided: !is_searching,
    };
    let rows = [git, cargo].map(|row| {
        let (chooses, tells) = (programs.clone(), programs.clone());
        let setting = row.setting;
        let part = move |_: &App| {
            let programs = chooses.clone();
            let name = SharedString::from(row.name);
            button("choose", Text::new("editor_settings.choose"))
                .accessibility_label(
                    Text::new("editor_settings.choose_name").with(&[("name", &name)]),
                )
                .on_click(move |_, window, cx| {
                    programs.update(cx, |programs, cx| programs.choose(setting, window, cx));
                })
                .into_any_element()
        };
        row.item_with(part, move |cx| facts(setting, &tells, cx))
    });
    let names = [git, cargo].map(|row| SharedString::from(row.name));
    let intro = SettingItem::render(|_, _, cx| {
        let words = Text::new("editor_settings.programs_what");
        let muted = cx.theme().muted_foreground;
        Label::new(words).id("programs-what").text_color(muted)
    });
    let intro = intro.keywords(names);
    SettingPage::new(Text::new("editor_settings.programs"))
        .icon(IconName::SquareTerminal)
        .group(SettingGroup::new().item(intro))
        .group(SettingGroup::new().variant(card).items(rows))
}

/// Shows the file, its version, and what is wrong with it.
fn facts(setting: Name, programs: &Entity<Programs>, cx: &mut App) -> AnyElement {
    let values = preferences::current(cx);
    let (place, found, part) = if setting == Name::Cargo {
        let found = programs.read(cx).cargo.clone();
        (values.cargo, found, Part::Rust)
    } else {
        (values.git, programs.read(cx).git.clone(), Part::Git)
    };
    let chosen = match &place {
        ProgramPlace::System => None,
        ProgramPlace::At(file) => Some(file.to_path()),
    };
    let is_chosen = chosen.is_some();
    // Right after a choice the answers are still about the file before it.
    let is_this = |file: &PathBuf| chosen.as_ref() == Some(file);
    let is_gone = matches!(&found, Found::ChosenIsGone(file) if is_this(file));
    let file = chosen.clone().or(match found {
        Found::At(file) => Some(file),
        Found::Nowhere | Found::ChosenIsGone(_) => None,
    });
    let computer = computer::the(cx);
    let rows = computer.read(cx).rows().iter();
    let row = rows.into_iter().find(|row| row.part == part).cloned();
    let is_checking = row.as_ref().is_some_and(|row| row.is_checking);
    let checked = row.and_then(|row| row.found);
    let state = checked.as_ref().map(|checked| &checked.state);
    let is_gone = is_gone
        || matches!(
            state,
            Some(State::Unknown(WhyUnknown::ChosenDoesNotStart(file))) if is_this(file)
        );
    let words = match (state, part) {
        _ if is_checking => Some(Text::new("editor_settings.looking").into()),
        (Some(State::Found(Some(version))), Part::Rust) => {
            let version = Foreign::<String>::from(version.as_str()).to_string();
            Some(Text::new("editor_settings.rust_version").with(&[("version", &version)]))
        }
        (Some(State::Found(Some(version))), _) => {
            let version = Foreign::<String>::from(version.as_str()).to_string();
            Some(Text::new("editor_settings.version").with(&[("version", &version)]))
        }
        _ => None,
    };
    let mut reason = None;
    let trouble = if is_checking {
        None
    } else if is_gone && part == Part::Rust {
        Some(Text::new("editor_settings.cargo_gone").into())
    } else if is_gone {
        Some(Text::new("editor_settings.git_gone").into())
    } else if file.is_none() && matches!(state, Some(State::Missing(_))) {
        Some(Text::new("editor_settings.not_found").into())
    } else if let Some(checked) = &checked
        && is_chosen
        && !matches!(checked.state, State::Found(Some(_)) | State::NotUsed)
    {
        // It starts, and it is another program, too old or broken.
        reason = Some(computer::state(checked));
        Some(Text::new("editor_settings.wrong_program").into())
    } else {
        None
    };
    // A change waits for the next start, which matters only while something runs.
    let now = file.as_deref().filter(|_| is_chosen);
    let projects = projects::the(cx);
    let runs = part == Part::Rust && projects.read(cx).runs_with_another_cargo(now, cx);
    let muted = cx.theme().muted_foreground;
    let mono = cx.theme().mono_font_family.clone();
    v_flex()
        .w_full()
        .min_w_0()
        .gap_1()
        .when_some(file, |this, file| {
            let file = Foreign::<PathBuf>::from(file.as_path()).to_string();
            this.child(Label::new(file).id("file").font_family(mono).min_w_0())
                .when(!is_chosen, |this| {
                    let words = Text::new("editor_settings.found_by_itself");
                    this.child(Label::new(words).id("found").text_color(muted))
                })
        })
        .when_some(words, |this, words: SharedString| {
            this.child(Label::new(words).id("version").text_color(muted))
        })
        .when_some(trouble, |this, trouble: SharedString| {
            let alert = Alert::error("trouble", trouble);
            let alert = match reason {
                Some(reason) => alert.title(reason),
                None => alert,
            };
            this.child(
                div()
                    .id("does-not-work")
                    .test_support()
                    .w_full()
                    .child(alert),
            )
        })
        .when(runs, |this| {
            let words = Text::new("editor_settings.runs_on");
            this.child(Label::new(words).id("runs-on").text_color(muted))
        })
        .into_any_element()
}
