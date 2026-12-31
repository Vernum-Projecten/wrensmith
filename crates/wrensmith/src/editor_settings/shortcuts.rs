// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The page "Shortcuts": every command with its keys, and the question for other ones.

use gpui_kit::assets::IconName;
use gpui_kit::base::actions::{Cancel, Confirm};
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::{ButtonVariant, ButtonVariants};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::label::Label;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::setting::{SettingGroup, SettingItem, SettingPage};
use gpui_kit::component::{ActiveTheme, WindowExt, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, AppContext, Context, Entity, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription,
    Window, div, prelude::FluentBuilder, rems,
};
use wrensmith_project::Foreign;
use wrensmith_project::settings::Shortcut;

use super::key_field::KeyField;
use super::row::warning;
use crate::language::Text;
use crate::layouts::give_back;
use crate::menus::keys::{Command, belong_to_fields};
use crate::menus::{Menus, SYSTEM};
use crate::pieces::{OffBecause, button, button_with_icon, card};
use crate::preferences::{self, Edit, Name, NewKeys, NotUsed};
use crate::theme::{TextSizes, scaled};

/// Makes the page. `find` takes keys, and then only the commands with these keys are there. The
/// search of the window finds them by their name and their menu.
pub(super) fn page(find: &Entity<KeyField>, search: &str, cx: &App) -> SettingPage {
    let commands = cx.global::<Menus>().commands();
    let ids: Vec<_> = commands.iter().map(|command| command.id).collect();
    let words = commands.iter();
    let words: Vec<_> = words
        .flat_map(|command| [command.name.clone(), command.menu.clone()])
        .collect();
    let search = search.trim().to_lowercase();
    let has_name = |command: &Command| {
        let mut words = [&command.name, &command.menu].into_iter();
        words.any(|words| words.to_lowercase().contains(&search))
    };
    let pressed = find.read(cx).pressed().cloned();
    let has_keys = |command: &Command| match &pressed {
        Some(pressed) => command.has(std::slice::from_ref(pressed)),
        None => true,
    };
    let found: Vec<_> = commands
        .into_iter()
        .filter(|command| has_name(command) && has_keys(command))
        .collect();
    let list = SettingItem::render(move |_, _, cx| list(&found, cx));
    let others = preferences::shortcuts_without(&ids, cx);
    let others = (!others.is_empty())
        .then(|| SettingItem::render(move |_, _, cx| without_a_command(&others, cx)));
    SettingPage::new(Text::new("editor_settings.shortcuts"))
        .icon(IconName::Keyboard)
        .group(
            SettingGroup::new()
                .item(tools(find.clone()).keywords(words.clone()))
                .items(others.map(|others| others.keywords(words.clone())))
                .item(list.keywords(words)),
        )
}

/// Shows what is wrong in the file and belongs to no command of the list. No message says it any more.
fn without_a_command(others: &[(Option<String>, NotUsed)], cx: &App) -> AnyElement {
    let rows = others.iter().map(|(name, wrong)| {
        let Some(name) = name.clone() else {
            // Something else stands in the place of all of them.
            let words = Text::new("editor_settings.use_all_ours");
            let ours = button("use-usual", words).on_click(|_, _, cx| {
                preferences::change(Edit::PutBack(Name::Shortcuts), cx);
            });
            let title = Text::new("editor_settings.wrong_table").into();
            return warning(title, wrong, ours, cx);
        };
        let words = Text::new("editor_settings.take_out");
        // Two of them would have one name for a screen reader.
        let shown = Foreign::<String>::from(name.as_str()).to_string();
        let label = Text::new("editor_settings.take_out_name").with(&[("name", &shown)]);
        let out = button("take-out", words)
            .accessibility_label(label)
            .on_click(move |_, _, cx| {
                change([(name.clone(), Shortcut::Ours)], cx);
            });
        let title = Text::new("editor_settings.no_such_command").into();
        warning(title, wrong, out, cx)
    });
    let rows = rows
        .enumerate()
        .map(|(place, row)| div().id(place).w_full().child(row));
    v_flex().w_full().gap_3().children(rows).into_any_element()
}

fn list(found: &[Command], cx: &App) -> AnyElement {
    if found.is_empty() {
        let words = Text::new("editor_settings.nothing_with_keys");
        let muted = cx.theme().muted_foreground;
        return Label::new(words)
            .id("nothing")
            .text_color(muted)
            .into_any_element();
    }
    let rows = found.iter().enumerate().map(|(place, command)| {
        v_flex()
            .px_4()
            .py_2()
            .when(place > 0, |this| {
                this.border_t_1().border_color(cx.theme().border)
            })
            .child(draw(command, cx))
    });
    card(cx).children(rows).into_any_element()
}

/// The field that finds a command by its keys, and the button for all of them.
fn tools(find: Entity<KeyField>) -> SettingItem {
    SettingItem::render(move |_, _, cx| {
        let has_any = preferences::current(cx).is_chosen(Name::Shortcuts)
            || preferences::has_wrong_shortcuts(cx);
        let words = Text::new("editor_settings.put_all_back");
        h_flex()
            .flex_row_dir(cx)
            .flex_wrap()
            .w_full()
            .justify_between()
            .gap_3()
            .child(find.clone())
            .when(has_any, |this| {
                let all = button_with_icon("put-all-back", IconName::Undo2, words, cx);
                this.child(all.on_click(|_, window, cx| ask_about_all(window, cx)))
            })
    })
}

fn draw(command: &Command, cx: &App) -> impl IntoElement + use<> {
    let id = command.id;
    let muted = cx.theme().muted_foreground;
    let wrong = preferences::wrong_keys(id, cx);
    // Wrong ones have a button of their own that takes them away.
    let is_chosen = wrong.is_none() && preferences::current(cx).shortcuts.contains_key(id);
    let source = Text::new("editor_settings.chosen_by_you");
    let name = h_flex()
        .flex_row_dir(cx)
        .flex_wrap()
        .gap_x_2()
        .child(Label::new(command.name.clone()).id("name").min_w_0())
        .when(is_chosen, |this| {
            this.child(Label::new(source).id("source").min_w_0().text_color(muted))
        });
    let menu = Label::new(command.menu.clone()).id("menu").text_small();
    let named = [("name", command.name.as_str())];
    let put_back = is_chosen.then(|| {
        let label = Text::new("editor_settings.put_back_name").with(&named);
        button_with_icon(
            "put-back",
            IconName::Undo2,
            Text::new("editor_settings.put_back"),
            cx,
        )
        .accessibility_label(label)
        .on_click(move |_, _, cx| change([(id.to_owned(), Shortcut::Ours)], cx))
    });
    let to_change = command.clone();
    let other = button("change", Text::new("editor_settings.change"))
        .accessibility_label(Text::new("editor_settings.change_name").with(&named))
        .on_click(move |_, window, cx| ask(to_change.clone(), window, cx));
    // Room for both, so that the keys of all rows stand below each other.
    let buttons = h_flex().flex_row_dir(cx).flex_wrap().justify_end();
    let buttons = buttons.min_w(rems(13.)).gap_3();
    v_flex()
        .id(id)
        .test_support()
        .role(Role::Group)
        .aria_label(command.name.clone())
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
                .child(name.min_w(rems(9.)).flex_1())
                .child(menu.w(rems(6.)).text_color(muted))
                .child(keys(command, cx))
                .child(buttons.children(put_back).child(other)),
        )
        .children(problem(command, wrong, cx))
}

/// Shows the keys, and says them to a screen reader.
fn keys(command: &Command, cx: &App) -> AnyElement {
    let place = h_flex()
        .id("keys-now")
        .test_support()
        .flex_row_dir(cx)
        .gap_2();
    let place = place.flex_wrap().min_w(rems(9.)).role(Role::Label);
    if command.keys.is_empty() {
        let none = SharedString::from(Text::new("editor_settings.no_keys"));
        let muted = cx.theme().muted_foreground;
        let words = Label::new(none).text_color(muted);
        return place.child(words).into_any_element();
    }
    let strokes = command.keys.iter();
    let strokes = strokes.map(|keys| {
        h_flex()
            .gap_1()
            .children(keys.iter().cloned().map(Kbd::new))
    });
    place
        .aria_label(words(&command.keys))
        .children(strokes)
        .into_any_element()
}

fn words(all: &[Vec<gpui_kit::Keystroke>]) -> String {
    let one = |keys: &Vec<_>| keys.iter().map(Kbd::format).collect::<Vec<_>>().join(" ");
    all.iter().map(one).collect::<Vec<_>>().join(", ")
}

/// Shows keys in the file that do not count, or keys that run another command too.
fn problem(command: &Command, wrong: Option<NotUsed>, cx: &App) -> Option<AnyElement> {
    let id = command.id;
    if let Some(wrong) = wrong {
        let title = Text::new("editor_settings.wrong_keys").into();
        let words = Text::new("editor_settings.use_ours");
        let ours = button("use-usual", words).on_click(move |_, _, cx| {
            change([(id.to_owned(), Shortcut::Ours)], cx);
        });
        return Some(warning(title, &wrong, ours, cx));
    }
    let menus = cx.global::<Menus>();
    let mut keys = command.keys.iter();
    let other = keys.find_map(|keys| menus.also_run_by(id, keys).into_iter().next())?;
    let words = Text::new("editor_settings.also_run_by").with(&[("other", &other.name)]);
    let colour = cx.theme().warning;
    Some(
        Label::new(words)
            .id("also")
            .text_color(colour)
            .into_any_element(),
    )
}

fn change(keys: impl IntoIterator<Item = (String, Shortcut)>, cx: &mut App) {
    preferences::change(Edit::Shortcuts(NewKeys::new(keys)), cx);
}

/// The question for the keys of one command.
struct Question {
    command: Command,
    field: Entity<KeyField>,
    _changes: Subscription,
}

impl Question {
    /// Returns the other commands that the pressed keys run now.
    fn others(&self, cx: &App) -> Vec<Command> {
        let pressed = self.field.read(cx).pressed();
        pressed.map_or_else(Vec::new, |pressed| {
            let menus = cx.global::<Menus>();
            menus.taken_from(self.command.id, std::slice::from_ref(pressed))
        })
    }

    /// Returns the change for the pressed keys. The other commands lose them in the same step.
    fn answer(&self, cx: &App) -> Option<Vec<(String, Shortcut)>> {
        let field = self.field.read(cx);
        let (keys, pressed) = (field.keys()?, field.pressed()?);
        let menus = cx.global::<Menus>();
        // It keeps what it has by itself, and only the others change.
        let is_new = !menus.has_by_itself(self.command.id, std::slice::from_ref(pressed));
        let own = is_new.then(|| (self.command.id.to_owned(), Shortcut::Keys(vec![keys])));
        let mut change = Vec::from_iter(own);
        change.extend(self.others(cx).into_iter().map(|other| {
            let left = other.without(std::slice::from_ref(pressed));
            let left: Vec<_> = left.iter().map(|keys| in_the_file(keys)).collect();
            let left = if left.is_empty() {
                Shortcut::None
            } else {
                Shortcut::Keys(left)
            };
            (other.id.to_owned(), left)
        }));
        Some(change)
    }

    /// Says what the pressed keys do.
    fn hint(&self, cx: &App) -> (SharedString, bool) {
        let field = self.field.read(cx);
        if field.is_refused() {
            return (Text::new("editor_settings.keys_refused").into(), true);
        }
        let others = self.others(cx);
        let pressed = field.pressed().map(std::slice::from_ref);
        let Some(other) = others.first() else {
            let in_a_field = pressed.is_some_and(|pressed| belong_to_fields(pressed, cx));
            let words = if in_a_field {
                Text::new("editor_settings.keys_in_fields")
            } else {
                Text::new("editor_settings.keys_hint")
            };
            return (words.into(), in_a_field);
        };
        let has_more = pressed.is_some_and(|pressed| !other.without(pressed).is_empty());
        let words = if others.len() > 1 {
            Text::new("editor_settings.keys_taken_by_more")
        } else if has_more {
            Text::new("editor_settings.keys_taken_one_of_more")
        } else {
            Text::new("editor_settings.keys_taken")
        };
        let names: Vec<_> = others.iter().map(|other| other.name.as_str()).collect();
        (words.with(&[("other", &names.join(", "))]), true)
    }
}

fn in_the_file(keys: &[gpui_kit::Keystroke]) -> String {
    let keys: Vec<_> = keys.iter().map(|key| key.unparse(SYSTEM)).collect();
    keys.join(" ")
}

impl Render for Question {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (hint, is_warning) = self.hint(cx);
        let colour = if is_warning {
            cx.theme().warning
        } else {
            cx.theme().muted_foreground
        };
        v_flex()
            .text_normal()
            .gap_3()
            .child(self.field.clone())
            .child(LiveRegion::new("hint", hint).text_color(colour))
    }
}

/// The buttons of the question. They know which keys were pressed.
struct Answers {
    question: Entity<Question>,
    _changes: Subscription,
}

impl Render for Answers {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let question = self.question.read(cx);
        let has_keys = question.field.read(cx).pressed().is_some();
        let use_them = if question.others(cx).is_empty() {
            Text::new("editor_settings.use_keys")
        } else {
            Text::new("editor_settings.take_keys")
        };
        let id = question.command.id;
        let has_now = !question.command.keys.is_empty();
        DialogFooter::new()
            .flex_wrap()
            .when(has_now, |this| {
                let none = button("no-keys", Text::new("editor_settings.remove_keys"));
                this.child(none.on_click(move |_, window, cx| {
                    change([(id.to_owned(), Shortcut::None)], cx);
                    window.dispatch_action(Box::new(Cancel), cx);
                }))
            })
            .child(
                button("cancel", Text::new("opening.cancel"))
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(Cancel), cx)),
            )
            .child(
                button("take", use_them)
                    .primary()
                    .off_because((!has_keys).then(|| Text::new("editor_settings.press_first")))
                    .on_click(|_, window, cx| {
                        window.dispatch_action(Box::new(Confirm { secondary: false }), cx);
                    }),
            )
    }
}

/// Asks for the keys of a command.
fn ask(command: Command, window: &mut Window, cx: &mut App) {
    let title = Text::new("editor_settings.keys_for").with(&[("name", &command.name)]);
    let field = cx.new(|cx| KeyField::new(Text::new("editor_settings.press_keys"), cx));
    let question = cx.new(|cx| Question {
        command,
        field: field.clone(),
        _changes: cx.observe(&field, |_, _, cx| cx.notify()),
    });
    let answers = cx.new(|cx| Answers {
        question: question.clone(),
        _changes: cx.observe(&question, |_, _, cx| cx.notify()),
    });
    let before = window.focused(cx);
    let is_new = std::cell::Cell::new(true);
    window.open_dialog(cx, move |dialog, window, cx| {
        if is_new.replace(false) {
            field.focus_handle(cx).focus(window, cx);
        }
        let question = question.clone();
        dialog
            .title(title.clone())
            .width(scaled(440., cx))
            .child(question.clone())
            .footer(answers.clone())
            .on_close(give_back(before.clone()))
            .on_ok(move |_, _, cx| {
                let answer = question.read(cx).answer(cx);
                let has_keys = answer.is_some();
                if let Some(answer) = answer.filter(|answer| !answer.is_empty()) {
                    change(answer, cx);
                }
                has_keys
            })
    });
}

/// Asks before every shortcut of the person goes, because nothing brings them back.
fn ask_about_all(window: &mut Window, cx: &mut App) {
    let before = window.focused(cx);
    window.open_alert_dialog(cx, move |alert, _, cx| {
        alert
            .title(SharedString::from(Text::new(
                "editor_settings.all_back_title",
            )))
            .description(SharedString::from(Text::new(
                "editor_settings.all_back_text",
            )))
            .on_close(give_back(before.clone()))
            .width(scaled(400., cx))
            .confirm()
            .ok_text(Text::new("editor_settings.put_all_back"))
            .ok_variant(ButtonVariant::Danger)
            .cancel_text(Text::new("opening.cancel"))
            .on_ok(|_, _, cx| {
                preferences::change(Edit::PutBack(Name::Shortcuts), cx);
                true
            })
    });
}
