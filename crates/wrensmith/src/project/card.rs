// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The build on the page of a project, in each of its stages.

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::clipboard::Clipboard;
use gpui_kit::component::label::Label;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::progress::Progress;
use gpui_kit::component::{ActiveTheme, Disableable, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, rems,
};
use wrensmith_build::{BuildMessage, Weight};
use wrensmith_project::Foreign;

use super::build::{Running, Stage};
use super::words::{self, Way};
use super::{BuildGame, Page, Project, RunGame, ShowProjectFolder, StopBuild, StopGame};
use crate::computer::{self, ShowComputer};
use crate::language::Text;
use crate::pieces::{button, card, command, heading, mark, muted, text};
use crate::theme::TextSizes;

/// So many messages of the compiler stand on the page. More of them help nobody.
const MOST_SHOWN: usize = 20;

/// So many lines of the words of Cargo stand on the page. The button copies more.
const MOST_LINES: usize = 200;

/// What the card holds, from the top to the bottom.
struct Parts {
    title: Text,
    /// The bar and the words under it.
    middle: Vec<AnyElement>,
    buttons: Vec<Button>,
}

impl Page {
    pub(super) fn card(&self, cx: &mut Context<Self>) -> AnyElement {
        let project = self.project.read(cx);
        let mut parts = match &project.stage {
            Stage::NotTrusted => Self::not_trusted(cx),
            Stage::Checking => checking(cx),
            Stage::PartsMissing => parts_missing(project, cx),
            Stage::Building(running) => building(project, running, cx),
            Stage::Built => built(project, cx),
            Stage::Playing(playing) => playing_now(playing.is_stopping, cx),
            Stage::Crashed(last_words) => crashed(last_words, cx),
            Stage::GameNotStarted(why) => {
                let (what, way) = words::not_started(why);
                let way = match way {
                    Way::BuildAgain => Way::RunAgain,
                    way => way,
                };
                self.failed(Text::new("game.title.not_started"), what, way, cx)
            }
            Stage::Stopped => stopped(cx),
            Stage::Failed(failure) => {
                let (what, way) = words::failure(failure);
                self.failed(Text::new("build.title.failed"), what, way, cx)
            }
            Stage::NotStarted(why) => {
                let (what, way) = words::not_started(why);
                self.failed(Text::new("build.title.not_started"), what, way, cx)
            }
        };
        let has_details = !project.details().raw().trim().is_empty();
        let shows_details = project.build.shows_details;
        if has_details {
            let name = if shows_details {
                Text::new("build.hide_details")
            } else {
                Text::new("build.show_details")
            };
            let details = button("details", name).on_click(cx.listener(|this, _, _, cx| {
                this.project.update(cx, |project, cx| {
                    project.build.shows_details = !project.build.shows_details;
                    cx.notify();
                });
            }));
            parts.buttons.push(details);
        }
        let details = (has_details && shows_details).then(|| self.words_of_cargo(cx));
        card(cx)
            .id("build")
            .test_support()
            .p_6()
            .gap_3()
            .child(
                // The stage changes while the person does something else.
                LiveRegion::new("build-title", parts.title)
                    .w_full()
                    .text_lg()
                    .font_semibold(),
            )
            .children(parts.middle)
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .flex_wrap()
                    .gap_2()
                    .children(parts.buttons),
            )
            .children(details)
            .into_any_element()
    }

    fn not_trusted(cx: &Context<Self>) -> Parts {
        Parts {
            title: Text::new("build.title.not_trusted"),
            middle: vec![text("what", Text::new("build.not_trusted")).into_any_element()],
            buttons: vec![
                Self::ask_again("ask-about-trust", Text::new("build.ask_about_trust"), cx)
                    .primary(),
                show_folder(),
            ],
        }
    }

    fn ask_again(id: &'static str, name: Text, cx: &Context<Self>) -> Button {
        button(id, name).on_click(cx.listener(|this, _, _, cx| {
            this.project.update(cx, |project, cx| project.ask_again(cx));
        }))
    }

    fn failed(&self, title: Text, what: SharedString, way: Way, cx: &Context<Self>) -> Parts {
        let project = self.project.read(cx);
        let mut middle = vec![text("what", what).into_any_element()];
        middle.extend(messages(project, cx));
        let mut buttons = match way {
            Way::BuildAgain => vec![build_again().primary()],
            Way::RunAgain => vec![
                run_game(Text::new("game.run_again")).primary(),
                build_again(),
            ],
            Way::AskAgain => {
                vec![Self::ask_again("look-again", Text::new("build.look_again"), cx).primary()]
            }
            Way::ShowComputer => vec![
                button("show-computer", Text::new("build.show_computer"))
                    .primary()
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(ShowComputer), cx)),
                build_again(),
            ],
        };
        buttons.push(show_folder());
        Parts {
            title,
            middle,
            buttons,
        }
    }

    /// Shows the last lines that Cargo wrote, and copies all that are kept.
    fn words_of_cargo(&self, cx: &App) -> AnyElement {
        let project = self.project.read(cx);
        let all = project.details().with_its_lines();
        let lines: Vec<&str> = all.lines().collect();
        let skipped = lines.len().saturating_sub(MOST_LINES);
        let shown = lines.get(skipped..).unwrap_or_default().join("\n");
        if project.is_busy() {
            self.words_of_cargo.scroll_to_bottom();
        }
        v_flex()
            .gap_2()
            .child(
                div()
                    .id("words-of-cargo")
                    .test_support()
                    .tab_index(0)
                    .w_full()
                    .max_h(rems(16.))
                    .overflow_y_scroll()
                    .track_scroll(&self.words_of_cargo)
                    .p_2()
                    .bg_field(cx)
                    .border_1()
                    .border_color(cx.theme().border)
                    .focus_visible(|style| style.border_color(cx.theme().ring))
                    .rounded(cx.theme().radius)
                    .child(
                        Label::new(shown)
                            .id("lines")
                            .w_full()
                            .text_small()
                            .font_family(cx.theme().mono_font_family.clone()),
                    ),
            )
            .child(
                h_flex().flex_row_dir(cx).child(
                    Clipboard::new("copy-details")
                        .small()
                        .value(all)
                        .tooltip(Text::new("build.copy_details"))
                        .accessibility_label(Text::new("build.copy_details")),
                ),
            )
            .into_any_element()
    }
}

fn build_again() -> Button {
    button("build-again", Text::new("build.again"))
        .on_click(|_, window, cx| window.dispatch_action(Box::new(BuildGame), cx))
}

fn show_folder() -> Button {
    button("show-folder", Text::new("project.show_folder"))
        .on_click(|_, window, cx| window.dispatch_action(Box::new(ShowProjectFolder), cx))
}

fn stop(is_stopping: bool) -> Button {
    let name = if is_stopping {
        Text::new("build.stopping")
    } else {
        Text::new("build.stop")
    };
    button("stop", name)
        .disabled(is_stopping)
        .on_click(|_, window, cx| window.dispatch_action(Box::new(StopBuild), cx))
}

fn bar(value: Option<f32>) -> AnyElement {
    Progress::new("progress")
        .loading(value.is_none())
        .value(value.unwrap_or_default())
        .accessibility_label(Text::new("build.progress"))
        .into_any_element()
}

fn checking(cx: &App) -> Parts {
    Parts {
        title: Text::new("build.title.checking"),
        middle: vec![
            bar(None),
            muted("step", Text::new("build.checking"), cx).into_any_element(),
        ],
        buttons: vec![stop(false)],
    }
}

fn parts_missing(project: &Project, cx: &App) -> Parts {
    let missing = project.computer.read(cx).missing();
    let rows = computer::rows(missing.into_iter().cloned().collect(), cx);
    let doubt = project.computer.read(cx).doubt();
    let mut middle = vec![text("what", Text::new("build.parts_missing")).into_any_element()];
    middle.extend(doubt.map(|words| computer::warning(words, cx)));
    middle.push(card(cx).children(rows).into_any_element());
    Parts {
        title: Text::new("build.title.parts_missing"),
        middle,
        buttons: vec![
            button("check-again", Text::new("computer.check_again"))
                .primary()
                .on_click({
                    let computer = project.computer.clone();
                    move |_, _, cx| computer.update(cx, super::super::computer::Computer::check)
                }),
        ],
    }
}

fn building(project: &Project, running: &Running, cx: &App) -> Parts {
    let progress = &running.progress;
    let now = progress.now.first().map(|name| {
        let name = name.to_string();
        muted("now", Text::new("build.now").with(&[("name", &name)]), cx)
    });
    let minutes = running.minutes(cx.background_executor().now());
    let busy = (minutes > 0).then(|| {
        muted(
            "minutes",
            Text::new("build.minutes").count(minutes, &[]),
            cx,
        )
        .text_small()
    });
    let what = if project.build.is_first {
        Text::new("build.first")
    } else {
        Text::new("build.later")
    };
    let title = if project.build.is_first {
        Text::new("build.title.first")
    } else {
        Text::new("build.title.building")
    };
    let mut middle = vec![
        bar(words::percent(progress)),
        text("step", words::progress(progress)).into_any_element(),
    ];
    middle.extend(now.map(IntoElement::into_any_element));
    middle.extend(busy.map(IntoElement::into_any_element));
    middle.push(text("what", what).into_any_element());
    middle.push(muted("go-on", Text::new("build.go_on"), cx).into_any_element());
    Parts {
        title,
        middle,
        buttons: vec![stop(running.is_stopping)],
    }
}

fn built(project: &Project, cx: &App) -> Parts {
    let mut middle = vec![text("what", Text::new("build.built")).into_any_element()];
    if let Some(line) = project.run_command() {
        middle.push(command("run", 0, line, cx));
    }
    middle.push(muted("next", Text::new("build.after_built"), cx).into_any_element());
    middle.extend(messages(project, cx));
    Parts {
        title: Text::new("build.title.built"),
        middle,
        buttons: vec![
            run_game(Text::new("game.run")).primary(),
            build_again(),
            show_folder(),
        ],
    }
}

fn run_game(name: Text) -> Button {
    button("run-game", name).on_click(|_, window, cx| window.dispatch_action(Box::new(RunGame), cx))
}

fn playing_now(is_stopping: bool, cx: &App) -> Parts {
    let name = if is_stopping {
        Text::new("game.stopping")
    } else {
        Text::new("game.stop")
    };
    Parts {
        title: Text::new("game.title.runs"),
        middle: vec![
            text("what", Text::new("game.runs")).into_any_element(),
            muted("ends", Text::new("game.ends_with_the_window"), cx).into_any_element(),
        ],
        buttons: vec![
            button("stop-game", name)
                .disabled(is_stopping)
                .on_click(|_, window, cx| window.dispatch_action(Box::new(StopGame), cx)),
        ],
    }
}

/// Tells a crash with the last words of the game, which say more than any text of ours.
fn crashed(last_words: &Foreign<String>, cx: &App) -> Parts {
    let mut middle = vec![text("what", Text::new("game.crashed")).into_any_element()];
    let words = last_words.with_its_lines();
    if words.trim().is_empty() {
        middle.push(muted("no-words", Text::new("game.no_words"), cx).into_any_element());
    } else {
        middle.push(
            text("last-words", words)
                .w_full()
                .text_small()
                .font_family(cx.theme().mono_font_family.clone())
                .into_any_element(),
        );
    }
    Parts {
        title: Text::new("game.title.crashed"),
        middle,
        buttons: vec![
            run_game(Text::new("game.run_again")).primary(),
            build_again(),
            show_folder(),
        ],
    }
}

fn stopped(cx: &App) -> Parts {
    Parts {
        title: Text::new("build.title.stopped"),
        middle: vec![muted("what", Text::new("build.stopped"), cx).into_any_element()],
        buttons: vec![
            button("build-again", Text::new("build.go_on_building"))
                .primary()
                .on_click(|_, window, cx| window.dispatch_action(Box::new(BuildGame), cx)),
            show_folder(),
        ],
    }
}

impl Project {
    /// Returns the command that starts the game in a terminal, when its name fits in any shell.
    fn run_command(&self) -> Option<SharedString> {
        let game = self.game.as_ref()?;
        if game.manifest.absolute().parent() == Some(self.root.folder()) {
            return Some("cargo run".into());
        }
        // NOTE: Cargo, the manifest format; a package has letters, digits, `-` and `_` only.
        let name = game.name.raw();
        let is_plain = |sign: char| sign.is_ascii_alphanumeric() || matches!(sign, '-' | '_');
        let fits = name.starts_with(|sign: char| sign.is_ascii_alphanumeric());
        (fits && name.chars().all(is_plain)).then(|| format!("cargo run -p {name}").into())
    }
}

/// Shows what the compiler has to say, the errors first.
fn messages(project: &Project, cx: &App) -> Option<AnyElement> {
    let told = &project.build;
    if told.messages.is_empty() {
        return None;
    }
    let shown = told.messages.iter().take(MOST_SHOWN).enumerate();
    let rows = shown.map(|(place, one)| message(place, one, cx));
    let all = told.errors.saturating_add(told.warnings);
    let hidden = all.saturating_sub(u64::try_from(MOST_SHOWN).unwrap_or(u64::MAX));
    let more = (hidden > 0).then(|| {
        muted(
            "more",
            Text::new("build.more_messages").count(hidden, &[]),
            cx,
        )
    });
    Some(
        v_flex()
            .id("messages")
            .test_support()
            .w_full()
            .gap_2()
            .children(rows)
            .children(more)
            .into_any_element(),
    )
}

fn message(place: usize, one: &BuildMessage, cx: &App) -> AnyElement {
    let (icon, colour, weight) = match one.weight {
        Weight::Error => (
            IconName::CircleX,
            cx.theme().danger,
            Text::new("build.error"),
        ),
        Weight::Warning => (
            IconName::TriangleAlert,
            cx.theme().warning,
            Text::new("build.warning"),
        ),
    };
    let where_it_is = one.place.as_ref().map(|place| {
        let file: &Foreign<_> = &place.file;
        muted("place", format!("{file}:{}", place.line), cx)
            .text_small()
            .font_family(cx.theme().mono_font_family.clone())
    });
    h_flex()
        .id(("message", place))
        .test_support()
        .flex_row_dir(cx)
        .w_full()
        .items_start()
        .gap_2()
        .child(
            div()
                .id("weight")
                .aria_label(weight)
                .role(gpui_kit::Role::Image)
                .child(mark(icon).text_color(colour)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(heading("message", one.message.to_string()).font_normal())
                .when_some(where_it_is, ParentElement::child),
        )
        .into_any_element()
}
