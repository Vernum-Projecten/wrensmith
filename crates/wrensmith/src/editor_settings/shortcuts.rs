// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The page "Shortcuts": every command with its keys, and the question for other ones.

use gpui_kit::assets::IconName;
use gpui_kit::base::actions::{Cancel, Confirm};
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::{Button, ButtonVariant, ButtonVariants};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::label::Label;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::setting::{SettingGroup, SettingItem, SettingPage};
use gpui_kit::component::{ActiveTheme, Icon, Sizable, StyledExt, WindowExt, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, AppContext, Context, Div, Entity, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription,
    Window, div, prelude::FluentBuilder, rems,
};
use wrensmith_project::Foreign;
use wrensmith_project::settings::Shortcut;

use super::key_field::KeyField;
use super::row::warning;
use crate::app;
use crate::language::Text;
use crate::layouts::give_back;
use crate::menus::keys::{Command, belong_to_fields};
use crate::menus::{Menus, SYSTEM};
use crate::panels::documents::DOCUMENT_CONTEXT;
use crate::pieces::{WithIcon, WithTip, beside_words, button, button_with_icon, card};
use crate::preferences::{self, Edit, Name, NewKeys, NotUsed};
use crate::theme::{TextSizes, scaled};

/// The width of the window from which the list has columns, in root sizes.
const WIDE: f32 = 58.;

/// Makes the page. `names` and `find` take a name and keys, and then only the commands that fit
/// both are there. The search of the window finds them too, by their name and their menu.
pub(super) fn page(
    names: &Entity<InputState>,
    find: &Entity<KeyField>,
    search: &str,
    cx: &App,
) -> SettingPage {
    let commands = cx.global::<Menus>().commands();
    let ids: Vec<_> = commands.iter().map(|command| command.id).collect();
    let words = commands.iter();
    let words: Vec<_> = words
        .flat_map(|command| [command.name.clone(), command.menu.clone()])
        .collect();
    let searches = [search, &names.read(cx).value()].map(|it| it.trim().to_lowercase());
    let has_name = |command: &Command| {
        let words = [&command.name, &command.menu].map(|words| words.to_lowercase());
        let mut searches = searches.iter();
        searches.all(|search| words.iter().any(|words| words.contains(search)))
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
    let list = SettingItem::render(move |_, window, cx| {
        let is_wide = window.viewport_size().width >= rems(WIDE).to_pixels(window.rem_size());
        list(&found, is_wide, cx)
    });
    let others = preferences::shortcuts_without(&ids, cx);
    let others = (!others.is_empty())
        .then(|| SettingItem::render(move |_, _, cx| without_a_command(&others, cx)));
    SettingPage::new(Text::new("editor_settings.shortcuts"))
        .icon(IconName::Keyboard)
        .group(
            SettingGroup::new()
                .item(tools(names.clone(), find.clone()).keywords(words.clone()))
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
        if app::is_only_on_macos(&name) {
            // The same file can be in use on a Mac, where these keys work.
            let title = Text::new("editor_settings.only_on_macos").into();
            return warning(title, wrong, None, cx);
        }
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

fn list(found: &[Command], is_wide: bool, cx: &App) -> AnyElement {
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
            .when(is_wide || place > 0, |this| {
                this.border_t_1().border_color(cx.theme().border)
            })
            .child(draw(command, is_wide, cx))
    });
    card(cx)
        .children(is_wide.then(|| headings(cx)))
        .children(rows)
        .into_any_element()
}

/// The names of the columns. The parts of a row have the same widths.
fn headings(cx: &App) -> AnyElement {
    let name = |id: &'static str, name: Text| {
        Label::new(name)
            .id(id)
            .font_semibold()
            .text_color(cx.theme().muted_foreground)
    };
    let [keys, works_in, also] = COLUMNS;
    h_flex()
        .flex_row_dir(cx)
        .px_4()
        .py_2()
        .gap_3()
        .child(name("of-name", Text::new("editor_settings.command")).flex_1())
        .child(name("of-keys", Text::new("editor_settings.shortcut")).w(rems(keys)))
        .child(name("of-place", Text::new("editor_settings.works_in")).w(rems(works_in)))
        .child(name("of-others", Text::new("editor_settings.also_used_by")).w(rems(also)))
        .child(div().w(rems(BUTTONS)))
        .into_any_element()
}

/// The two fields that find a command, and the button for all of them.
fn tools(names: Entity<InputState>, find: Entity<KeyField>) -> SettingItem {
    SettingItem::render(move |_, _, cx| {
        let has_any = preferences::current(cx).is_chosen(Name::Shortcuts)
            || preferences::has_wrong_shortcuts(cx);
        let words = Text::new("editor_settings.put_all_back");
        let fields = h_flex()
            .flex_row_dir(cx)
            .flex_wrap()
            .min_w_0()
            .gap_2()
            .child(
                div().w(rems(13.)).max_w_full().child(
                    Input::new(&names)
                        .id("find-name")
                        .prefix(beside_words(IconName::Search))
                        .cleanable(true)
                        .bg_field(cx)
                        .aria_label(Text::new("editor_settings.find_by_name")),
                ),
            )
            .child(find.clone());
        h_flex()
            .flex_row_dir(cx)
            .flex_wrap()
            .w_full()
            .justify_between()
            .gap_3()
            .child(fields)
            .when(has_any, |this| {
                let all = button_with_icon("put-all-back", IconName::Undo2, words, cx);
                this.child(all.on_click(|_, window, cx| ask_about_all(window, cx)))
            })
    })
}

/// The widths of the keys, of where they work, and of who has them too, in root sizes.
const COLUMNS: [f32; 3] = [7.5, 6., 7.];
/// Room for both buttons, so that the columns of all rows stand below each other.
const BUTTONS: f32 = 8.;

fn draw(command: &Command, is_wide: bool, cx: &App) -> AnyElement {
    let id = command.id;
    let muted = cx.theme().muted_foreground;
    let wrong = preferences::wrong_keys(id, cx);
    // Wrong ones have a button of their own that takes them away.
    let is_chosen = wrong.is_none() && preferences::current(cx).shortcuts.contains_key(id);
    let source = Text::new("editor_settings.chosen_by_you");
    let name = h_flex()
        .flex_row_dir(cx)
        .flex_wrap()
        .flex_1()
        .min_w(rems(9.))
        .gap_x_2()
        .child(Label::new(command.name.clone()).id("name").min_w_0())
        .when(is_chosen, |this| {
            this.child(Label::new(source).id("source").min_w_0().text_color(muted))
        });
    let named = [("name", command.name.as_str())];
    let put_back = is_chosen.then(|| {
        let label = Text::new("editor_settings.put_back_name").with(&named);
        Button::new("put-back")
            .only_icon(IconName::Undo2)
            .accessibility_label(label.clone())
            .with_tip(label)
            .on_click(move |_, _, cx| change([(id.to_owned(), Shortcut::Ours)], cx))
    });
    let also = wrong.is_none().then(|| also_used_by(command, cx)).flatten();
    let to_change = command.clone();
    let words = if also.is_some() {
        Text::new("editor_settings.solve")
    } else {
        Text::new("editor_settings.change")
    };
    let other = button("change", words)
        .accessibility_label(Text::new("editor_settings.change_name").with(&named))
        .on_click(move |_, window, cx| ask(to_change.clone(), window, cx));
    let buttons = h_flex()
        .flex_row_dir(cx)
        .justify_end()
        .gap_2()
        .children(put_back)
        .child(other);
    let works_in = Label::new(works_in(command.context))
        .id("works-in")
        .text_color(muted);
    let row = h_flex()
        .flex_row_dir(cx)
        .w_full()
        .min_w_0()
        .gap_3()
        .child(name);
    let row = if is_wide {
        let [of_keys, of_place, of_others] = COLUMNS;
        row.child(keys(command, cx).w(rems(of_keys)))
            .child(works_in.w(rems(of_place)))
            .child(div().w(rems(of_others)).min_w_0().children(also))
            .child(buttons.w(rems(BUTTONS)))
    } else {
        row.flex_wrap()
            .child(keys(command, cx))
            .children(also)
            .child(buttons)
    };
    v_flex()
        .id(id)
        .test_support()
        .role(Role::Group)
        .aria_label(command.name.clone())
        .w_full()
        .min_w_0()
        .gap_3()
        .child(row)
        .children(wrong.map(|wrong| wrong_keys(command, &wrong, cx)))
        .into_any_element()
}

/// Names the part of the window in which the keys of a command count.
fn works_in(context: &str) -> Text {
    if context == DOCUMENT_CONTEXT {
        Text::new("editor_settings.in_a_tab")
    } else {
        Text::new("editor_settings.everywhere")
    }
}

/// Shows the keys, and says them to a screen reader.
fn keys(command: &Command, cx: &App) -> Div {
    let place = h_flex()
        .id("keys-now")
        .test_support()
        .flex_row_dir(cx)
        .gap_2();
    let place = place.flex_wrap().min_w_0().role(Role::Label);
    if command.keys.is_empty() {
        let none = SharedString::from(Text::new("editor_settings.no_keys"));
        let muted = cx.theme().muted_foreground;
        let words = Label::new(none).text_color(muted);
        return div().child(place.child(words));
    }
    let strokes = command.keys.iter();
    let strokes = strokes.map(|keys| {
        h_flex()
            .gap_1()
            .children(keys.iter().cloned().map(Kbd::new))
    });
    div().child(place.aria_label(words(&command.keys)).children(strokes))
}

fn words(all: &[Vec<gpui_kit::Keystroke>]) -> String {
    let one = |keys: &Vec<_>| keys.iter().map(Kbd::format).collect::<Vec<_>>().join(" ");
    all.iter().map(one).collect::<Vec<_>>().join(", ")
}

/// Shows keys in the file that do not count.
fn wrong_keys(command: &Command, wrong: &NotUsed, cx: &App) -> AnyElement {
    let id = command.id;
    let title = Text::new("editor_settings.wrong_keys").into();
    let words = Text::new("editor_settings.use_ours");
    let ours = button("use-usual", words).on_click(move |_, _, cx| {
        change([(id.to_owned(), Shortcut::Ours)], cx);
    });
    warning(title, wrong, ours, cx)
}

/// Names the other command that the same keys run. A screen reader hears what that means.
fn also_used_by(command: &Command, cx: &App) -> Option<AnyElement> {
    let menus = cx.global::<Menus>();
    let mut keys = command.keys.iter();
    let find = |keys: &Vec<_>| menus.also_run_by(command.id, keys).into_iter().next();
    let other = keys.find_map(find)?;
    let said = Text::new("editor_settings.also_run_by").with(&[("other", &other.name)]);
    let colour = cx.theme().warning;
    let place = h_flex()
        .id("also")
        .test_support()
        .role(Role::Label)
        .aria_label(said)
        .flex_row_dir(cx)
        .min_w_0()
        .gap_2()
        .text_color(colour)
        .child(div().size_2().flex_shrink_0().rounded_full().bg(colour))
        .child(div().min_w_0().child(other.name));
    Some(place.into_any_element())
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
    fn hint(&self, cx: &App) -> Hint {
        let field = self.field.read(cx);
        if field.is_refused() {
            return Hint::warning(Text::new("editor_settings.keys_refused").into(), None);
        }
        let others = self.others(cx);
        let pressed = field.pressed().map(std::slice::from_ref);
        let Some(other) = others.first() else {
            if pressed.is_some_and(|pressed| belong_to_fields(pressed, cx)) {
                return Hint::warning(Text::new("editor_settings.keys_in_fields").into(), None);
            }
            return Hint {
                title: Text::new("editor_settings.keys_hint").into(),
                then: None,
                is_warning: false,
            };
        };
        let all: Vec<_> = others.iter().map(|other| other.name.as_str()).collect();
        let all = all.join(", ");
        let named = [("other", all.as_str())];
        let has_more = pressed.is_some_and(|pressed| !other.without(pressed).is_empty());
        let (title, then) = if others.len() > 1 {
            (
                Text::new("editor_settings.keys_taken_by_more"),
                Text::new("editor_settings.then_none_has_them"),
            )
        } else if has_more {
            (
                Text::new("editor_settings.keys_taken"),
                Text::new("editor_settings.then_it_keeps_others"),
            )
        } else {
            (
                Text::new("editor_settings.keys_taken"),
                Text::new("editor_settings.then_it_has_none"),
            )
        };
        Hint::warning(title.with(&named), Some(then.with(&named)))
    }
}

/// What the question says below the keys.
struct Hint {
    title: SharedString,
    /// What happens when the person goes on.
    then: Option<SharedString>,
    is_warning: bool,
}

impl Hint {
    fn warning(title: SharedString, then: Option<SharedString>) -> Self {
        Self {
            title,
            then,
            is_warning: true,
        }
    }
}

fn in_the_file(keys: &[gpui_kit::Keystroke]) -> String {
    let keys: Vec<_> = keys.iter().map(|key| key.unparse(SYSTEM)).collect();
    keys.join(" ")
}

impl Render for Question {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hint = self.hint(cx);
        let muted = cx.theme().muted_foreground;
        let mark = hint.is_warning.then(|| {
            Icon::new(IconName::TriangleAlert)
                .small()
                .flex_shrink_0()
                .text_color(cx.theme().warning)
        });
        let title = LiveRegion::new("hint", hint.title);
        let title = title.when(!hint.is_warning, |this| this.text_color(muted));
        let then = hint.then;
        let then = then.map(|words| LiveRegion::new("then", words).text_color(muted));
        v_flex()
            .text_normal()
            .gap_3()
            .child(self.field.clone())
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .items_start()
                    .gap_3()
                    .children(mark)
                    .child(v_flex().flex_1().min_w_0().child(title).children(then)),
            )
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
    let field = cx.new(|cx| KeyField::new(Text::new("editor_settings.press_keys"), cx).large());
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
