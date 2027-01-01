// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The build on the page of a project, in each of its stages.

use std::path::PathBuf;

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::clipboard::Clipboard;
use gpui_kit::component::label::Label;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::progress::Progress;
use gpui_kit::component::{ActiveTheme, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, rems,
};
use wrensmith_build::Failure;
use wrensmith_project::Foreign;
use wrensmith_project::settings::ProgramPlace;
use wrensmith_project::trust::TrustEnded;

use super::build::{Running, Stage, Why};
use super::page::Page;
use super::words::{self, Way};
use super::{BuildGame, Project, RunGame, ShowProjectFolder, StopBuild, StopGame, problems};
use crate::computer::{self, Row, ShowComputer};
use crate::editor_settings::EditorSettings;
use crate::language::Text;
use crate::pieces::{WithTip, at_start, button, button_with_icon, card, command, muted, text};
use crate::preferences;
use crate::theme::TextSizes;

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
            Stage::NotTrusted(why) => Self::not_trusted(*why, cx),
            Stage::Checking => checking(project, cx),
            Stage::PartsMissing => parts_missing(project, cx),
            Stage::Building(running) => building(project, running, cx),
            Stage::Built => built(project, cx),
            Stage::Playing(_) => playing_now(project.why_not(&StopGame), cx),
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
            Stage::Unheard => {
                let title = Text::new("build.title.unheard");
                self.failed(
                    title,
                    Text::new("build.unheard").into(),
                    Way::BuildAgain,
                    cx,
                )
            }
            // Without words of Cargo there are no details to point to.
            Stage::Failed(Failure::Other) if project.build.details.raw().trim().is_empty() => {
                let what = Text::new("build.failed.silent").into();
                self.failed(Text::new("build.title.failed"), what, Way::BuildAgain, cx)
            }
            Stage::Failed(failure) => {
                let (what, way) = words::failure(failure);
                self.failed(Text::new("build.title.failed"), what, way, cx)
            }
            Stage::NotStarted(why) => {
                let (what, way) = words::not_started(why);
                self.failed(Text::new("build.title.not_started"), what, way, cx)
            }
            Stage::CutOff(at_work, why) => {
                let (what, way) = words::not_started(&Why::Gone(*why));
                self.failed(words::cut_off(*at_work), what, way, cx)
            }
        };
        let has_details = !project.build.details.raw().trim().is_empty();
        let shows_details = project.build.shows_details;
        if has_details {
            let name = if shows_details {
                Text::new("build.hide_details")
            } else {
                Text::new("build.show_details")
            };
            let details = button_with_icon("details", IconName::SquareTerminal, name, cx).on_click(
                cx.listener(|this, _, _, cx| {
                    this.project.update(cx, |project, cx| {
                        project.build.shows_details = !project.build.shows_details;
                        cx.notify();
                    });
                }),
            );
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

    fn not_trusted(why: Option<TrustEnded>, cx: &Context<Self>) -> Parts {
        let what = why.map_or(Text::new("build.not_trusted"), words::trust_ended);
        Parts {
            title: Text::new("build.title.not_trusted"),
            middle: vec![text("what", what).into_any_element()],
            buttons: vec![
                Self::ask_again("ask-about-trust", Text::new("build.ask_about_trust"), cx)
                    .primary(),
                show_folder(cx),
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
        middle.extend(counts(project, cx));
        // Another program in its place gives these ends, and says nothing that helps.
        let is_strange = matches!(
            project.stage(),
            Stage::Unheard | Stage::Failed(Failure::Other)
        );
        let chosen = is_strange.then(|| chosen_cargo(cx)).flatten();
        let has_chosen = chosen.is_some();
        middle.extend(chosen.map(|words| text("chosen-cargo", words).into_any_element()));
        let mut buttons = match way {
            Way::BuildAgain => vec![build_again(cx).primary()],
            Way::BuildOrDecide => vec![
                build_again(cx).primary(),
                Self::ask_again("ask-about-trust", Text::new("build.ask_about_trust"), cx),
            ],
            Way::RunAgain => vec![
                run_game(Text::new("game.run_again"), cx).primary(),
                build_again(cx),
            ],
            Way::ShowComputer => vec![
                button("show-computer", Text::new("build.show_computer"))
                    .primary()
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(ShowComputer), cx)),
                build_again(cx),
            ],
        };
        buttons.extend(has_chosen.then(|| open_settings(cx)));
        buttons.extend(show_problems(project, cx));
        buttons.push(show_folder(cx));
        Parts {
            title,
            middle,
            buttons,
        }
    }

    /// Shows the last lines that Cargo wrote, and copies all that are kept.
    fn words_of_cargo(&self, cx: &App) -> AnyElement {
        let project = self.project.read(cx);
        let all = project.build.details.with_its_lines();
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

fn build_again(cx: &App) -> Button {
    button_with_icon(
        "build-again",
        IconName::RefreshCw,
        Text::new("build.again"),
        cx,
    )
    .on_click(|_, window, cx| window.dispatch_action(Box::new(BuildGame), cx))
}

fn show_folder(cx: &App) -> Button {
    button_with_icon(
        "show-folder",
        IconName::FolderOpen,
        Text::new("project.show_folder"),
        cx,
    )
    .on_click(|_, window, cx| window.dispatch_action(Box::new(ShowProjectFolder), cx))
}

/// The button is off while the build stops, and then there is a reason.
fn stop(reason: Option<Text>, cx: &App) -> Button {
    let name = if reason.is_some() {
        Text::new("build.stopping")
    } else {
        Text::new("build.stop")
    };
    button_with_icon("stop", IconName::Square, name, cx)
        .off_because(reason)
        .on_click(|_, window, cx| window.dispatch_action(Box::new(StopBuild), cx))
}

fn bar(value: Option<f32>) -> AnyElement {
    Progress::new("progress")
        .loading(value.is_none())
        .value(value.unwrap_or_default())
        .accessibility_label(Text::new("build.progress"))
        .into_any_element()
}

fn checking(project: &Project, cx: &App) -> Parts {
    let waits_for = project.computer.read(cx).waits_for();
    let mut middle = vec![
        bar(None),
        muted("step", Text::new("build.checking"), cx).into_any_element(),
    ];
    middle.extend(waits_for.map(|words| {
        let words = LiveRegion::new("waits-for-words", words).w_full();
        let place = div().id("waits-for").test_support().w_full();
        place.child(words).into_any_element()
    }));
    Parts {
        title: Text::new("build.title.checking"),
        middle,
        buttons: vec![stop(None, cx)],
    }
}

/// Names the Cargo that the person chose, when it is not the usual one.
fn chosen_cargo(cx: &App) -> Option<SharedString> {
    let ProgramPlace::At(file) = preferences::current(cx).cargo else {
        return None;
    };
    let file = Foreign::<PathBuf>::from(file.to_path()).to_string();
    Some(Text::new("build.chosen_cargo").with(&[("file", &file)]))
}

fn open_settings(cx: &App) -> Button {
    let name = Text::new("build.open_settings");
    button_with_icon("open-settings", IconName::Settings2, name, cx)
        .on_click(|_, window, cx| window.dispatch_action(Box::new(EditorSettings), cx))
}

/// What a build waits for.
#[derive(Debug, PartialEq, Eq)]
enum Lack {
    /// The last tool was just found, and the build begins when the other answers are there too.
    Nothing,
    /// Only a file that the person chose is gone, so nothing has to be installed.
    Chosen,
    /// The app did not see it, and it can be there all the same.
    NotSeen,
    Missing,
}

impl Lack {
    fn of(missing: &[&Row]) -> Self {
        if missing.is_empty() {
            Self::Nothing
        } else if missing.iter().all(|row| row.is_chosen_and_gone()) {
            Self::Chosen
        } else if computer::is_only_not_seen(missing) {
            Self::NotSeen
        } else {
            Self::Missing
        }
    }

    fn title(&self) -> Text {
        match self {
            Self::Nothing => Text::new("build.title.checking"),
            Self::NotSeen => Text::new("build.title.parts_not_seen"),
            Self::Chosen | Self::Missing => Text::new("build.title.parts_missing"),
        }
    }

    fn helps(&self) -> Text {
        match self {
            Self::Nothing => Text::new("build.checking"),
            Self::Chosen => Text::new("build.chosen_is_gone"),
            Self::NotSeen => Text::new("build.parts_not_seen"),
            Self::Missing => Text::new("build.parts_missing"),
        }
    }
}

/// Says in a few words what the build waits for.
pub(super) fn title_of_what_is_missing(project: &Project, cx: &App) -> Text {
    Lack::of(&project.computer.read(cx).missing()).title()
}

/// Says what helps then.
pub(super) fn what_is_missing(project: &Project, cx: &App) -> Text {
    Lack::of(&project.computer.read(cx).missing()).helps()
}

fn parts_missing(project: &Project, cx: &App) -> Parts {
    let missing = project.computer.read(cx).missing();
    let lack = Lack::of(&missing);
    if lack == Lack::Nothing {
        return checking(project, cx);
    }
    let what = lack.helps();
    let doubt = project.computer.read(cx).doubt();
    let rows = computer::rows(missing.into_iter().cloned().collect(), cx);
    let mut middle = vec![text("what", what).into_any_element()];
    middle.extend(doubt.map(|words| computer::warning(words, cx)));
    middle.push(card(cx).children(rows).into_any_element());
    let computer = project.computer.clone();
    let again = Text::new("computer.check_again");
    let again = button_with_icon("check-again", IconName::RefreshCw, again, cx)
        .on_click(move |_, _, cx| computer.update(cx, crate::computer::Computer::check));
    let buttons = if lack == Lack::Chosen {
        vec![open_settings(cx).primary(), again]
    } else {
        vec![again.primary()]
    };
    Parts {
        title: lack.title(),
        middle,
        buttons,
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
    let reason = project.why_not(&StopBuild);
    // A button that is off is no stop for the keyboard, so the page says why too.
    let below = reason.unwrap_or(Text::new("build.go_on"));
    middle.push(muted("go-on", below, cx).into_any_element());
    Parts {
        title,
        middle,
        buttons: vec![stop(reason, cx)],
    }
}

fn built(project: &Project, cx: &App) -> Parts {
    let mut middle = vec![text("what", Text::new("build.built")).into_any_element()];
    if let Some(line) = project.run_command() {
        middle.push(command("run", 0, line, cx));
    }
    middle.extend(counts(project, cx));
    let mut buttons = vec![
        run_game(Text::new("game.run"), cx).primary(),
        build_again(cx),
    ];
    buttons.extend(show_problems(project, cx));
    buttons.push(show_folder(cx));
    Parts {
        title: Text::new("build.title.built"),
        middle,
        buttons,
    }
}

fn run_game(name: Text, cx: &App) -> Button {
    button_with_icon("run-game", IconName::Play, name, cx)
        .on_click(|_, window, cx| window.dispatch_action(Box::new(RunGame), cx))
}

fn playing_now(reason: Option<Text>, cx: &App) -> Parts {
    let name = if reason.is_some() {
        Text::new("game.stopping")
    } else {
        Text::new("game.stop")
    };
    Parts {
        title: Text::new("game.title.runs"),
        middle: vec![
            text("what", Text::new("game.runs")).into_any_element(),
            muted(
                "ends",
                reason.unwrap_or(Text::new("game.ends_with_the_window")),
                cx,
            )
            .into_any_element(),
        ],
        buttons: vec![
            button_with_icon("stop-game", IconName::Square, name, cx)
                .off_because(reason)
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
            run_game(Text::new("game.run_again"), cx).primary(),
            build_again(cx),
            show_folder(cx),
        ],
    }
}

fn stopped(cx: &App) -> Parts {
    Parts {
        title: Text::new("build.title.stopped"),
        middle: vec![muted("what", Text::new("build.stopped"), cx).into_any_element()],
        buttons: vec![
            button_with_icon(
                "build-again",
                IconName::Play,
                Text::new("build.go_on_building"),
                cx,
            )
            .primary()
            .on_click(|_, window, cx| window.dispatch_action(Box::new(BuildGame), cx)),
            show_folder(cx),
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

/// Goes to the messages of the compiler, when there are any.
fn show_problems(project: &Project, cx: &App) -> Option<Button> {
    let has_some = !project.build.messages.is_empty();
    has_some.then(|| {
        button_with_icon(
            "show-problems",
            IconName::TriangleAlert,
            Text::new("problems.show"),
            cx,
        )
        .on_click(|_, window, cx| window.dispatch_action(Box::new(problems::open()), cx))
    })
}

/// Says how much the compiler has to say. The panel with the problems has it all.
fn counts(project: &Project, cx: &App) -> Option<AnyElement> {
    let told = &project.build;
    if told.messages.is_empty() {
        return None;
    }
    let count = |id, words: Text, number| text(id, words.count(number, &[]));
    let mut lines = Vec::new();
    if told.errors > 0 {
        lines.push(count("errors", Text::new("problems.errors"), told.errors));
    }
    if told.warnings > 0 {
        let words = Text::new("problems.warnings");
        lines.push(count("warnings", words, told.warnings));
    }
    Some(
        v_flex()
            .id("counts")
            .test_support()
            .w_full()
            .gap_2()
            .children(lines.into_iter().map(|line| at_start(line, cx)))
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use wrensmith_build::computer::{Checked, Part, State, WhyUnknown};

    use super::{Lack, Row};

    fn row(state: State) -> Row {
        Row {
            part: Part::Rust,
            found: Some(Checked {
                part: Part::Rust,
                state,
                help: Vec::new(),
            }),
            is_checking: false,
        }
    }

    /// While the computer is checked again, there is a moment in which nothing is missing any more.
    #[test]
    fn a_card_without_a_tool_on_it_says_nothing_about_a_missing_one() {
        assert_eq!(Lack::of(&[]), Lack::Nothing);
    }

    #[test]
    fn one_tool_that_is_surely_missing_decides_for_the_others() {
        let chosen = row(State::Unknown(WhyUnknown::ChosenDoesNotStart(
            "/gone/cargo".into(),
        )));
        let not_seen = row(State::NotSeen(Vec::new()));
        let missing = row(State::Missing(Vec::new()));
        assert_eq!(Lack::of(&[&chosen]), Lack::Chosen);
        assert_eq!(Lack::of(&[&not_seen, &not_seen]), Lack::NotSeen);
        for other in [&chosen, &not_seen] {
            assert_eq!(Lack::of(&[other, &missing]), Lack::Missing);
        }
        assert_eq!(Lack::of(&[&chosen, &not_seen]), Lack::Missing);
    }
}
