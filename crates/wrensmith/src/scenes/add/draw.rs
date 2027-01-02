// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How the window "Add something" looks, large and small, and its keys.

use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::base::actions::{Cancel, Confirm, SelectDown, SelectUp};
use gpui_kit::base::{LayoutDirection, LogicalStyledExt, TestSupportExt};
use gpui_kit::component::command::{Command, CommandGroup, CommandItem};
use gpui_kit::component::input::{
    Input, MoveEnd, MoveHome, MoveLeft, MovePageDown, MovePageUp, MoveRight,
};
use gpui_kit::component::label::Label;
use gpui_kit::component::popover::Popover;
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{ActiveTheme, Icon, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, Context, Div, Focusable, Hsla, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Pixels, Render, Role, SharedString, StatefulInteractiveElement, Styled, Window,
    div, img, rems, rgb, uniform_list,
};

use super::browse::{Browser, COLUMNS, Hand, WIDTH, Way};
use super::pictures::of_shape;
use super::things::Group;
use super::{Chosen, about_files, nothing};
use crate::language::Text;
use crate::palette;
use crate::pieces::{button, in_two_lines, spoken, tip, under_the_mouse, width_of};
use crate::theme::{TextSizes, scaled};

/// The keys of such a list in GPUI Kit: up, down, Enter and Escape.
const KEYS: &str = "Command";

/// With less room, in root sizes, one button has the groups and nothing says what the keys do.
const WIDE: f32 = 50.;
const HIGH: f32 = 26.;

/// How high a picture with its name is, and in a small window.
const PICTURE: f32 = 104.;
const PICTURE_SMALL: f32 = 70.;

/// The same as [`COLUMNS`], for a width.
const IN_A_ROW: f32 = 4.;

/// How wide the groups are, beside the pictures.
const GROUPS: f32 = 216.;

impl Render for Browser {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (size, root) = (window.viewport_size(), window.rem_size());
        self.is_large = size.width >= root * WIDE && size.height >= root * HIGH;
        self.follow_the_focus(window);
        self.pictures.look_again();
        // It keeps its height, so that nothing jumps from one group to another.
        let height = (size.height - palette::top(window, cx) * 2.).min(scaled(466., cx));
        let is_searching = self.is_searching(cx);
        let body = if is_searching {
            // The list has its new rows only after they are drawn.
            cx.defer_in(window, |this, window, cx| this.tell_the_list(window, cx));
            self.found(cx)
        } else if self.is_flat {
            self.only_empty(cx)
        } else if self.is_large {
            self.large(cx)
        } else {
            self.small(window, cx)
        };
        let is_about_files = is_searching || self.group == Group::Project;
        let about = (is_about_files && !self.is_flat)
            .then(|| about_files(&self.files, &self.field.focus_handle(cx), cx));
        Self::with_keys(v_flex(), cx)
            .id("add")
            .test_support()
            .role(Role::Search)
            .aria_label(self.asks)
            .w_full()
            .h(height)
            .child(v_flex().flex_1().min_h_0().child(body))
            .children(about)
            .children(self.is_large.then(|| self.hints(is_searching, cx)))
            .child(spoken("chosen", self.says(cx)))
    }
}

impl Browser {
    /// Returns what a screen reader hears: what is chosen, and why it has no picture, also when that comes later.
    fn says(&self, cx: &App) -> SharedString {
        match self.why_no_picture(cx) {
            Some(why) if self.news.is_empty() => why,
            Some(why) => format!("{}. {why}", self.news).into(),
            None => self.news.clone(),
        }
    }

    /// Lets the keys work wherever the focus is in the window.
    fn with_keys(part: Div, cx: &Context<Self>) -> Div {
        let part = part
            .key_context(KEYS)
            .on_action(cx.listener(|this, _: &SelectUp, window, cx| this.go(Way::Up, window, cx)))
            .on_action(
                cx.listener(|this, _: &SelectDown, window, cx| this.go(Way::Down, window, cx)),
            )
            .on_action(cx.listener(|this, _: &Confirm, window, cx| this.confirm(window, cx)))
            .on_action(cx.listener(|this, _: &Cancel, window, cx| {
                if this.is_searching(cx) {
                    this.clear(window, cx);
                } else {
                    cx.propagate();
                }
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.menu.is_some() || this.field.focus_handle(cx).is_focused(window) {
                    return;
                }
                let key = &event.keystroke;
                if key.modifiers.control || key.modifiers.platform || key.modifiers.alt {
                    return;
                }
                let on_picture = this.on_pictures.is_focused(window);
                let on_row = this.on_groups.is_focused(window) && !this.is_on_button(window);
                if key.key == "space" && (on_picture || on_row) {
                    this.confirm(window, cx);
                    return cx.stop_propagation();
                }
                let letter = key.key_char.as_deref();
                if let Some(way) = way_of(&key.key, cx) {
                    this.go(way, window, cx);
                } else if let Some(letter) = letter.filter(|it| !it.trim().is_empty()) {
                    this.type_on(letter, window, cx);
                } else {
                    return;
                }
                cx.stop_propagation();
            }));
        // These belong to the text of the field while there is some.
        let part = in_empty_field::<MoveLeft>(part, "left", cx);
        let part = in_empty_field::<MoveRight>(part, "right", cx);
        let part = in_empty_field::<MoveHome>(part, "home", cx);
        let part = in_empty_field::<MoveEnd>(part, "end", cx);
        let part = in_empty_field::<MovePageUp>(part, "pageup", cx);
        in_empty_field::<MovePageDown>(part, "pagedown", cx)
    }

    /// The field at the top.
    fn top(&self, cx: &App) -> Div {
        let look = Icon::new(IconName::Search).text_color(cx.theme().muted_foreground);
        let field = Input::new(&self.field)
            .large()
            .aria_label(self.asks)
            .prefix(look)
            .appearance(false)
            .p_0();
        div()
            .flex_none()
            .px_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(field)
    }

    fn large(&self, cx: &Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let heading = div()
            .px_2()
            .pb_1()
            .text_small()
            .font_semibold()
            .child(SharedString::from(self.group.name()));
        let right = v_flex()
            .flex_1()
            .min_w_0()
            .p_2()
            .child(heading)
            .child(self.pictures(PICTURE, cx));
        let rows = self.groups().enumerate().map(|(row, group)| {
            let is_open = group == self.group;
            let name = SharedString::from(group.name());
            self.row(row, is_open, (group.icon(), group.colour(cx)), name, cx)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_group(group, window, cx);
                }))
        });
        let groups = self
            .list_of_groups(cx)
            .w(scaled(GROUPS, cx))
            .flex_shrink_0()
            .p_2()
            .children(rows)
            .child(div().flex_1())
            .child(div().my_2().h_px().bg(cx.theme().border))
            .child(self.row_of_the_empty_thing(cx));
        let line = div().w_px().h_full().bg(cx.theme().border);
        let panes = h_flex()
            .flex_row_dir(cx)
            .items_stretch()
            .flex_1()
            .min_h_0()
            .child(groups)
            .child(line)
            .child(right);
        let top = self.top(cx).text_color(muted);
        v_flex()
            .size_full()
            .child(top)
            .child(panes)
            .into_any_element()
    }

    /// The part with the groups, for the Tab key and a screen reader.
    fn list_of_groups(
        &self,
        cx: &App,
    ) -> impl StatefulInteractiveElement + ParentElement + Styled + IntoElement + use<> {
        v_flex()
            .id("add-groups")
            .test_support()
            .role(Role::ListBox)
            .aria_label(Text::new("add.groups"))
            .track_focus(&self.on_groups.clone().tab_stop(true))
            .border_1()
            .border_color(cx.theme().transparent)
            .focus_visible(|style| style.border_color(cx.theme().ring))
    }

    fn row_of_the_empty_thing(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (empty, last) = (Chosen::Empty, self.groups().count());
        self.row(
            last,
            false,
            (empty.icon(), empty.colour(cx)),
            empty.name(),
            cx,
        )
        .on_click(cx.listener(|this, _, window, cx| this.take(Chosen::Empty, window, cx)))
    }

    /// What a flat scene gets.
    fn only_empty(&self, cx: &Context<Self>) -> AnyElement {
        let empty = self.list_of_groups(cx).p_2();
        v_flex()
            .child(self.top(cx))
            .child(empty.child(self.row_of_the_empty_thing(cx)))
            .child(nothing(Text::new("add.only_with_depth")))
            .into_any_element()
    }

    /// One row of the groups. The arrow keys can stand on another one than the open group.
    fn row(
        &self,
        row: usize,
        is_open: bool,
        (icon, colour): (IconName, Hsla),
        name: SharedString,
        cx: &App,
    ) -> impl StatefulInteractiveElement + IntoElement + use<> {
        let is_chosen = if self.hand == Hand::Groups {
            self.row == row
        } else {
            is_open
        };
        let theme = cx.theme();
        h_flex()
            .id(("group", row))
            .test_support()
            .role(Role::ListBoxOption)
            .aria_label(name.clone())
            .aria_selected(is_chosen)
            .when(
                is_chosen,
                StatefulInteractiveElement::aria_active_descendant,
            )
            .flex_row_dir(cx)
            .h(scaled(29., cx))
            .flex_shrink_0()
            .px_2()
            .gap_2()
            .rounded(theme.radius)
            .text_normal()
            .when(is_open && !is_chosen, |it| it.bg(theme.secondary))
            .when(is_chosen, |it| it.bg(theme.list_active))
            .when(!is_chosen && !is_open, |it| {
                it.hover(|style| style.bg(under_the_mouse(cx)))
            })
            .edge_of_choice(is_chosen, cx)
            .child(Icon::new(icon).small().flex_shrink_0().text_color(colour))
            .child(div().flex_1().min_w_0().truncate().child(name))
    }

    fn small(&self, window: &Window, cx: &Context<Self>) -> AnyElement {
        let name = SharedString::from(self.group.name());
        let opener = button("add-group", name.clone())
            .icon(Icon::new(self.group.icon()).text_color(self.group.colour(cx)))
            .dropdown_caret(true)
            .track_focus(&self.on_groups)
            .accessibility_label(Text::new("add.group").with(&[("name", &name)]));
        let (this, menu) = (cx.weak_entity(), self.menu.clone());
        let popover = Popover::new("add-group-menu")
            .appearance(false)
            .overlay_closable(false)
            .open(menu.is_some())
            .on_open_change(move |is_open, window, cx| {
                // Fails when the window closed in the meantime.
                drop(this.update(cx, |this, cx| {
                    if *is_open && this.menu.is_none() {
                        this.open_menu(window, cx);
                    } else if !*is_open {
                        this.menu = None;
                        cx.notify();
                    }
                }));
            })
            .when_some(self.menu.as_ref(), |popover, menu| {
                popover.track_focus(&menu.focus_handle(cx))
            })
            .trigger(opener)
            .content(move |_, _, _| div().children(menu.clone()));
        debug_assert!(!self.is_large, "{:?}", window.viewport_size());
        let below = v_flex()
            .flex_1()
            .min_h_0()
            .px_2()
            .pt_2()
            .gap_1()
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .flex_shrink_0()
                    .gap_2()
                    .child(popover)
                    .children(self.why_no_picture(cx).map(|why| {
                        // Two lines are as high as the button.
                        let why = reason(why, cx).line_height(scaled(14., cx));
                        why.text_small().line_clamp(2)
                    })),
            )
            .child(self.pictures(PICTURE_SMALL, cx));
        v_flex()
            .size_full()
            .child(self.top(cx))
            .child(below)
            .into_any_element()
    }

    /// The pictures of the open group. Only the rows in sight are drawn.
    fn pictures(&self, height: f32, cx: &Context<Self>) -> AnyElement {
        if self.shown.is_empty() {
            // The line below says it while the app still looks.
            let looks = self.files.read(cx).found.is_none();
            let none = (!looks).then(|| nothing(Text::new("add.none_in_project")));
            return v_flex().flex_1().children(none).into_any_element();
        }
        let rows = self.shown.len().div_ceil(COLUMNS);
        let draw = cx.processor(move |this: &mut Self, range: Range<usize>, window, cx| {
            for at in range.start * COLUMNS..range.end * COLUMNS {
                if let Some(chosen) = this.shown.get(at).cloned() {
                    this.want_picture(&chosen, cx);
                }
            }
            let all = range.map(|row| this.pictures_in(row, height, window, cx));
            all.collect()
        });
        let field = self.field.clone();
        v_flex()
            .id("add-pictures")
            .test_support()
            .role(Role::ListBox)
            .aria_label(self.group.name())
            .track_focus(&self.on_pictures.clone().tab_stop(true))
            .relative()
            .flex_1()
            .min_h_0()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().transparent)
            .focus_visible(|style| style.border_color(cx.theme().ring))
            // A click beside the pictures takes the focus away from the field.
            .capture_any_mouse_down(move |_, window, cx| {
                let field = field.clone();
                window.defer(cx, move |window, cx| {
                    field.focus_handle(cx).focus(window, cx);
                });
            })
            .child(
                uniform_list("pictures", rows, draw)
                    .size_full()
                    .track_scroll(&self.scroll),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(Scrollbar::vertical(&self.scroll)),
            )
            .into_any_element()
    }

    fn pictures_in(&self, row: usize, height: f32, window: &Window, cx: &Context<Self>) -> Div {
        let first = row * COLUMNS;
        let all = (first..first + COLUMNS).map(|at| {
            let chosen = self.shown.get(at);
            chosen.map_or_else(
                // As wide as a picture, so that those of a short row stand below the others.
                || div().flex_1().px_1().border_1().into_any_element(),
                |chosen| {
                    self.picture(at, chosen, height, window, cx)
                        .into_any_element()
                },
            )
        });
        h_flex()
            .flex_row_dir(cx)
            .w_full()
            .h(scaled(height, cx))
            .pb_1()
            // The scroll bar lies over this.
            .pe(rems(palette::BAR), cx)
            .gap_1()
            .children(all)
    }

    fn picture(
        &self,
        at: usize,
        chosen: &Chosen,
        height: f32,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl StatefulInteractiveElement + IntoElement + use<> {
        let is_chosen = self.hand == Hand::Pictures && self.picture == at;
        let (name, whole) = (chosen.short_name(), chosen.name());
        let theme = cx.theme();
        let why = self.pictures.why_not(chosen);
        let says = match &why {
            Some(why) => format!("{whole}\n{why}").into(),
            None => whole.clone(),
        };
        let taken = chosen.clone();
        let room = self.room_of_name(window, cx);
        let lines = in_two_lines(&name, &|part| width_of(part, window) <= room);
        let has_more = why.is_some() || name != whole || lines.is_cut;
        v_flex()
            .id(("picture", at))
            .test_support()
            .role(Role::ListBoxOption)
            .aria_label(whole)
            .aria_selected(is_chosen)
            .aria_position_in_set(at + 1)
            .aria_size_of_set(self.shown.len())
            .when(
                is_chosen,
                StatefulInteractiveElement::aria_active_descendant,
            )
            .flex_1()
            .h_full()
            .min_w_0()
            .items_center()
            .justify_center()
            .gap_0p5()
            .px_1()
            .rounded(theme.radius)
            .text_normal()
            .when(is_chosen, |it| it.bg(theme.list_active))
            .when(!is_chosen, |it| {
                it.hover(|style| style.bg(under_the_mouse(cx)))
            })
            .edge_of_choice(is_chosen, cx)
            .when_some(why, StatefulInteractiveElement::aria_description)
            .when(has_more, |it| {
                it.tooltip(move |window, cx| tip(says.clone()).build(window, cx))
            })
            .child(
                self.picture_or_icon(at, chosen, cx)
                    .size(room_of_picture(height, cx)),
            )
            // It always has room for two lines, so that the pictures of a row stand at one height.
            .child(
                div()
                    .w_full()
                    .h(scaled(LINE * 2., cx))
                    .line_height(scaled(LINE, cx))
                    .text_center()
                    .line_clamp(2)
                    .text_ellipsis()
                    .child(lines.text),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.take(taken.clone(), window, cx);
            }))
    }

    /// Returns how wide the name below a picture can be. A little less does no harm.
    fn room_of_name(&self, window: &Window, cx: &App) -> Pixels {
        let rem = window.rem_size();
        // A dialog keeps this on each side.
        let margins = cx.theme().spacing_tokens().lg * 2.;
        let window = (window.viewport_size().width - margins).min(scaled(WIDTH, cx));
        let groups = scaled(if self.is_large { GROUPS } else { 0. }, cx);
        let beside = rem * (1. + palette::BAR);
        (window - groups - beside) / IN_A_ROW - rem
    }

    /// A file of the project has a field behind it. It is dark behind a picture, as the 3D view is.
    #[expect(
        clippy::disallowed_methods,
        reason = "a model has the same field in light and dark"
    )]
    fn picture_or_icon(&self, at: usize, chosen: &Chosen, cx: &App) -> Div {
        let is_file = matches!(chosen, Chosen::File(_));
        let room = h_flex().justify_center().overflow_hidden();
        let room = room.when(is_file, |it| it.rounded(cx.theme().radius));
        if let Some(picture) = self.pictures.of(chosen) {
            let drawn = img(picture).id(("drawn", at)).test_support().size_full();
            return room.when(is_file, |it| it.bg(rgb(BEHIND))).child(drawn);
        }
        let icon = Icon::new(chosen.icon()).size(scaled(28., cx));
        room.when(is_file, |it| it.bg(cx.theme().secondary))
            .child(icon.text_color(chosen.colour(cx)))
    }

    /// The list while somebody types. It has the same field at its top.
    fn found(&self, cx: &Context<Self>) -> AnyElement {
        let typed = self.field.read(cx).value();
        let groups = self.sections.iter().map(|found| {
            let rows = found.found.iter();
            let items = rows.map(|chosen| self.item(chosen, typed.clone(), cx));
            CommandGroup::new()
                .label(found.group.name())
                .items(items.collect::<Vec<_>>())
        });
        let (top, this, taken) = (Self::top_again(cx), cx.weak_entity(), cx.weak_entity());
        let is_flat = self.is_flat;
        let command = Command::new(&self.list)
            .searchable(false)
            .bordered(false)
            .rounded(cx.theme().radius_lg)
            .aria_label(self.asks)
            .size_full()
            .max_h(rems(100.))
            .header(move |_, _, cx| top(cx))
            .empty(move |_, _, _| {
                nothing(if is_flat {
                    Text::new("add.only_with_depth")
                } else {
                    Text::new("add.nothing")
                })
            })
            // The mouse is on a row.
            .on_select(move |index, _, cx| {
                drop(this.update(cx, |this, cx| {
                    this.choice = this.found_at(index).cloned();
                    cx.notify();
                }));
            })
            .on_confirm(move |index, window, cx| {
                drop(taken.update(cx, |this, cx| {
                    if let Some(chosen) = this.found_at(index).cloned() {
                        this.take(chosen, window, cx);
                    }
                }));
            });
        let field = self.field.clone();
        div()
            .size_full()
            // The list keeps a row, and these keys are about the thing.
            .capture_action(cx.listener(|this, _: &SelectUp, window, cx| {
                this.go(Way::Up, window, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &SelectDown, window, cx| {
                this.go(Way::Down, window, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &Confirm, window, cx| {
                this.confirm(window, cx);
                cx.stop_propagation();
            }))
            // A click that adds nothing takes the focus away from the field.
            .capture_any_mouse_down(move |_, window, cx| {
                let field = field.clone();
                window.defer(cx, move |window, cx| {
                    field.focus_handle(cx).focus(window, cx);
                });
            })
            .child(groups.fold(command, Command::group))
            .into_any_element()
    }

    /// Draws the field from inside the list, which is not part of this view.
    fn top_again(cx: &Context<Self>) -> impl Fn(&App) -> Div + 'static {
        let this = cx.weak_entity();
        move |cx| {
            let browser = this.upgrade();
            browser.map_or_else(div, |browser| browser.read(cx).top(cx))
        }
    }

    fn item(&self, chosen: &Chosen, typed: SharedString, cx: &App) -> CommandItem {
        let (name, icon, colour) = (chosen.name(), chosen.icon(), chosen.colour(cx));
        let picture = match chosen {
            Chosen::Thing(thing) => of_shape(*thing),
            _ => None,
        };
        let is_chosen = self.choice.as_ref() == Some(chosen);
        CommandItem::new().label(name.clone()).child(move |_, cx| {
            h_flex()
                .flex_row_dir(cx)
                .relative()
                .w_full()
                .pe(rems(palette::BAR), cx)
                .gap_2()
                .text_normal()
                .when(is_chosen, |row| row.child(palette::chosen_row(cx)))
                .child(
                    h_flex()
                        .size(scaled(18., cx))
                        .flex_shrink_0()
                        .justify_center()
                        .child(match picture.clone() {
                            Some(picture) => img(picture).size_full().into_any_element(),
                            None => Icon::new(icon)
                                .small()
                                .text_color(colour)
                                .into_any_element(),
                        }),
                )
                .child(Label::new(name.clone()).highlights(typed.clone()).min_w_0())
        })
    }

    /// Says what the keys do.
    fn hints(&self, is_searching: bool, cx: &App) -> Div {
        let adds = if self.is_here {
            Text::new("add.enter_here")
        } else {
            Text::new("add.enter")
        };
        let back = Text::new("add.escape");
        let words = match is_searching {
            true if self.sections.is_empty() => vec![back],
            true => vec![Text::new("add.arrows"), adds, back],
            false if self.is_flat => vec![adds],
            false => vec![Text::new("add.arrows"), adds, Text::new("add.type")],
        };
        let why = self.why_no_picture(cx);
        let words = words.into_iter().map(SharedString::from);
        // They keep their room behind the reason, so nothing moves.
        let words = words.map(|it| div().when(why.is_some(), Styled::invisible).child(it));
        let words: Vec<_> = words.collect();
        h_flex()
            .relative()
            .flex_row_dir(cx)
            .flex_shrink_0()
            .flex_wrap()
            .gap_x_4()
            .px_4()
            .py_2()
            .border_t_1()
            .border_color(cx.theme().border)
            .text_small()
            .text_color(cx.theme().muted_foreground)
            .children(words)
            .children(why.map(|why| {
                let line = h_flex().flex_row_dir(cx).absolute().inset_0().px_4();
                line.child(reason(why, cx).truncate())
            }))
    }
}

/// Makes the words that say why the chosen model has no picture.
fn reason(why: SharedString, cx: &App) -> impl Styled + IntoElement + use<> {
    div()
        .id("no-picture")
        .test_support()
        .flex_1()
        .min_w_0()
        .text_color(cx.theme().foreground)
        .child(why)
}

/// The colour behind the picture of a model, in light and dark.
const BEHIND: u32 = 0x0026_2626;

/// How high a line of a name is.
const LINE: f32 = 16.;

/// The room for a picture above its name. A picture is as large as the engine draws it, or smaller.
fn room_of_picture(height: f32, cx: &App) -> Pixels {
    scaled((height - 40.).min(56.), cx)
}

fn way_of(key: &str, cx: &App) -> Option<Way> {
    let turns = LayoutDirection::global(cx).is_rtl();
    Some(match key {
        "up" => Way::Up,
        "down" => Way::Down,
        "left" if turns => Way::On,
        "left" => Way::Back,
        "right" if turns => Way::Back,
        "right" => Way::On,
        "home" => Way::First,
        "end" => Way::Last,
        "pageup" => Way::PageUp,
        "pagedown" => Way::PageDown,
        _ => return None,
    })
}

/// Lets a key of the field move among the pictures while nothing stands in the field.
fn in_empty_field<A: gpui_kit::Action>(part: Div, key: &'static str, cx: &Context<Browser>) -> Div {
    part.capture_action(cx.listener(move |this, _: &A, window, cx| {
        if this.field.read(cx).value().is_empty()
            && let Some(way) = way_of(key, cx)
        {
            this.go(way, window, cx);
            cx.stop_propagation();
        }
    }))
}
