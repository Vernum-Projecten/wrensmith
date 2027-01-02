// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Small parts that several screens share, made of the components of GPUI Kit.
//!
//! Each text in them wraps, so that long words and 200% text stay inside the window.

mod change;
mod colour;
mod icons;
mod name;
mod size;
mod summary;

use gpui_kit::assets::IconName;
use std::rc::Rc;

use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants};
use gpui_kit::component::clipboard::Clipboard;
use gpui_kit::component::label::Label;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{
    ActiveTheme, Disableable, FocusableExt, Icon, Sizable, StyledExt, h_flex, v_flex,
};
use gpui_kit::{
    Action, AnyElement, App, Context, Div, ElementId, FocusHandle, Hsla, InteractiveElement,
    Interactivity, IntoElement, ParentElement, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, relative, rems,
};

use crate::language::Text;
use crate::menus::WINDOW_CONTEXT;
use crate::theme::{TextSizes, has_chosen_colours};
use crate::window::reading;

pub(crate) use change::change;
pub(crate) use colour::{colour_square, see_through_ground};
pub(crate) use icons::{BESIDE, WithIcon, beside_words, icon_in_row};
pub(crate) use name::{in_one_line, in_two_lines, width_of};
pub(crate) use size::size_of;
pub(crate) use summary::Summary;

/// The width of a tip, in root sizes. With the largest text it still fits in the smallest window.
const TIP: f32 = 20.;

/// A window with less room than this, in root sizes, is tight.
const TIGHT: f32 = 40.;

/// Makes the words of a tip, which continue on the next line when they are long.
pub(crate) fn tip(words: impl Into<SharedString>) -> Tooltip {
    Tooltip::new(words.into()).max_w(rems(TIP))
}

/// Makes a button for the bar at the bottom. The bar has no room for the ring of the focus, so it has a line.
pub(crate) fn bar_button(id: &'static str, cx: &App) -> Button {
    Button::new(id)
        .flat(cx)
        .small()
        .text_small()
        .focus_ring(false)
        .border_1()
        .border_color(cx.theme().transparent)
        .focus_visible(|style| style.border_color(cx.theme().ring))
}

/// Runs this when the focus goes from a part to another one of the same window.
///
/// The `Popover` of GPUI Kit 1.2.0 stays open when Tab leaves it, and then Escape does not reach it any more.
pub(crate) fn when_focus_goes<V: 'static>(
    part: &FocusHandle,
    window: &mut Window,
    cx: &mut Context<V>,
    then: impl Fn(&mut V, &mut Context<V>) + 'static,
) -> Subscription {
    let inside = part.clone();
    cx.on_focus_out(part, window, move |this, _, window, cx| {
        // It also runs when the whole window loses the focus, and when the focused thing goes away.
        if window.focused(cx).is_some() && !inside.contains_focused(window, cx) {
            then(this, cx);
        }
    })
}

/// A button without a fill, which gets a grey one under the mouse.
///
/// `ghost` of GPUI Kit 1.2.0 takes the blue of a chosen item of a menu there, and its theme has no other colour for it.
pub(crate) trait Flat {
    fn flat(self, cx: &App) -> Self;
}

impl Flat for Button {
    fn flat(self, cx: &App) -> Self {
        let look = ButtonCustomVariant::new(cx)
            .hover(under_the_mouse(cx))
            .active(cx.theme().secondary_active);
        self.custom(look)
    }
}

/// The fill of a flat button under the mouse. A contrast theme of Windows has no blue in its menus, so it keeps the
/// clearer colour of `ghost`.
pub(crate) fn under_the_mouse(cx: &App) -> Hsla {
    let theme = cx.theme();
    let fill = if has_chosen_colours(cx) {
        theme.accent
    } else {
        theme.list_hover
    };
    if theme.is_dark() {
        fill.opacity(0.5)
    } else {
        fill
    }
}

/// What a button says while the pointer rests on it.
///
/// `Button::tooltip` of GPUI Kit 1.2.0 stays on one line, so this takes the tip of GPUI itself.
pub(crate) trait WithTip: Sized {
    /// Shows these words. A screen reader does not hear them, because it reads the name.
    fn with_tip(self, words: impl Into<SharedString>) -> Self;

    /// Shows these words, with the keys of the action in the part of the window with this name.
    ///
    /// The name is plain, such as `SceneView`. GPUI 0.3.0 never ends with a condition like `SceneView && !Input`.
    fn with_tip_and_keys(
        self,
        words: impl Into<SharedString>,
        action: &dyn Action,
        context: &'static str,
    ) -> Self;

    /// Does the same as [`Self::off_because`], or shows the name without a reason. An open tip reads the reason
    /// again each time it is drawn, for a button that changes while the pointer rests on it. The keys of the action stand
    /// behind the words.
    fn with_name_or_reason(
        self,
        name: Text,
        action: &dyn Action,
        reason: impl Fn(&App) -> Option<Text> + 'static,
        cx: &App,
    ) -> Self;

    /// Lets a screen reader say these words after the name.
    fn described(self, words: impl Into<SharedString>) -> Self;

    /// Turns the button off when there is a reason. Its tip and a screen reader say the reason.
    fn off_because(self, reason: Option<impl Into<SharedString>>) -> Self;
}

/// Reaches the part of a button that takes a description, which `Button` 1.2.0 keeps to itself.
struct Inside<'a>(&'a mut Button);

impl InteractiveElement for Inside<'_> {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.0.interactivity()
    }
}

impl StatefulInteractiveElement for Inside<'_> {}

impl WithTip for Button {
    fn with_tip(mut self, words: impl Into<SharedString>) -> Self {
        let words = words.into();
        self.interactivity()
            .tooltip(move |window, cx| tip(words.clone()).build(window, cx));
        self
    }

    fn with_tip_and_keys(
        mut self,
        words: impl Into<SharedString>,
        action: &dyn Action,
        context: &'static str,
    ) -> Self {
        let (words, action) = (words.into(), action.boxed_clone());
        self.interactivity().tooltip(move |window, cx| {
            let tip = tip(words.clone()).action(action.as_ref(), Some(context));
            tip.build(window, cx)
        });
        self
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "this is the place that adds the reason"
    )]
    fn with_name_or_reason(
        mut self,
        name: Text,
        action: &dyn Action,
        reason: impl Fn(&App) -> Option<Text> + 'static,
        cx: &App,
    ) -> Self {
        if let Some(reason) = reason(cx) {
            self = self.disabled(true).described(reason);
        }
        let words = Rc::new(move |cx: &App| reason(cx).unwrap_or(name));
        let action = action.boxed_clone();
        self.interactivity().tooltip(move |window, cx| {
            let words = Rc::clone(&words);
            let tip = Tooltip::element(move |_, cx| div().child(SharedString::from(words(cx))));
            let tip = tip.action(action.as_ref(), Some(WINDOW_CONTEXT));
            tip.max_w(rems(TIP)).build(window, cx)
        });
        self
    }

    fn described(mut self, words: impl Into<SharedString>) -> Self {
        Inside(&mut self).aria_description(words);
        self
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "this is the place that adds the reason"
    )]
    fn off_because(self, reason: Option<impl Into<SharedString>>) -> Self {
        let Some(reason) = reason.map(Into::into) else {
            return self;
        };
        self.disabled(true)
            .described(reason.clone())
            .with_tip(reason)
    }
}

/// Makes a button whose name continues on the next line when it is long.
pub(crate) fn button(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Button {
    let name = name.into();
    Button::new(id)
        .accessibility_label(name.clone())
        .h_auto()
        .min_h(rems(2.))
        .max_w_full()
        .py_1()
        .child(
            div()
                .min_w_0()
                .whitespace_normal()
                .text_normal()
                .child(name),
        )
}

/// Makes a button that copies something and then says so. It is as large as the longer of its two names, so that
/// nothing beside it moves.
pub(crate) fn copy_button(
    id: &'static str,
    (name, copied): (Text, Text),
    is_copied: bool,
    cx: &App,
) -> Button {
    let names = [(name, false), (copied, true)];
    let names = names.map(|(name, is_done)| {
        let words = div()
            .min_w_0()
            .whitespace_normal()
            .text_normal()
            .child(SharedString::from(name));
        let row = h_flex()
            .flex_row_dir(cx)
            .col_start(1)
            .row_start(1)
            .min_w_0()
            .justify_center()
            .gap_2()
            .children(is_done.then(|| beside_words(IconName::Check)))
            .child(words);
        // It keeps its room.
        if is_done == is_copied {
            row
        } else {
            row.invisible()
        }
    });
    Button::new(id)
        .accessibility_label(if is_copied { copied } else { name })
        .h_auto()
        .min_h(rems(2.))
        .max_w_full()
        .py_1()
        .child(div().grid().grid_cols(1).min_w_0().children(names))
}

/// Puts a part at the side where a line begins, which is the right one from right to left.
pub(crate) fn at_start(part: impl IntoElement, cx: &App) -> Div {
    h_flex().flex_row_dir(cx).w_full().min_w_0().child(part)
}

/// Makes the same button with a picture before its name.
pub(crate) fn button_with_icon(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    name: impl Into<SharedString>,
    cx: &App,
) -> Button {
    button_with_sign(id, beside_words(icon), name, cx)
}

/// Does the same with another sign, such as one that turns.
pub(crate) fn button_with_sign(
    id: impl Into<ElementId>,
    sign: impl IntoElement,
    name: impl Into<SharedString>,
    cx: &App,
) -> Button {
    let name = name.into();
    Button::new(id)
        .accessibility_label(name.clone())
        .h_auto()
        .min_h(rems(2.))
        .max_w_full()
        .py_1()
        .child(
            h_flex()
                .flex_row_dir(cx)
                .min_w_0()
                .gap_2()
                .child(icons::measured(sign))
                .child(
                    div()
                        .min_w_0()
                        .whitespace_normal()
                        .text_normal()
                        .child(name),
                ),
        )
}

/// Makes a button that opens a page outside the app, and says so to a screen reader.
pub(crate) fn link(id: impl Into<ElementId>, name: Text, page: &'static str, cx: &App) -> Button {
    // The Link of GPUI Kit 1.2.0 cannot be reached with the keyboard, and a button can.
    Button::new(id)
        .link()
        .compact()
        .role(Role::Link)
        .accessibility_label(name)
        .h_auto()
        .max_w_full()
        .child(
            h_flex()
                .flex_row_dir(cx)
                .min_w_0()
                .gap_1()
                .child(
                    div()
                        .min_w_0()
                        .whitespace_normal()
                        .text_normal()
                        .child(SharedString::from(name)),
                )
                .child(Icon::new(IconName::ExternalLink).xsmall().flex_shrink_0()),
        )
        .on_click(move |_, _, cx| wrensmith_ui_open::open_page(page, cx))
}

/// Makes a box with an edge, for things that belong together.
pub(crate) fn card(cx: &App) -> Div {
    v_flex()
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .bg(cx.theme().background)
        .border_1()
        .border_color(cx.theme().border)
        .rounded(cx.theme().radius_lg)
}

/// Makes a text that wraps, and that a screen reader finds.
pub(crate) fn text(id: impl Into<ElementId>, words: impl Into<SharedString>) -> Label {
    Label::new(words).id(id).w_full().min_w_0().flex_shrink_0()
}

/// Makes words that only a screen reader says, each time when they change.
pub(crate) fn spoken(id: impl Into<ElementId>, words: SharedString) -> LiveRegion {
    LiveRegion::new(id, words)
        .absolute()
        .size_0()
        .overflow_hidden()
}

/// Makes the same text in the grey for what is beside the point.
pub(crate) fn muted(id: impl Into<ElementId>, words: impl Into<SharedString>, cx: &App) -> Label {
    text(id, words).text_color(cx.theme().muted_foreground)
}

/// Makes a heading.
pub(crate) fn heading(id: impl Into<ElementId>, words: impl Into<SharedString>) -> Label {
    text(id, words).font_semibold()
}

/// Shows a command for a terminal, with a button that copies it. The app never runs it.
pub(crate) fn command(
    id: &'static str,
    row: usize,
    command: impl Into<SharedString>,
    cx: &App,
) -> AnyElement {
    let command = command.into();
    h_flex()
        .id((id, row))
        .test_support()
        .flex_row_dir(cx)
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .items_start()
        .gap_2()
        .p_2()
        .bg_field(cx)
        .border_1()
        .border_color(cx.theme().border)
        .rounded(cx.theme().radius)
        .child(div().flex_1().min_w_0().child(code_in_parts(
            "command",
            command.clone(),
            parts_of_command(&command),
            cx,
        )))
        .child(
            Clipboard::new("copy")
                .small()
                .value(command)
                .tooltip(Text::new("copy.command"))
                .accessibility_label(Text::new("copy.command")),
        )
        .into_any_element()
}

/// Shows the whole path of a file or folder, which goes on in the next line after a separator.
///
/// GPUI breaks a long path only after a `:` or a `-`, or in the middle of a name.
pub(crate) fn path(id: &'static str, path: impl Into<SharedString>, cx: &App) -> impl IntoElement {
    let path = path.into();
    let parts = parts_of_path(&path).map(ToOwned::to_owned).collect();
    code_in_parts(id, path, parts, cx).text_small()
}

/// Shows a text of a computer that goes on in the next line only between its parts.
fn code_in_parts(
    id: &'static str,
    whole: SharedString,
    parts: Vec<String>,
    cx: &App,
) -> impl IntoElement + Styled + use<> {
    let parts = parts.into_iter().map(|part| div().max_w_full().child(part));
    // Code begins at the left in every language.
    h_flex()
        .id(id)
        .test_support()
        .role(Role::Label)
        .aria_label(whole)
        .flex_wrap()
        .w_full()
        .min_w_0()
        .font_family(cx.theme().mono_font_family.clone())
        .children(parts)
}

/// Cuts a command after each space, and the name of a type after each `::`. Nothing of it gets lost.
fn parts_of_command(command: &str) -> Vec<String> {
    let words = command.split_inclusive(' ');
    let parts = words.flat_map(|word| word.split_inclusive("::"));
    parts.map(ToOwned::to_owned).collect()
}

/// Cuts a path after each separator. Nothing of it gets lost.
fn parts_of_path(path: &str) -> impl Iterator<Item = &str> {
    path.split_inclusive(['/', '\\'])
}

/// Whether the window has so little room for its text that the buttons of a line stand below its words.
pub(crate) fn is_tight(window: &Window) -> bool {
    window.viewport_size().width < rems(TIGHT).to_pixels(window.rem_size())
}

/// The most room that a [`line`] takes beside something that has to stay in sight, in root sizes. Between two panels a
/// button can go below the words.
pub(crate) const LINE_ROOM: f32 = 7.25;

/// Makes a line for a window without room for more than a few words and one button. It is one line in every
/// language and font. A screen reader hears all the words.
pub(crate) fn short_line(
    id: &'static str,
    (colour, icon): (Hsla, impl Into<Icon>),
    short: SharedString,
    words: LiveRegion,
    button: Option<Button>,
    cx: &App,
) -> AnyElement {
    h_flex()
        .id(id)
        .test_support()
        .occlude()
        .relative()
        .flex_row_dir(cx)
        .w_full()
        .gap_2()
        .px_2()
        .py_1()
        .bg(cx.theme().background.blend(colour.opacity(0.1)))
        .border_t_1()
        .border_color(colour)
        .child(mark(icon).text_color(colour))
        .child(
            div()
                .id("short-words")
                .test_support()
                // As in a [`line`]. Two lines of words leave the tools over the view free.
                .line_height(relative(1.3))
                .flex_1()
                .min_w_0()
                .child(short)
                .truncate(),
        )
        .children(button.map(Styled::flex_shrink_0))
        .child(div().absolute().size_0().overflow_hidden().child(words))
        .into_any_element()
}

/// Makes a line that says what is wrong, with the buttons that repair it. Put it over something, so that nothing moves
/// when it comes, and in a column that says how high it may become. Words that do not fit scroll, and the buttons stay
/// in sight. What is behind it hears no pointer.
pub(crate) fn line(
    id: &'static str,
    (colour, icon): (Hsla, impl Into<Icon>),
    words: LiveRegion,
    scroll: &ScrollHandle,
    buttons: impl IntoIterator<Item = Button>,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let words = div()
        .id("line-text")
        .test_support()
        .w_full()
        // As in the designs. The usual distance between lines takes a quarter more room.
        .line_height(relative(1.3))
        .child(words);
    let words = reading::text("line-words", scroll, [words.into_any_element()]);
    let words = v_flex().flex_1().min_w_0().min_h_0().child(words);
    let mark = mark(icon).text_color(colour);
    let row = h_flex().flex_row_dir(cx).gap_2();
    let line = if is_tight(window) {
        // The height of one line of words at least, and the mark is in the first one.
        let row = row.items_stretch().w_full().min_h(rems(1.25));
        let buttons = h_flex()
            .flex_row_dir(cx)
            .flex_wrap()
            .gap_2()
            .children(buttons);
        v_flex()
            .min_h_0()
            .child(row.child(mark).child(words))
            .child(buttons.w_full().flex_shrink_0())
    } else {
        let words = words.max_h(rems(4.5));
        let words = h_flex().flex_row_dir(cx).gap_2().child(mark).child(words);
        row.flex_wrap()
            .flex_shrink_0()
            .child(words.flex_1().min_w(rems(10.)).max_w_full())
            .children(buttons)
    };
    let line = line
        .id(id)
        .test_support()
        .occlude()
        .w_full()
        .gap_2()
        .px_3()
        .py_1()
        .bg(cx.theme().background.blend(colour.opacity(0.1)))
        .border_t_1()
        .border_color(colour);
    reading::scrolls_with_keys(line, scroll).into_any_element()
}

/// Makes a mark at the start of a row, as wide as every other one.
pub(crate) fn mark(icon: impl Into<Icon>) -> Icon {
    icon.into().size(rems(1.25)).flex_shrink_0()
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "windows have their size in pixels"
)]
mod tests {
    use std::cell::Cell;
    use std::time::Duration;

    use gpui_kit::component::Root;
    use gpui_kit::test::{TestEventExt, TestWindowExt};
    use gpui_kit::{
        AppContext, Bounds, Context, Pixels, Point, Render, ScaledPixels, TestAppContext, Window,
        point, px, size,
    };

    use super::*;
    use crate::project::RunGame;
    use crate::theme::{InterfaceSize, Look, set_look};

    #[test]
    fn a_path_breaks_only_after_a_separator() {
        for (path, expected) in [
            (
                r"C:\Users\a-b c\cache",
                &[r"C:\", r"Users\", r"a-b c\", "cache"][..],
            ),
            ("/Users/ann/", &["/", "Users/", "ann/"]),
            (r"\\server\games", &[r"\", r"\", r"server\", "games"]),
            ("cache", &["cache"]),
        ] {
            let parts: Vec<_> = parts_of_path(path).collect();
            assert_eq!(parts, expected);
        }
    }

    #[test]
    fn a_command_keeps_every_sign_in_its_parts() {
        let line = "app.add_plugins(bevy::pbr::Plugin::default());";
        let parts = ["app.add_plugins(bevy::", "pbr::", "Plugin::", "default());"];
        assert_eq!(parts_of_command(line), parts);
        assert_eq!(
            parts_of_command("cargo add bevy"),
            ["cargo ", "add ", "bevy"]
        );
    }

    struct Corner(SharedString);

    impl Render for Corner {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let button = Button::new("off")
                .child("Create")
                .off_because(Some(&self.0));
            div()
                .size_full()
                .flex()
                .items_end()
                .justify_end()
                .child(button)
        }
    }

    /// The system can give a reason of any length, also with a long path in it.
    #[gpui_kit::test]
    fn the_longest_reason_stays_in_the_smallest_window(cx: &mut TestAppContext) {
        cx.update(crate::start);
        let look = Look {
            size: InterfaceSize::new(200),
            ..Look::default()
        };
        cx.update(|cx| set_look(look, cx));
        let words = "The disk is full, and this one word goes on. ".repeat(4);
        for reason in [words, format!("/{}", "a-long-name".repeat(14))] {
            let window = cx.add_window(|window, cx| {
                let page = cx.new(|_| Corner(reason.clone().into()));
                Root::new(page, window, cx)
            });
            cx.simulate_window_resize(window.into(), size(px(800.), px(500.)));
            let mut boxes = |at: Option<Point<Pixels>>| {
                cx.update_window(window.into(), |_, window, cx| {
                    window.render_frame(cx);
                    let place = at.unwrap_or_else(|| window.find("off").bounds().center());
                    window.pointer_move(place, None, cx);
                })
                .unwrap();
                cx.executor().advance_clock(Duration::from_secs(2));
                cx.run_until_parked();
                cx.update_window(window.into(), |_, window, cx| {
                    window.render_frame(cx);
                    let scale = window.scale_factor();
                    let quads = window.painted_quads().into_iter();
                    quads
                        .map(|quad| quad.bounds.map(|it| px(it.as_f32() / scale)))
                        .collect::<Vec<_>>()
                })
                .unwrap()
            };
            let before = boxes(Some(point(px(1.), px(1.))));
            let after = boxes(None);
            let new: Vec<_> = after.iter().filter(|it| !before.contains(it)).collect();
            assert!(!new.is_empty(), "no tip came");
            let room = Bounds::new(Point::default(), size(px(800.), px(500.))).dilate(px(0.5));
            for tip in new {
                let is_inside = room.contains(&tip.origin) && room.contains(&tip.bottom_right());
                assert!(is_inside, "{tip:?}");
            }
        }
    }

    /// Its reason goes while the pointer rests on it.
    struct Changes(Rc<Cell<bool>>);

    impl Render for Changes {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let is_off = Rc::clone(&self.0);
            let reason = move |_: &App| is_off.get().then(|| Text::new("game.run_after_trust"));
            let button = Button::new("changes").child("Run");
            let button = button.with_name_or_reason(Text::new("game.run"), &RunGame, reason, cx);
            div().size_full().p_8().child(button)
        }
    }

    #[gpui_kit::test]
    fn an_open_tip_follows_its_button(cx: &mut TestAppContext) {
        cx.update(crate::start);
        let is_off = Rc::new(Cell::new(true));
        let of = Rc::clone(&is_off);
        let window = cx.add_window(|window, cx| {
            let page = cx.new(|_| Changes(of));
            Root::new(page, window, cx)
        });
        let point_at = |is_there: bool, cx: &mut TestAppContext| {
            cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                let button = window.find("changes").bounds().center();
                let place = if is_there {
                    button
                } else {
                    point(px(1.), px(1.))
                };
                window.pointer_move(place, None, cx);
            })
            .unwrap();
            cx.executor().advance_clock(Duration::from_secs(2));
            cx.run_until_parked();
        };
        let boxes = |cx: &mut TestAppContext| {
            let drawn = cx.update_window(window.into(), |_, window, cx| {
                window.render_frame(cx);
                let quads = window.painted_quads().into_iter();
                quads.map(|quad| quad.bounds).collect::<Vec<_>>()
            });
            drawn.unwrap()
        };
        // The tip is what is there only while the pointer rests on the button.
        let width = |with: Vec<Bounds<ScaledPixels>>, without: &[Bounds<ScaledPixels>]| {
            let tip = with.into_iter().filter(|it| !without.contains(it));
            tip.map(|it| it.size.width.as_f32()).fold(0., f32::max)
        };
        point_at(false, cx);
        let without = boxes(cx);
        point_at(true, cx);
        let of_the_reason = width(boxes(cx), &without);
        is_off.set(false);
        let now = boxes(cx);
        point_at(false, cx);
        let without = boxes(cx);
        let of_the_name = width(now, &without);
        assert!(0. < of_the_name, "the tip stays");
        assert!(of_the_name < of_the_reason, "{of_the_name} {of_the_reason}");
    }
}
