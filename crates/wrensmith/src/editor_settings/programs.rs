// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The page "Programs": which Git and which Cargo the app starts.

use std::path::{Path, PathBuf};

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::alert::Alert;
use gpui_kit::component::button::Button;
use gpui_kit::component::group_box::GroupBoxVariant;
use gpui_kit::component::label::Label;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::setting::{SettingGroup, SettingItem, SettingPage};
use gpui_kit::component::{ActiveTheme, StyledExt, WindowExt, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    PathPromptOptions, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Task,
    Window, div, prelude::FluentBuilder, rems,
};
use wrensmith_build::computer::{Part, State, WhyUnknown};
use wrensmith_process::{FindError, Program};
use wrensmith_project::Foreign;
use wrensmith_project::settings::{FullPath, ProgramPlace};

use super::row::{problem, put_back};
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

/// One of the two programs, in a card of its own.
#[derive(Clone, Copy)]
struct Card {
    setting: Name,
    id: &'static str,
    name: Text,
    what: Text,
}

pub(super) fn page(card: GroupBoxVariant, programs: &Entity<Programs>) -> SettingPage {
    let git = Card {
        setting: Name::Git,
        id: "git",
        name: Text::new("editor_settings.git"),
        what: Text::new("editor_settings.git_what"),
    };
    let cargo = Card {
        setting: Name::Cargo,
        id: "cargo",
        name: Text::new("editor_settings.cargo"),
        what: Text::new("editor_settings.cargo_what"),
    };
    let groups = [git, cargo].map(|one| {
        let programs = programs.clone();
        let words = [one.name, one.what].map(SharedString::from);
        let item = SettingItem::render(move |_, _, cx| one.draw(&programs, cx));
        let item = item.keywords(words).id(one.id);
        SettingGroup::new().variant(card).item(item)
    });
    // It is about both, so it stands above them. A search for one of them finds it too.
    let words = Text::new("editor_settings.programs_what");
    let names = [git.name, cargo.name].map(SharedString::from);
    let intro = SettingItem::render(move |_, _, cx| {
        let muted = cx.theme().muted_foreground;
        Label::new(words).id("intro").text_color(muted)
    });
    let intro = intro.keywords(names);
    SettingPage::new(Text::new("editor_settings.programs"))
        .icon(IconName::SquareTerminal)
        .group(SettingGroup::new().item(intro))
        .groups(groups)
}

impl Card {
    fn draw(self, programs: &Entity<Programs>, cx: &mut App) -> AnyElement {
        let facts = Facts::of(self.setting, programs, cx);
        let is_chosen = preferences::current(cx).is_chosen(self.setting);
        let muted = cx.theme().muted_foreground;
        let mono = cx.theme().mono_font_family.clone();
        let source = if is_chosen {
            Some(Text::new("editor_settings.chosen_by_you"))
        } else {
            let is_found = facts.file.is_some();
            is_found.then(|| Text::new("editor_settings.found_by_itself"))
        };
        let file = facts.file.map(|file| {
            let file = Foreign::<PathBuf>::from(file.as_path()).to_string();
            Label::new(file).id("file").font_family(mono).min_w_0()
        });
        let version = facts.version;
        let version = version.map(|it| Label::new(it).id("version").text_color(muted));
        let name = h_flex()
            .flex_row_dir(cx)
            .flex_wrap()
            .gap_x_2()
            .child(Label::new(self.name).id("name").font_semibold())
            .children(version);
        let words = v_flex()
            .flex_1()
            .min_w(rems(12.))
            .gap_1()
            .child(name)
            // Somebody new knows neither of the names.
            .child(Label::new(self.what).id("what").text_color(muted))
            .children(file)
            .children(source.map(|it| Label::new(it).id("source").text_color(muted)))
            .when(facts.runs_on, |this| {
                let words = Text::new("editor_settings.runs_on");
                this.child(Label::new(words).id("runs-on").text_color(muted))
            });
        let put_back = is_chosen.then(|| put_back(self.setting, self.name, cx));
        let buttons = h_flex()
            .flex_row_dir(cx)
            .flex_wrap()
            .gap_3()
            .child(self.choose(programs))
            .children(put_back);
        v_flex()
            .id(self.id)
            .test_support()
            .role(Role::Group)
            .aria_label(self.name)
            .w_full()
            .min_w_0()
            .gap_3()
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .flex_wrap()
                    .w_full()
                    .min_w_0()
                    .gap_3()
                    .child(words)
                    .child(buttons),
            )
            .children(facts.trouble)
            .children(problem(self.setting, cx))
            .into_any_element()
    }

    fn choose(self, programs: &Entity<Programs>) -> Button {
        let programs = programs.clone();
        let name = SharedString::from(self.name);
        let label = Text::new("editor_settings.choose_name").with(&[("name", &name)]);
        button("choose", Text::new("editor_settings.choose"))
            .accessibility_label(label)
            .on_click(move |_, window, cx| {
                programs.update(cx, |it, cx| it.choose(self.setting, window, cx));
            })
    }
}

/// What the card of a program says about it.
struct Facts {
    file: Option<PathBuf>,
    version: Option<SharedString>,
    /// The box with what is wrong.
    trouble: Option<AnyElement>,
    /// Something still runs with the program that counted before.
    runs_on: bool,
}

impl Facts {
    /// Looks at the file, its version, and what is wrong with it.
    fn of(setting: Name, programs: &Entity<Programs>, cx: &mut App) -> Self {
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
        let gone = match &found {
            Found::ChosenIsGone(file) => Some(file.clone()),
            Found::At(_) | Found::Nowhere => None,
        };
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
        let is_gone = chosen
            .as_ref()
            .is_some_and(|chosen| is_gone(chosen, gone.as_deref(), state));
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
        } else if file.is_none() && matches!(state, Some(State::Missing(_) | State::NotSeen(_))) {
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
        let trouble = trouble.map(|trouble: SharedString| {
            let alert = Alert::error("trouble", trouble);
            let alert = match reason {
                Some(reason) => alert.title(reason),
                None => alert,
            };
            let alert = div()
                .id("does-not-work")
                .test_support()
                .w_full()
                .child(alert);
            alert.into_any_element()
        });
        Self {
            file,
            version: words,
            trouble,
            runs_on: runs,
        }
    }
}

/// Whether nobody can start the file that the person chose. Right after a choice the answers are still
/// about the file before it.
fn is_gone(chosen: &Path, gone: Option<&Path>, state: Option<&State>) -> bool {
    let silent = match state {
        Some(State::Unknown(WhyUnknown::ChosenDoesNotStart(file))) => Some(file.as_path()),
        _ => None,
    };
    gone == Some(chosen) || silent == Some(chosen)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use wrensmith_build::computer::{State, WhyUnknown};

    use super::is_gone;

    #[test]
    fn an_answer_about_the_file_before_says_nothing_about_this_one() {
        let (this, before) = (Path::new("/new/git"), Path::new("/old/git"));
        let silent =
            |file: &Path| State::Unknown(WhyUnknown::ChosenDoesNotStart(PathBuf::from(file)));
        assert!(is_gone(this, Some(this), None));
        assert!(!is_gone(this, Some(before), None));
        assert!(is_gone(this, None, Some(&silent(this))));
        assert!(!is_gone(this, None, Some(&silent(before))));
        assert!(!is_gone(this, None, None));
    }
}
