// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The question before a part that needs more than itself: a camera, a feature of Bevy, a line in the code or
//! another computer.

use std::cell::{Cell, RefCell};
use std::iter;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::radio::{Radio, RadioGroup};
use gpui_kit::component::{ActiveTheme, WindowExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, Div, Entity, InteractiveElement, IntoElement, ParentElement, Role,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, div,
};
use semver::Version;
use wrensmith_link::message::{SceneEdit, ThingNumber};
use wrensmith_project::features::ByHand;

use super::manifest::Needs;
use super::missing::Missing;
use super::{Adding, Cameras, Target, What, add, cameras};
use crate::language::Text;
use crate::layouts::give_back;
use crate::pieces::{
    self, WithTip, button, button_with_icon, card, command, heading, mark, muted, text,
};
use crate::project::{Project, library};
use crate::scenes::add as things;
use crate::theme::scaled;
use crate::window::reading;

/// What a question knows of the cameras in the scene.
struct Asks {
    /// Nothing when the part needs none.
    cameras: RefCell<Option<Cameras>>,
    is_adding: Cell<bool>,
    /// Whether what is missing on the things comes too.
    brings_missing: Cell<bool>,
}

impl Asks {
    /// Returns what gets the part, and what is missing there.
    fn who(
        &self,
        adding: &Adding,
        target: &Target,
        chosen: usize,
    ) -> (Vec<ThingNumber>, Option<Missing>) {
        // The sky knows its own things.
        let What::Part(kind, part) = adding.what else {
            return (Vec::new(), None);
        };
        let cameras = self.cameras.borrow();
        let Some(cameras) = cameras.as_ref() else {
            return (
                target.chosen.getting(kind, part),
                target.chosen.missing(kind, part),
            );
        };
        let camera = cameras.free.get(chosen);
        let missing = camera.and_then(|it| Missing::of(kind, [(vec![it.thing], &it.has)]));
        (camera.map(|it| it.thing).into_iter().collect(), missing)
    }
}

/// Shows what comes with a part. With `cameras`, one of them gets it.
pub(super) fn ask(
    adding: Adding,
    target: Target,
    cameras: Option<Cameras>,
    window: &mut Window,
    cx: &mut App,
) {
    if let Needs::NewerLibrary { from, to } = &adding.needs {
        return ask_for_the_library(&adding.name(), &target.project, [from, to], window, cx);
    }
    let before = window.focused(cx);
    let (focus, reads, is_new) = (cx.focus_handle(), cx.focus_handle(), Cell::new(true));
    let scroll = ScrollHandle::default();
    let chosen = Rc::new(Cell::new(0));
    let asks = Rc::new(Asks {
        cameras: RefCell::new(cameras),
        is_adding: Cell::new(false),
        brings_missing: Cell::new(true),
    });
    window.open_dialog(cx, move |dialog, window, cx| {
        // With little room the buttons stand below the words, so that a person passes the change first.
        let is_low = window.viewport_size().height < window.rem_size() * super::LOW;
        if is_new.replace(false) {
            let first = if is_low { &reads } else { &focus };
            first.focus(window, cx);
        }
        let why_not = asks.cameras.borrow().as_ref().and_then(no_camera);
        let yes = match adding.what {
            What::File(..) => Text::new("add_component.ask.use"),
            _ => Text::new("add_component.ask.add"),
        };
        let adds = button("add-it", yes)
            .primary()
            .off_because(why_not)
            .track_focus(&focus)
            .on_click({
                let (adding, target) = (adding.clone(), target.clone());
                let (asks, chosen) = (Rc::clone(&asks), Rc::clone(&chosen));
                move |_, window, cx| {
                    window.close_dialog(cx);
                    let (things, missing) = asks.who(&adding, &target, chosen.get());
                    let missing =
                        missing.filter(|it| asks.brings_missing.get() && it.can_come(&target));
                    let (adding, target) = (adding.clone(), target.clone());
                    let change = match adding.what {
                        What::File(..) => super::begins_with_a_file(&target, cx),
                        _ => super::begins(&target, cx),
                    };
                    cx.spawn(async move |cx| {
                        add(adding, &target, things, missing, change, cx).await;
                    })
                    .detach();
                }
            });
        let cancel = button("cancel", Text::new("opening.cancel"))
            .on_click(|_, window, cx| window.close_dialog(cx));
        let buttons = DialogFooter::new()
            .flex_row_dir(cx)
            .flex_wrap()
            .child(cancel)
            .child(adds);
        let camera = which_camera(&asks, adding.kind(), &target, &chosen, cx);
        let (_, missing) = asks.who(&adding, &target, chosen.get());
        let missing = missing.map(|it| what_is_missing(&it, &asks, &target));
        let mut parts = parts(&adding, &target, [camera, missing], cx);
        let footer = if is_low {
            parts.push(buttons.into_any_element());
            None
        } else {
            Some(buttons)
        };
        let words = reading::scrolls_with_keys(v_flex(), &scroll)
            .id("add-component-question")
            .test_support()
            .track_focus(&reads)
            .min_h_0()
            .w_full()
            // As much as the design has below the title.
            .pt_2()
            .child(reading::text("question-words", &scroll, parts));
        let words = Cell::new(Some(words));
        let title = match adding.what {
            What::File(..) => Text::new("add_component.ask.title_of_file"),
            _ => Text::new("add_component.ask.title"),
        };
        dialog
            .title(title.with(&[("name", &adding.name())]))
            .width(scaled(560., cx))
            .content(move |content, _, _| {
                content.min_h_0().overflow_hidden().children(words.take())
            })
            .when_some(footer, |dialog, buttons| {
                dialog.footer(reading::scrolls_with_keys(div(), &scroll).child(buttons))
            })
            // Enter on a button presses it. Elsewhere it does nothing.
            .on_ok(|_, _, _| false)
            .on_close(give_back(before.clone()))
    });
}

/// Leads to the question about the newer library, because the game cannot read the part with the one that it has.
fn ask_for_the_library(
    name: &SharedString,
    project: &Entity<Project>,
    [from, to]: [&Version; 2],
    window: &mut Window,
    cx: &mut App,
) {
    // Another program can have changed the line a moment ago.
    project.update(cx, Project::look_at_the_library);
    let before = window.focused(cx);
    let (focus, is_new) = (cx.focus_handle(), Cell::new(true));
    let title = Text::new("add_component.ask.title").with(&[("name", name)]);
    let (project, from, to) = (project.clone(), from.to_string(), to.to_string());
    let older = Text::new("library.older").with(&[("from", &from), ("to", &to)]);
    window.open_dialog(cx, move |dialog, window, cx| {
        if is_new.replace(false) {
            focus.focus(window, cx);
        }
        let cancel = button("cancel", Text::new("opening.cancel"))
            .on_click(|_, window, cx| window.close_dialog(cx));
        let sees = button("see-the-library", Text::new("library.see"))
            .primary()
            .track_focus(&focus)
            .on_click({
                let project = project.clone();
                move |_, window, cx| {
                    let project = project.clone();
                    // It gives the focus back, and after that the other question can take it.
                    window.close_dialog(cx);
                    window.defer(cx, move |window, cx| library::ask(&project, window, cx));
                }
            });
        let words = v_flex()
            .gap_2()
            .child(text("older-library", older.clone()))
            .child(text("first", Text::new("add_component.ask.library_first")));
        dialog
            .title(title.clone())
            .width(scaled(560., cx))
            .child(words)
            .footer(
                DialogFooter::new()
                    .flex_row_dir(cx)
                    .flex_wrap()
                    .child(cancel)
                    .child(sees),
            )
            .on_ok(|_, _, _| false)
            .on_close(give_back(before.clone()))
    });
}

/// Returns everything that a person reads before the part comes.
fn parts(
    adding: &Adding,
    target: &Target,
    [camera, missing]: [Option<Div>; 2],
    cx: &App,
) -> Vec<AnyElement> {
    let changes = features(adding, cx);
    let What::Part(kind, part) = adding.what else {
        let words = match &adding.what {
            What::File(..) => Text::new("add_component.ask.file"),
            What::Sky(edits)
                if edits
                    .iter()
                    .any(|edit| matches!(edit, SceneEdit::Add { .. })) =>
            {
                Text::new("add_component.sky.comes")
            }
            _ => Text::new("add_component.sky.needs"),
        };
        let words = text("sky", words);
        return in_room([Some(v_flex().child(words)), changes]);
    };
    let who_not = target.chosen.who_not(kind, part);
    let computer = part.computer().map(|say| {
        let words = v_flex()
            .flex_1()
            .min_w_0()
            .child(heading("computer", Text::new("add_component.ask.computer")))
            .child(text("computer-needs", say));
        let mark = mark(IconName::TriangleAlert).text_color(cx.theme().warning);
        let row = h_flex().flex_row_dir(cx).items_start().gap_3();
        card(cx).p_3().child(row.child(mark).child(words))
    });
    let before = part.before.as_deref().map(|before| {
        v_flex()
            .gap_1()
            .child(heading("first", Text::new("add_component.ask.first")))
            .child(text("before", before.replace('`', "")))
    });
    let code = (!part.code.is_empty()).then(|| {
        let lines = part.code.iter().enumerate();
        v_flex()
            .gap_2()
            .child(text("code", Text::new("add_component.ask.code")))
            .children(lines.map(|(row, line)| command("code-line", row, line.clone(), cx)))
    });
    let who_not = who_not.map(|words| v_flex().child(text("who-not", words)));
    let only_in_game = super::is_only_in_game(kind, part).then(|| {
        let words = Text::new("add_component.only_in_game");
        v_flex().child(text("only-in-game", words))
    });
    in_room([
        camera,
        missing,
        who_not,
        only_in_game,
        computer,
        before,
        changes,
        code,
    ])
}

/// Leaves room between two subjects, and more than between the lines of one.
fn in_room(parts: impl IntoIterator<Item = Option<Div>>) -> Vec<AnyElement> {
    let all = parts.into_iter().flatten();
    all.map(|part| part.flex_shrink_0().pb_2().into_any_element())
        .collect()
}

/// Shows what changes in the `Cargo.toml` of the game, or what a person does there.
fn features(adding: &Adding, cx: &App) -> Option<Div> {
    let part = v_flex().gap_2();
    Some(match &adding.needs {
        Needs::Nothing | Needs::NewerLibrary { .. } => return None,
        Needs::Change(change) => part
            .child(text("feature", Text::new("add_component.ask.feature")))
            .child(pieces::change(change, cx)),
        Needs::ByHand(lines) => {
            let lines = lines.iter().enumerate();
            part.children(lines.flat_map(|(row, line)| by_hand(row, line, cx)))
        }
    })
}

fn by_hand(row: usize, line: &ByHand, cx: &App) -> Vec<AnyElement> {
    let (words, line) = match line {
        ByHand::Add { of, features } => (
            Text::new("add_component.ask.feature_by_hand").into(),
            Some(format!("cargo add {of} --features {}", features.join(","))),
        ),
        ByHand::Line { of, features } => {
            let words = Text::new("add_component.ask.line_by_hand");
            let features = features.join(", ");
            (words.with(&[("crate", of), ("features", &features)]), None)
        }
        ByHand::Library { features, ours } => {
            let words = Text::new("add_component.ask.library_by_hand");
            let words = words.with(&[("features", &features.join(", "))]);
            (words, Some(ours.clone()))
        }
    };
    let words = text(("by-hand", row), words).into_any_element();
    let line = line.map(|line| command("feature-line", row, line, cx));
    iter::once(words).chain(line).collect()
}

/// Says what the part belongs on, and offers to add what is missing for that.
fn what_is_missing(missing: &Missing, asks: &Rc<Asks>, target: &Target) -> Div {
    let part = v_flex().gap_2().child(text("belongs-on", missing.says()));
    let Some(names) = missing.names(target) else {
        return part;
    };
    let names = [("parts", names.as_str())];
    if !missing.can_come(target) {
        let words = Text::new("add_component.ask.missing_first").with(&names);
        return part.child(text("missing-first", words));
    }
    let own = Rc::clone(asks);
    part.child(
        Checkbox::new("add-missing")
            .label(Text::new("add_component.ask.add_missing").with(&names))
            .checked(asks.brings_missing.get())
            .on_click(move |is_on: &bool, window, _| {
                own.brings_missing.set(*is_on);
                window.refresh();
            }),
    )
}

/// Adds a camera, and offers it in the question that is still open.
fn add_camera(asks: &Rc<Asks>, kind: &'static str, target: &Target, window: &mut Window, cx: &App) {
    if asks.is_adding.replace(true) {
        return;
    }
    let (asks, target) = (Rc::clone(asks), target.clone());
    window
        .spawn(cx, async move |cx| {
            let (project, scene) = (target.project.clone(), target.scene.clone());
            things::add_camera(project, scene, cx).await;
            let found = cameras(kind, &target, cx).await;
            asks.cameras.replace(Some(found));
            asks.is_adding.set(false);
            // Fails when the window closed in the meantime.
            drop(cx.update(|window, _| window.refresh()));
        })
        .detach();
}

/// Says why no camera can get the part, or nothing when one can.
fn no_camera(cameras: &Cameras) -> Option<Text> {
    let words = if cameras.has_others {
        Text::new("add_component.ask.cameras_have_it")
    } else {
        Text::new("add_component.ask.no_camera")
    };
    cameras.free.is_empty().then_some(words)
}

fn which_camera(
    asks: &Rc<Asks>,
    kind: &'static str,
    target: &Target,
    chosen: &Rc<Cell<usize>>,
    cx: &App,
) -> Option<Div> {
    let all = asks.cameras.borrow();
    let all = all.as_ref()?;
    let part = v_flex().gap_2();
    if let Some(why_not) = no_camera(all) {
        let (own, target) = (Rc::clone(asks), target.clone());
        let adds = button_with_icon(
            "add-camera",
            IconName::Video,
            Text::new("add_component.ask.add_camera"),
            cx,
        )
        .loading(asks.is_adding.get())
        .on_click(move |_, window, cx| {
            add_camera(&own, kind, &target, window, cx);
            window.refresh();
        });
        let words = text("no-camera", why_not);
        return Some(part.items_start().child(words).child(adds));
    }
    let rows = all.free.iter().enumerate().map(|(row, camera)| {
        let name = camera.name.clone();
        let name = name.unwrap_or_else(|| Text::new("add_component.ask.no_name").into());
        Radio::new(("camera", row)).label(name)
    });
    let chosen = Rc::clone(chosen);
    let part = part
        .child(heading(
            "which-camera",
            Text::new("add_component.ask.which_camera"),
        ))
        .child(muted(
            "why-camera",
            Text::new("add_component.ask.why_camera"),
            cx,
        ))
        .child(
            div()
                .id("camera-group")
                .role(Role::Group)
                .aria_label(Text::new("add_component.ask.which_camera"))
                .child(
                    RadioGroup::vertical("cameras")
                        .selected_index(Some(chosen.get()))
                        .children(rows)
                        .on_change(move |row: &usize, window, _| {
                            chosen.set(*row);
                            window.refresh();
                        }),
                ),
        );
    Some(part)
}
