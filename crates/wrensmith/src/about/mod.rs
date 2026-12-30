// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The About window: what this app is, and the facts a report of a problem needs.

mod computer;
mod facts;

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::description_list::DescriptionList;
use gpui_kit::component::label::Label;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme, Sizable, StyledExt, WindowExt, h_flex, v_flex};
use gpui_kit::{
    Action, AnyWindowHandle, App, AppContext, Axis, Bounds, ClickEvent, ClipboardItem, Context,
    Div, Entity, FocusHandle, Global, Image, InteractiveElement, IntoElement, OperatingSystem,
    ParentElement, Rems, Render, Role, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Task, Window, WindowBounds, WindowId, WindowOptions, actions, div, img,
    prelude::FluentBuilder, px, rems, size,
};

use crate::app::{OpenLicence, OpenLicences, OpenSource, OpenWebsite, logo};
use crate::language::Text;
use crate::menus::{MenuName, Menus, Place, SYSTEM};
use crate::pieces::at_start;
use crate::tasks;
use crate::theme::{self, TextSizes, scaled};
use crate::window::places::{self, Remembered, Which};
use crate::window::{CloseWindow, closes_window};
use crate::{APP_NAME, preferences, window};
use facts::Facts;

actions!(
    wrensmith,
    [
        /// Shows the About window.
        About,
    ]
);

/// The key contexts of the window: the one of every window, and its own.
const CONTEXTS: &str = "Wrensmith AboutWindow";
const CONTEXT: &str = "AboutWindow";

const TITLE: Text = Text::new("about.title");

pub(crate) fn connect(cx: &mut App) {
    // A menu acts while the window in front is busy, and that can be About itself.
    cx.on_action(|_: &About, cx| cx.defer(open));
}

pub(crate) fn add_items(menus: &mut Menus) {
    let place = if menus.is_mac() {
        Place(MenuName::App, 10, 10)
    } else {
        Place(MenuName::Help, 90, 10)
    };
    menus.item(place, Text::new("menu.app.about"), About);
    menus.shortcut("escape", Box::new(CloseWindow), CONTEXT);
}

/// As long as `Clipboard` of GPUI Kit shows it.
const SHOWS_COPIED: Duration = Duration::from_secs(2);

/// A window narrower than this puts each fact below its name.
const NARROW: Rems = Rems(26.);

/// Whether the About window is there. There is at most one.
#[derive(Default)]
enum Shown {
    #[default]
    No,
    Opening,
    Yes(AnyWindowHandle),
}

impl Global for Shown {}

/// Opens the About window, or brings the open one to the front.
fn open(cx: &mut App) {
    match cx.default_global::<Shown>() {
        Shown::Opening => return,
        Shown::Yes(handle) => {
            let handle = *handle;
            let front = handle.update(cx, |_, window, _| window.activate_window());
            if front.is_ok() {
                return;
            }
        }
        Shown::No => {}
    }
    cx.set_global(Shown::Opening);
    let options = places::restore(&Which::About, options(SYSTEM, cx), cx);
    let opening = gpui_kit::open_window(options, cx, |window, cx| {
        cx.set_global(Shown::Yes(window.window_handle()));
        cx.new(|cx| AboutWindow::new(window, cx))
    });
    let task = cx.spawn(async move |cx| {
        if opening.await.is_err() {
            cx.update(failed);
        }
    });
    tasks::keep(task, cx);
}

/// Returns the id of the About window while it is open.
pub(crate) fn window_id(cx: &App) -> Option<WindowId> {
    match cx.try_global::<Shown>()? {
        Shown::Yes(handle) => Some(handle.window_id()),
        Shown::No | Shown::Opening => None,
    }
}

fn failed(cx: &mut App) {
    cx.set_global(Shown::No);
    let place = cx
        .active_window()
        .or_else(|| cx.windows().into_iter().next());
    if let Some(place) = place {
        // NOTE: no specification governs this: our own design. A window that has just
        // closed has nobody left to tell.
        drop(place.update(cx, |_, window, cx| {
            window.push_notification(Notification::error(Text::new("about.failed")), cx);
        }));
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "the system places and limits windows in pixels"
)]
fn options(system: OperatingSystem, cx: &App) -> WindowOptions {
    // Everything is in view. The bar that we draw on Windows takes room from it.
    let draws_bar = system == OperatingSystem::Windows;
    let height = if draws_bar { 430. } else { 395. };
    let wanted = size(scaled(520., cx), scaled(height, cx));
    // Large text can want more than the screen has, and its bars need some room too.
    let screen = cx
        .primary_display()
        .map(|it| it.bounds().size.map(|side| side * 0.9));
    let wanted = screen.map_or(wanted, |screen| wanted.min(&screen));
    let bounds = Bounds::centered(None, wanted, cx);
    let options = if draws_bar {
        window::options_with_title_bar(TITLE, cx)
    } else {
        window::options(TITLE, cx)
    };
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(360.), px(320.))),
        is_minimizable: false,
        ..options
    }
}

struct AboutWindow {
    facts: Facts,
    /// Reads what only the system knows. It is gone when that is there.
    reading: Option<Task<()>>,
    /// Runs while the button says that the facts were copied.
    copied: Option<Task<()>>,
    logo: Arc<Image>,
    focus: FocusHandle,
    /// The main button, which has the focus first.
    close: FocusHandle,
    _place: Option<Entity<Remembered>>,
    _subscriptions: [Subscription; 3],
}

impl AboutWindow {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let close = cx.focus_handle();
        close.focus(window, cx);
        let compositor = cx.compositor_name().to_owned();
        let read = cx.background_spawn(async move { Computer::read(&compositor) });
        // Wayland knows the graphics card only after the first frame.
        cx.on_next_frame(window, |this, window, cx| {
            if let Some(card) = window.gpu_specs() {
                this.facts.graphics_card = computer::graphics_card(&card);
                cx.notify();
            }
        });
        Self {
            facts: Facts::of_the_app(),
            copied: None,
            reading: Some(cx.spawn(async move |this, cx| {
                let read = read.await;
                // Fails when the window closed in the meantime.
                drop(this.update(cx, |this, cx| {
                    this.facts.system = Some(read.system);
                    if read.graphics_card.is_some() {
                        this.facts.graphics_card = read.graphics_card;
                    }
                    this.reading = None;
                    cx.notify();
                }));
            })),
            logo: logo::large(),
            focus: cx.focus_handle(),
            close,
            _place: Remembered::new(Which::About, window, cx),
            _subscriptions: [
                theme::follow_system(window, cx),
                preferences::look_again_with(window, cx),
                window::follow_language(TITLE, window, cx),
            ],
        }
    }

    /// The bar that we draw, with only the button that this window needs.
    fn title_bar(is_narrow: bool, cx: &App) -> impl IntoElement + use<> {
        // Beside the button, large text can leave room for no letter at all.
        let title = (!is_narrow).then(|| Label::new(TITLE).min_w_0().truncate());
        window::title_bar(cx)
            .window_controls(false)
            .child(div().flex_1().min_w_0().children(title))
            .child(
                Button::new("close-window")
                    .ghost()
                    .icon(IconName::WindowClose)
                    // As the button of Windows itself. Escape and the other button close too.
                    .tab_stop(false)
                    .accessibility_label(Text::new("about.close"))
                    .on_click(close),
            )
    }

    fn heading(&self, is_narrow: bool, cx: &App) -> Div {
        let row = div().flex().flex_shrink_0().gap_5();
        let row = if is_narrow {
            row.flex_col()
        } else {
            row.flex_row_dir(cx).items_center()
        };
        row.child(at_start(img(Arc::clone(&self.logo)).size_20(), cx).w_auto())
            .child(
                v_flex()
                    .min_w_0()
                    .gap_1p5()
                    .child(Label::new(APP_NAME).text_2xl().font_semibold())
                    .child(
                        Label::new(Text::new("about.tagline"))
                            .text_color(cx.theme().muted_foreground),
                    ),
            )
    }

    fn list(&self, is_narrow: bool, cx: &App) -> DescriptionList {
        let layout = if is_narrow {
            Axis::Vertical
        } else {
            Axis::Horizontal
        };
        let list = DescriptionList::new()
            .large()
            .columns(1)
            .bordered(false)
            .layout(layout)
            .label_width(rems(8.));
        let muted = cx.theme().description_list_label_foreground;
        let rows = self.facts.rows().into_iter().enumerate();
        rows.fold(list, |list, (row, (name, value))| {
            // Labels, because a screen reader does not read the plain text of a list.
            let name = Label::new(name).id(("name", row)).text_color(muted);
            let value = Label::new(value).id(("value", row));
            list.item(name.into_any_element(), value.into_any_element(), 1)
        })
    }

    /// Puts the facts on the clipboard, and shows that for a moment.
    fn copy(&mut self, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(self.facts.text()));
        self.copied = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SHOWS_COPIED).await;
            // Fails when the window closed in the meantime.
            drop(this.update(cx, |this, cx| {
                this.copied = None;
                cx.notify();
            }));
        }));
        cx.notify();
    }

    fn footer(&self, cx: &Context<Self>) -> Div {
        // NOTE: gpui-component 1.2.0, `clipboard.rs`: `Clipboard` always looks like plain text.
        let copy = Button::new("copy")
            .tooltip(Text::new("about.copy_tip"))
            .on_click(cx.listener(|this, _, _, cx| this.copy(cx)));
        let copy = if self.copied.is_some() {
            copy.icon(IconName::Check).label(Text::new("about.copied"))
        } else {
            copy.label(Text::new("about.copy"))
        };
        h_flex()
            .flex_row_dir(cx)
            .flex_shrink_0()
            .flex_wrap()
            .justify_end()
            .gap_2()
            .child(copy)
            .child(
                Button::new("close")
                    .primary()
                    .track_focus(&self.close)
                    .label(Text::new("about.close"))
                    .on_click(close),
            )
    }
}

/// What the app asks the system, away from the interface.
struct Computer {
    system: SharedString,
    /// Nothing where GPUI tells it.
    graphics_card: Option<SharedString>,
}

impl Computer {
    fn read(compositor: &str) -> Self {
        Self {
            system: computer::system(compositor),
            #[cfg(target_os = "macos")]
            graphics_card: computer::graphics_card_of_a_mac(),
            #[cfg(not(target_os = "macos"))]
            graphics_card: None,
        }
    }
}

fn close(_: &ClickEvent, window: &mut Window, cx: &mut App) {
    window.dispatch_action(Box::new(CloseWindow), cx);
}

impl Render for AboutWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Large text in a small window leaves no room for two things beside each other.
        let is_narrow = window.viewport_size().width < NARROW.to_pixels(window.rem_size());
        let draws_bar = window::draws_title_bar(SYSTEM, window);
        closes_window(v_flex())
            .key_context(CONTEXTS)
            .track_focus(&self.focus)
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .text_normal()
            .when(draws_bar, |this| this.child(Self::title_bar(is_narrow, cx)))
            .child(
                v_flex()
                    .id("about")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_6()
                    .gap_5()
                    .child(self.heading(is_narrow, cx))
                    .child(div().flex_shrink_0().child(self.list(is_narrow, cx)))
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .flex_shrink_0()
                            .flex_wrap()
                            .gap_4()
                            .child(link("website", Text::new("about.website"), OpenWebsite))
                            .child(link("source", Text::new("about.source_code"), OpenSource))
                            .child(link("licence", Text::new("about.licence"), OpenLicence))
                            .child(link("licences", Text::new("about.licences"), OpenLicences)),
                    )
                    // Large text would leave no room for the facts above a fixed row.
                    .when(is_narrow, |this| this.child(self.footer(cx))),
            )
            .when(!is_narrow, |this| {
                this.child(
                    self.footer(cx)
                        .p_4()
                        .border_t_1()
                        .border_color(cx.theme().border),
                )
            })
    }
}

// The Link of GPUI Kit 1.2.0 cannot be reached with the keyboard, and a button can.
fn link(id: &'static str, text: Text, action: impl Action) -> Button {
    Button::new(id)
        .link()
        .compact()
        .role(Role::Link)
        .accessibility_label(text)
        // The label of a button is always one line, and this text continues on the next.
        .h_auto()
        .max_w_full()
        .child(
            div()
                .min_w_0()
                .whitespace_normal()
                .child(SharedString::from(text)),
        )
        .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
}

#[cfg(test)]
mod tests {
    use gpui_kit::{OperatingSystem, TestAppContext};

    use super::options;
    use crate::theme::{InterfaceSize, Look, set_look};

    #[gpui_kit::test]
    fn windows_leaves_the_title_bar_to_the_app(cx: &mut TestAppContext) {
        cx.update(crate::start);
        for (system, ours) in [
            (OperatingSystem::Windows, true),
            (OperatingSystem::Mac, false),
            (OperatingSystem::Linux, false),
        ] {
            let options = cx.update(|cx| options(system, cx));
            let bar = options.titlebar.unwrap();
            assert_eq!(bar.appears_transparent, ours, "{system:?}");
            assert!(bar.title.is_some(), "the taskbar shows the title");
        }
    }

    #[gpui_kit::test]
    fn the_window_opens_larger_for_large_text_and_never_larger_than_the_screen(
        cx: &mut TestAppContext,
    ) {
        cx.update(crate::start);
        let opens = |percent| {
            cx.update(|cx| {
                let size = InterfaceSize::new(percent);
                set_look(
                    Look {
                        size,
                        ..Look::default()
                    },
                    cx,
                );
                let options = options(OperatingSystem::Mac, cx);
                let screen = cx.primary_display().unwrap().bounds().size;
                (options.window_bounds.unwrap().get_bounds().size, screen)
            })
        };
        let (normal, _) = opens(100);
        let (large, screen) = opens(200);
        assert!(large.width > normal.width * 1.5, "{large:?}");
        assert!(large.height > normal.height * 1.5, "{large:?}");
        assert!(large.width <= screen.width && large.height <= screen.height);
    }
}
