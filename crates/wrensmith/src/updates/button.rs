// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The button that is there only when a new version is.

use gpui_kit::assets::IconName;
use gpui_kit::component::Sizable;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::{
    App, Context, Entity, IntoElement, Render, SharedString, Subscription, Window, div, rems,
};
use gpui_kit::{ParentElement, prelude::FluentBuilder};
use wrensmith_update::{State, Step};

use super::{Updating, the, window, words};
use crate::bars::{self, Spot};
use crate::language::Text;
use crate::pieces::{WithIcon, WithTip};
use crate::theme::TextSizes;

/// A narrower window has no room for the words beside everything else in the bar.
const NARROW: f32 = 40.;

struct InTheBar {
    updating: Entity<Updating>,
    _changes: Subscription,
}

pub(crate) fn add(cx: &mut App) {
    bars::add(
        Spot::Update,
        |_, cx: &mut Context<InTheBar>| {
            let updating = the(cx);
            InTheBar {
                _changes: cx.observe(&updating, |_, _, cx| cx.notify()),
                updating,
            }
        },
        cx,
    );
}

impl Render for InTheBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_narrow = window.viewport_size().width < rems(NARROW).to_pixels(window.rem_size());
        div().children(button("update", self.updating.read(cx), is_narrow))
    }
}

/// Returns the button for what is known now, or nothing when there is nothing to tell.
pub(crate) fn update_button(id: &'static str, updating: &Updating) -> Option<Button> {
    button(id, updating, false)
}

/// Does the same. A short one has its words in the tip.
fn button(id: &'static str, updating: &Updating, is_short: bool) -> Option<Button> {
    let (icon, says, is_wrong) = says(updating.state())?;
    let button = Button::new(id)
        .outline()
        .small()
        .text_small()
        .accessibility_label(says.clone())
        .map(|button| {
            if is_short {
                button.only_icon_at_bottom(icon).with_tip(says)
            } else {
                button.icon_and_words(icon, says)
            }
        })
        .map(|button| {
            if is_wrong {
                button.warning()
            } else {
                button.success()
            }
        });
    Some(button.on_click(|_, _, cx| cx.defer(window::show)))
}

/// Returns the mark and the words, and whether something went wrong.
fn says(state: &State) -> Option<(IconName, SharedString, bool)> {
    let good = |icon, says| Some((icon, says, false));
    match state {
        State::Offered(offer) | State::Checking { offer: Some(offer) } => {
            let version = offer.version.to_string();
            let says = Text::new("updates.button.new").with(&[("version", &version)]);
            good(IconName::ArrowDownToLine, says)
        }
        State::Downloading { amount, .. } => {
            good(IconName::ArrowDownToLine, words::short_amount(*amount))
        }
        State::Preparing(_) => good(
            IconName::ArrowDownToLine,
            Text::new("updates.button.preparing").into(),
        ),
        State::Ready(_) => good(
            IconName::RefreshCw,
            Text::new("updates.button.restart").into(),
        ),
        // Whoever asked has seen it in the window, and nothing of an update began.
        State::Failed {
            step: Step::Check, ..
        } => None,
        State::Failed { .. } => {
            let says = Text::new("updates.button.failed").into();
            Some((IconName::TriangleAlert, says, true))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::SystemTime;

    use wrensmith_update::{Amount, Problem, State, Step};

    use super::says;
    use crate::updates::words::tests::offer;

    #[test]
    fn the_button_is_there_only_for_a_new_version() {
        let offer = || Arc::new(offer());
        let failed = |step| State::Failed {
            step,
            problem: Arc::new(Problem::DiskFull("full".into())),
            offer: Some(offer()),
        };
        let loading = |done, total| State::Downloading {
            offer: offer(),
            amount: Amount { done, total },
        };
        let checked = SystemTime::UNIX_EPOCH;
        for (state, expected) in [
            (State::Unknown, None),
            (State::Checking { offer: None }, None),
            (State::Newest { checked }, None),
            (State::Declined(offer()), None),
            (failed(Step::Check), None),
            (State::Offered(offer()), Some("Update to 0.3.0")),
            (
                State::Checking {
                    offer: Some(offer()),
                },
                Some("Update to 0.3.0"),
            ),
            (
                loading(31_000_000, Some(48_000_000)),
                Some("Downloading 64%"),
            ),
            (loading(31_000_000, None), Some("Downloading 31 MB")),
            (State::Preparing(offer()), Some("Preparing the update")),
            (State::Ready(offer()), Some("Restart to update")),
            (failed(Step::Download), Some("Update failed")),
            (failed(Step::PutInPlace), Some("Update failed")),
        ] {
            let found = says(&state).map(|(_, says, _)| says);
            assert_eq!(found.as_deref(), expected, "{state:?}");
        }
    }
}
