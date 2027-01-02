// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What stands in the tab of a scene while there is no picture of it.

use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Rems, SharedString,
    Styled, Window, div, relative, rems,
};
use wrensmith_project::trust::TrustEnded;

use super::add::Add;
use super::view::SceneView;
use super::{reasons, words};
use crate::engine::Status;
use crate::language::Text;
use crate::pieces::{LINE_ROOM, at_start, button, card, text};
use crate::window::reading;

/// What a person can do about it.
#[derive(Clone, Copy)]
enum Way {
    Decide,
    OpenAgain,
    StartAgain,
    ShowThis,
    /// Opens the list of what can be added.
    Add,
}

/// What the card says.
struct Says {
    title: Text,
    more: Option<SharedString>,
    way: Option<Way>,
    /// What stands below it, which a person can only do something about after that.
    below: Option<(Text, SharedString)>,
    /// It goes on by itself.
    is_busy: bool,
}

impl Says {
    fn busy(title: Text) -> Self {
        Self {
            title,
            more: None,
            way: None,
            below: None,
            is_busy: true,
        }
    }

    fn stands(title: Text, more: impl Into<SharedString>, way: Way) -> Self {
        Self {
            title,
            more: Some(more.into()),
            way: Some(way),
            below: None,
            is_busy: false,
        }
    }

    fn of(status: Status<'_>, gone: Option<TrustEnded>, is_live: bool) -> Option<Self> {
        Some(match status {
            Status::Opens | Status::Starts { .. } if let Some(why) = gone => match why {
                // On some systems nobody can tell that it is another folder, so a person can look.
                TrustEnded::Closed => Self::stands(
                    Text::new("project.closed"),
                    Text::new("scene.closed"),
                    Way::Decide,
                ),
                TrustEnded::TookTooLong => Self {
                    more: Some(Text::new("scene.waits_for_the_look").into()),
                    ..Self::busy(Text::new("project.too_long"))
                },
                _ => Self {
                    more: Some(Text::new("scene.away").into()),
                    ..Self::busy(Text::new("project.away"))
                },
            },
            Status::NotTrusted => Self::stands(
                Text::new("build.title.not_trusted"),
                Text::new("scene.not_trusted"),
                Way::Decide,
            ),
            Status::LeftClosed(why) => Self::stands(
                Text::new("scene.left_closed.title"),
                why.map_or_else(|| Text::new("scene.left_closed.text").into(), reasons::told),
                Way::OpenAgain,
            ),
            Status::Refused(why) => Self::stands(
                Text::new("scene.refused.title"),
                words::refusal(why),
                Way::OpenAgain,
            ),
            Status::RefusedAndGaveUp(refusal, why) => Self {
                below: Some((Text::new("scene.refused.title"), words::refusal(refusal))),
                ..Self::stands(
                    Text::new("scene.gave_up.title"),
                    words::gave_up(why),
                    Way::StartAgain,
                )
            },
            Status::TookTooLong => Self::stands(
                Text::new("scene.too_long.title"),
                Text::new("scene.too_long.text"),
                // The same engine can still be at it.
                Way::StartAgain,
            ),
            Status::GaveUp(why) => Self::stands(
                Text::new("scene.gave_up.title"),
                words::gave_up(why),
                Way::StartAgain,
            ),
            Status::NotInFront => Self::stands(
                Text::new("scene.not_in_front.title"),
                Text::new("scene.not_in_front.text"),
                Way::ShowThis,
            ),
            Status::Starts { is_again: false } => Self::busy(Text::new("scene.starts")),
            Status::Starts { is_again: true } => Self {
                more: Some(Text::new("scene.starts_again.text").into()),
                ..Self::busy(Text::new("scene.starts_again.title"))
            },
            Status::Silent => Self {
                is_busy: true,
                ..Self::stands(
                    Text::new("scene.busy.title"),
                    Text::new("scene.busy.text"),
                    Way::StartAgain,
                )
            },
            Status::IsOpen {
                is_preparing: true, ..
            } => Self {
                more: Some(Text::new("scene.preparing.text").into()),
                ..Self::busy(Text::new("scene.preparing.title"))
            },
            Status::IsOpen { is_empty: true, .. } => Self::stands(
                Text::new("scene.empty.title"),
                Text::new("scene.empty.text"),
                Way::Add,
            ),
            Status::IsOpen { .. } if is_live => return None,
            Status::IsOpen { .. } | Status::Opens => Self::busy(Text::new("scene.opens")),
        })
    }
}

impl SceneView {
    /// Says why there is no picture, or only an old one, and what a person can do.
    ///
    /// It stays clear of a line at the bottom, and only moves for it when there is no room for both.
    pub(super) fn card(
        &self,
        has_line: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let status = self.engine.read(cx).status(&self.scene, cx);
        let gone = self.project.read(cx).gone();
        let says = Says::of(status, gone, self.is_live(cx))?;
        let spinner = says.is_busy.then(|| Spinner::new().small());
        let more = says.more.map(|more| text("what", more));
        let way = says.way.map(|way| at_start(Self::button(way, cx), cx));
        let below = says.below.map(|(title, more)| {
            v_flex()
                .w_full()
                .p_4()
                .gap_3()
                .border_t_1()
                .border_color(cx.theme().border)
                .child(text("title-below", title).font_semibold())
                .child(text("what-below", more))
        });
        let says = v_flex()
            .w_full()
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .flex_row_dir(cx)
                    .w_full()
                    .gap_3()
                    .children(spinner)
                    .child(
                        div().flex_1().min_w_0().child(
                            LiveRegion::new("scene-title", says.title)
                                .w_full()
                                .font_semibold(),
                        ),
                    ),
            )
            .children(more)
            .children(way);
        let card = card(cx)
            .id("scene-card")
            .test_support()
            .max_w(rems(32.))
            .mx_auto()
            .flex_shrink_0()
            .child(says)
            .children(below);
        let line = rems(if has_line { LINE_ROOM } else { 0. });
        let room = |basis: Rems| div().flex_grow_1().flex_shrink_1().flex_basis(basis);
        let page = v_flex()
            .id("scene-page")
            .p_4()
            .child(room(line))
            .child(card)
            .child(room(rems(0.)));
        Some(
            v_flex()
                .absolute()
                .inset_0()
                // Large text can be higher than the panel.
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .child(reading::page(page, window, cx)),
                )
                // The line is here, and never on more than half of a small view.
                .child(div().flex_shrink_0().h(line).max_h(relative(0.5)))
                .into_any_element(),
        )
    }

    fn button(way: Way, cx: &Context<Self>) -> Button {
        let (id, name) = match way {
            Way::Decide => ("decide", Text::new("build.ask_about_trust")),
            Way::OpenAgain => ("open-again", Text::new("scene.open_again")),
            Way::StartAgain => ("start-again", Text::new("scene.start_again")),
            Way::ShowThis => ("show-this", Text::new("scene.show_this")),
            Way::Add => ("add-first", Text::new("add.command")),
        };
        button(id, name)
            .primary()
            .on_click(cx.listener(move |this, _, window, cx| {
                // The button goes with the card.
                this.focus.focus(window, cx);
                let scene = &this.scene;
                match way {
                    Way::Decide => this.project.update(cx, |project, cx| project.ask_again(cx)),
                    Way::OpenAgain => this
                        .engine
                        .update(cx, |engine, cx| engine.open_again(scene, cx)),
                    Way::StartAgain => this.engine.update(cx, crate::engine::Engine::start_again),
                    Way::ShowThis => this.engine.update(cx, |engine, cx| engine.show(scene, cx)),
                    Way::Add => window.dispatch_action(Box::new(Add), cx),
                }
                this.tell_focus(window, cx);
            }))
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::SharedString;
    use wrensmith_project::trust::TrustEnded;

    use super::Says;
    use crate::engine::Status;

    /// It goes on by itself, so there is no button and no word about something broken.
    #[test]
    fn a_scene_waits_for_a_look_that_took_too_long() {
        for status in [Status::Opens, Status::Starts { is_again: false }] {
            let says = Says::of(status, Some(TrustEnded::TookTooLong), false).unwrap();
            assert!(says.is_busy && says.way.is_none());
            assert_eq!(
                SharedString::from(says.title),
                "Wrensmith could not look at all of this project yet"
            );
            assert!(
                says.more
                    .unwrap()
                    .ends_with("looks again, and then the scene opens.")
            );
        }
    }
}
