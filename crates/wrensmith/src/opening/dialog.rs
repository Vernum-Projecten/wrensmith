// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The dialog of a folder that is being opened. It is one dialog from the look to the answer,
//! so nothing jumps, and Escape always leaves without a change.

use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::dialog::DialogId;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::radio::{Radio, RadioGroup};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Sizable, WindowExt, h_flex, v_flex};
use gpui_kit::{
    AnyElement, AnyWindowHandle, App, AppContext, Context, Entity, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, Styled, Subscription, Window, canvas, div,
};
use wrensmith_project::Foreign;

use super::refusal::{Refusal, Way};
use super::{Now, Opening, Stage, choose_folder, game_words, git, question};
use crate::language::Text;
use crate::layouts::give_back;
use crate::pieces::{WithTip, button, muted, text};
use crate::theme::{TextSizes, scaled};
use crate::window::reading;
use crate::{home, projects};
use wrensmith_project::trust::AnswerLasts;

/// The guide of Bevy for a game that goes to a newer version.
const MIGRATION: &str = "https://bevy.org/learn/migration-guides/introduction/";

/// Opens the dialog in the window that the question is about, or else in the start screen. The
/// window of another project never asks about this one.
pub(super) fn open(opening: Entity<Opening>, number: u64, cx: &mut App) {
    cx.defer(move |cx| {
        let Some(now) = needs_dialog(&opening, number, cx) else {
            return;
        };
        let into = now
            .request
            .into
            .clone()
            .and_then(|project| project.upgrade());
        let window = into
            .and_then(|project| projects::the(cx).read(cx).window_of(&project))
            .or_else(|| home::window(cx));
        if let Some(window) = window {
            open_in(window, &opening, number, cx);
        } else {
            // It goes again with the question, when a project was open before.
            let goes_again = projects::the(cx).read(cx).open_count() > 0;
            opening.update(cx, |opening, _| opening.closes_home |= goes_again);
            home::show_then(
                home::Page::Projects,
                move |cx| {
                    if let Some(window) = home::window(cx) {
                        open_in(window, &opening, number, cx);
                    }
                },
                cx,
            );
        }
    });
}

/// Returns what is being opened, when it is still this one and has no dialog.
fn needs_dialog<'a>(opening: &Entity<Opening>, number: u64, cx: &'a App) -> Option<&'a Now> {
    let now = opening.read(cx).asks(number)?;
    now.dialog.is_none().then_some(now)
}

fn open_in(window: AnyWindowHandle, opening: &Entity<Opening>, number: u64, cx: &mut App) {
    // While the window came, another call opened the dialog, or the person cancelled.
    let Some(now) = needs_dialog(opening, number, cx) else {
        return;
    };
    let is_in_another_app = now.began_in_front && cx.active_window().is_none();
    let this = opening.clone();
    let shown = window.update(cx, |_, window, cx| {
        if is_in_another_app {
            window.request_attention();
        } else {
            window.activate_window();
        }
        let before = window.focused(cx);
        let body = cx.new(|cx| Body {
            _changes: cx.observe(&this, |_, _, cx| cx.notify()),
            opening: this.clone(),
            number,
        });
        let buttons = cx.new(|cx| Buttons {
            _changes: cx.observe(&this, |_, _, cx| cx.notify()),
            opening: this.clone(),
            number,
        });
        let back = give_back(before);
        let back = std::rc::Rc::new(back);
        let opening = this.clone();
        window.open_dialog(cx, move |dialog, window, cx| {
            opening.update(cx, |opening, cx| {
                if let Some(now) = opening.asks(number)
                    && opening.needs_focus
                {
                    now.safe.focus(window, cx);
                    opening.needs_focus = false;
                }
            });
            let title = opening.read(cx).asks(number).map_or_default(title);
            let (opening, back) = (opening.clone(), std::rc::Rc::clone(&back));
            dialog
                .title(title)
                .width(scaled(560., cx))
                .content({
                    let body = body.clone();
                    move |content, _, _| content.min_h_0().overflow_hidden().child(body.clone())
                })
                .footer(buttons.clone())
                // The buttons say what they do. Enter elsewhere in the dialog agrees to nothing.
                .on_ok(|_, _, _| false)
                .on_close(move |event, window, cx| {
                    back(event, window, cx);
                    let opening = opening.clone();
                    cx.defer(move |cx| {
                        opening.update(cx, |opening, cx| opening.cancel(number, cx));
                    });
                })
        })
    });
    if let Ok(dialog) = shown {
        opening.update(cx, |opening, _| {
            if let Some(now) = opening.at(number) {
                now.dialog = Some((window, dialog));
            }
        });
    }
}

/// Closes the dialog after the answer.
pub(super) fn close(window: AnyWindowHandle, dialog: DialogId, cx: &mut App) {
    cx.defer(move |cx| {
        // NOTE: no specification governs this: our own design. A window that closed took the
        // dialog with it.
        drop(window.update(cx, |_, window, cx| window.close_dialog_by_id(dialog, cx)));
    });
}

/// Returns the name of the folder, as the screen may show it.
fn name(now: &Now) -> SharedString {
    let folder = &now.request.folder;
    let name = folder.file_name().unwrap_or(folder.as_os_str());
    Foreign::from(name.to_string_lossy().into_owned())
        .to_string()
        .into()
}

fn title(now: &Now) -> SharedString {
    match &now.stage {
        Stage::Looking => Text::new("opening.title.looking").with(&[("name", &name(now))]),
        Stage::Refused(refusal) => refusal.title(&name(now)),
        Stage::Choose { .. } => Text::new("opening.title.several").with(&[("name", &name(now))]),
        Stage::Ask(asked) => {
            Text::new("trust.title").with(&[("name", &asked.game.title.to_string())])
        }
        Stage::AskGit(asked) => git::title(asked),
    }
}

/// The part between the title and the buttons. It scrolls when there is little room.
struct Body {
    opening: Entity<Opening>,
    number: u64,
    _changes: Subscription,
}

impl Render for Body {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let opening = self.opening.read(cx);
        let scroll = opening.scroll.clone();
        let mut parts = opening
            .asks(self.number)
            .map_or_else(Vec::new, |now| parts(now, &self.opening, cx));
        parts.extend(waiting(opening, cx));
        reading::scrolls_with_keys(v_flex(), &scroll)
            .min_h_0()
            .w_full()
            .text_normal()
            .child(reading::text("opening", &scroll, parts))
    }
}

/// Says that other folders wait for this one, so that nobody thinks that they are lost.
fn waiting(opening: &Opening, cx: &App) -> Option<AnyElement> {
    let first = opening.waiting.front()?;
    let count = u64::try_from(opening.waiting.len()).unwrap_or(u64::MAX);
    let name = first.folder.file_name().unwrap_or(first.folder.as_os_str());
    let name = Foreign::<String>::from(&*name.to_string_lossy()).to_string();
    let words = Text::new("opening.waiting").count(count, &[("name", &name)]);
    Some(muted("waiting", words, cx).into_any_element())
}

fn parts(now: &Now, opening: &Entity<Opening>, cx: &App) -> Vec<AnyElement> {
    match &now.stage {
        Stage::Looking => vec![
            h_flex()
                .flex_row_dir(cx)
                .gap_3()
                .child(Spinner::new().small())
                .child(text("what", Text::new("opening.looking")))
                .into_any_element(),
        ],
        Stage::Refused(refusal) => {
            let folder = projects::folder_words(&now.request.folder, cx);
            let has_folder = !folder.is_empty();
            let mut parts = vec![text("what", refusal.text(cx)).into_any_element()];
            parts.extend(has_folder.then(|| muted("folder", folder, cx).into_any_element()));
            parts
        }
        Stage::Choose { look, chosen } => {
            let games = look.games.iter().enumerate().map(|(place, game)| {
                let (name, folder) = game_words(game);
                let label =
                    Text::new("opening.game_in").with(&[("name", &name), ("folder", &folder)]);
                Radio::new(("game", place)).label(label)
            });
            let this = opening.clone();
            vec![
                text("what", Text::new("opening.several")).into_any_element(),
                RadioGroup::vertical("games")
                    // The box around it would cut off the ring of the focus.
                    .p_1()
                    .selected_index(Some(*chosen))
                    .children(games)
                    .on_change(move |place, _, cx| {
                        this.update(cx, |opening, cx| {
                            if let Some(Now {
                                stage: Stage::Choose { chosen, .. },
                                ..
                            }) = &mut opening.now
                            {
                                *chosen = *place;
                                cx.notify();
                            }
                        });
                    })
                    .into_any_element(),
            ]
        }
        Stage::Ask(asked) => question::parts(asked, &now.open_rows, opening, cx),
        Stage::AskGit(asked) => {
            let pages = now.open_rows.get(&question::Row::GitAlone).copied();
            git::parts(asked, pages.unwrap_or(1), opening, cx)
        }
    }
}

struct Buttons {
    opening: Entity<Opening>,
    number: u64,
    _changes: Subscription,
}

impl Buttons {
    /// Lets a button do something, once the person could read what it is about.
    fn act(
        &self,
        button: Button,
        act: impl Fn(&mut Opening, &mut Context<Opening>) + 'static,
    ) -> Button {
        let opening = self.opening.clone();
        button.on_click(move |click, _, cx| {
            let now = cx.background_executor().now();
            opening.update(cx, |opening, cx| {
                if opening.takes(click, now) {
                    act(opening, cx);
                }
            });
        })
    }

    /// Returns the buttons from the start to the end. The first one changes nothing.
    fn all(&self, now: &Now, cx: &App) -> Vec<Button> {
        let number = now.number;
        let leaves = match &now.stage {
            Stage::Refused(_) => Text::new("message.close"),
            _ => Text::new("opening.cancel"),
        };
        let opening = self.opening.clone();
        // This one changes nothing, so it never waits.
        let safe = button("cancel", leaves)
            .track_focus(&now.safe)
            .on_click(move |_, _, cx| {
                opening.update(cx, |opening, cx| opening.cancel(number, cx));
            });
        let mut buttons = vec![safe];
        match &now.stage {
            Stage::Looking => {}
            Stage::Refused(refusal) => buttons.extend(self.ways(now, refusal, cx)),
            Stage::Choose { .. } => buttons.push(self.act(
                button("open", Text::new("opening.open")).primary(),
                Opening::choose,
            )),
            Stage::Ask(asked) => {
                let can_last = asked.question.answer_lasts() != AnswerLasts::Never;
                let cannot = !asked.question.unreadable.is_empty() || !can_last;
                if cannot {
                    buttons.push(self.act(
                        button("look-again", Text::new("opening.look_again")),
                        Opening::look_again,
                    ));
                }
                buttons.push(self.act(
                    button("open-without-trust", Text::new("trust.open_without")),
                    Opening::open_without_trust,
                ));
                buttons.push(
                    self.act(
                        button("trust", Text::new("trust.trust"))
                            .primary()
                            .loading(now.is_keeping)
                            .off_because(match (now.is_keeping, cannot) {
                                (true, _) => Some(Text::new("trust.is_keeping")),
                                (false, true) if !can_last => Some(Text::new("trust.lasts.never")),
                                (false, true) => Some(Text::new("trust.unreadable.text")),
                                (false, false) => None,
                            }),
                        Opening::trust,
                    ),
                );
            }
            Stage::AskGit(asked) => {
                if git::can_be_allowed(asked) {
                    buttons.push(
                        self.act(
                            button("allow-git", Text::new("trust.git.allow"))
                                .primary()
                                .loading(now.is_keeping)
                                .off_because(now.is_keeping.then(|| Text::new("trust.is_keeping"))),
                            Opening::allow_git,
                        ),
                    );
                } else {
                    buttons.push(self.act(
                        button("look-again", Text::new("opening.look_again")).primary(),
                        Opening::look_again,
                    ));
                }
            }
        }
        buttons
    }

    fn ways(&self, now: &Now, refusal: &Refusal, cx: &App) -> Vec<Button> {
        let folder = now.request.folder.clone();
        let is_listed = projects::is_listed(&folder, cx);
        let forget = (is_listed && refusal.can_be_forgotten()).then(|| {
            self.act(
                button("forget", Text::new("projects.remove")),
                move |opening, cx| {
                    let folder = folder.clone();
                    projects::the(cx).update(cx, |projects, cx| projects.forget(folder, cx));
                    opening.finish(cx);
                },
            )
        });
        let way = refusal.way().map(|(name, way)| {
            self.act(
                button("way", name).primary(),
                move |opening, cx| match &way {
                    Way::Open(folder) => opening.open_instead(folder.clone(), cx),
                    Way::LookAgain => opening.look_again(cx),
                    Way::HowToMove => wrensmith_ui_open::open_page(MIGRATION, cx),
                    Way::Choose => {
                        opening.finish(cx);
                        cx.defer(choose_folder);
                    }
                },
            )
        });
        forget.into_iter().chain(way).collect()
    }
}

impl Render for Buttons {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let opening = self.opening.read(cx);
        let scroll = opening.scroll.clone();
        let buttons = opening
            .asks(self.number)
            .map_or_else(Vec::new, |now| self.all(now, cx));
        let is_keeping = opening.asks(self.number).is_some_and(|now| now.is_keeping);
        let (pressed, seen) = (self.opening.clone(), self.opening.clone());
        let number = self.number;
        // Only what was painted can be read, so a window that hangs does not count.
        let seen = canvas(
            |_, _, _| {},
            move |_, (), _, cx| {
                let now = cx.background_executor().now();
                seen.update(cx, |opening, _| opening.is_seen(number, now));
            },
        );
        // The focus starts on a button, and the arrow keys still scroll the text above it.
        reading::scrolls_with_keys(div(), &scroll).child(
            h_flex()
                .id("buttons")
                .test_support()
                .flex_row_dir(cx)
                .flex_wrap()
                .justify_flex_end()
                .gap_2()
                .capture_any_mouse_down(move |_, _, cx| {
                    let now = cx.background_executor().now();
                    pressed.update(cx, |opening, _| opening.is_pressed(now));
                })
                .children(is_keeping.then(|| {
                    LiveRegion::new("is-keeping", Text::new("trust.is_keeping")).min_w_0()
                }))
                .children(buttons)
                .child(seen.absolute().size_0()),
        )
    }
}
