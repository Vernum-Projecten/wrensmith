// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The small picture of what the selected camera sees, in a corner of the view.
//!
//! The engine draws it into the picture of the view, at the place that it gets with the size of the view. Here it is
//! painted from there, in a card that covers that place.

use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::Button;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::{ActiveTheme, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, Corners, Entity, FocusHandle, InteractiveElement,
    IntoElement, ParentElement, Pixels, RenderImage, Role, SharedString, Size,
    StatefulInteractiveElement, Styled, Window, canvas, div, point, relative, size,
};
use wrensmith_link::message::{
    CameraInGame, DrawsIn, NamedThing, PathInProject, PixelArea, PixelSize, ThingNumber,
};
use wrensmith_project::Foreign;

use super::tools;
use super::view::{SceneView, between};
use crate::engine::{Aim, Engine};
use crate::language::Text;
use crate::pieces::{Flat, WithIcon, WithTip, is_tight, line, short_line};
use crate::theme::scaled;

/// How wide the card is, how high its title, and how far it is from the edges, in the pixels of the designs.
const WIDE: f32 = 300.;
const TITLE: f32 = 28.;
const EDGE: f32 = 10.;
/// The form of the usual window of a game.
const FORM: f32 = 9. / 16.;
/// The most of the room that the card covers.
const MOST_WIDE: f32 = 0.6;
const MOST_HIGH: f32 = 0.5;

/// What the card shows.
#[derive(Clone)]
pub(super) struct Small {
    engine: Entity<Engine>,
    scene: PathInProject,
    camera: ThingNumber,
    /// The keyboard goes there when the button goes.
    focus: FocusHandle,
    title: SharedString,
    /// What a player sees in another way.
    note: Option<SharedString>,
    /// How large its part of the window is, when it has one. The picture gets the form of it.
    part: Option<PixelSize>,
    /// The picture of the view, and where in it the small one is.
    picture: Option<(Arc<RenderImage>, PixelArea)>,
}

impl SceneView {
    /// Returns the small picture when one camera is selected and a person wants to see it.
    pub(super) fn small(&self, cx: &App) -> Option<Small> {
        let engine = self.engine.read(cx);
        let wants = engine.looks()?.show.camera_picture && self.is_live(cx);
        if !wants || engine.aim(&self.scene) != Some(Aim::Camera) {
            return None;
        }
        let [thing] = engine.selected(&self.scene) else {
            return None;
        };
        // The view itself shows it then.
        if engine.through(&self.scene) == Some(*thing) {
            return None;
        }
        let mut cameras = engine.aims(&self.scene)?.cameras.iter();
        let camera = cameras.find(|camera| camera.thing == *thing)?;
        let (title, note) = words(camera);
        Some(Small {
            engine: self.engine.clone(),
            scene: self.scene.clone(),
            camera: *thing,
            focus: self.focus.clone(),
            title,
            note,
            part: camera.part,
            picture: self.picture.clone().zip(self.small_at),
        })
    }
}

/// Returns the title, and the note that matters most.
fn words(camera: &CameraInGame) -> (SharedString, Option<SharedString>) {
    let sees = || Text::new("small_picture.title").into();
    let alone = || Text::new("small_picture.alone").into();
    let other = |of: &NamedThing, with_name: Text, without: Text| match &of.name {
        Some(name) => {
            let name = Foreign::<String>::from(name.as_str()).to_string();
            with_name.with(&[("name", &name)])
        }
        None => without.into(),
    };
    if !camera.is_on {
        return (sees(), Some(Text::new("small_picture.off").into()));
    }
    if camera.draws == DrawsIn::Elsewhere {
        return (sees(), Some(Text::new("small_picture.elsewhere").into()));
    }
    if let Some(under) = &camera.under {
        let (name, another) = (
            Text::new("small_picture.under"),
            Text::new("small_picture.under_another"),
        );
        return (alone(), Some(other(under, name, another)));
    }
    if let Some(over) = &camera.over {
        let (name, another) = (
            Text::new("small_picture.over"),
            Text::new("small_picture.over_another"),
        );
        return (alone(), Some(other(over, name, another)));
    }
    let is_part = camera.draws == DrawsIn::PartOfWindow;
    let note = is_part.then(|| Text::new("small_picture.part").into());
    (sees(), note)
}

/// Returns how large the card is, when it leaves enough of the view.
fn size_in(room: Size<Pixels>, cx: &App) -> Option<Size<Pixels>> {
    let (width, line) = (scaled(WIDE, cx), scaled(1., cx));
    let height = (width - line * 2.) * FORM + scaled(TITLE, cx) + line * 2.;
    let fits = width <= room.width * MOST_WIDE && height <= room.height * MOST_HIGH;
    fits.then(|| size(width, height))
}

impl SceneView {
    /// Says that the small picture has no room, also without a line over the view.
    pub(super) fn about_the_room(&self, window: &Window, cx: &App) -> Option<AnyElement> {
        let room = self.room.get();
        // Before the first picture nobody knows how large the view is.
        if room == Size::default() || size_in(room, cx).is_some() {
            return None;
        }
        let words = LiveRegion::new("why", Text::new("small_picture.no_room"));
        let looks = (cx.theme().muted_foreground, IconName::Video);
        Some(if is_tight(window) {
            let short = Text::new("small_picture.no_room_short").into();
            short_line("no-room-for-camera", looks, short, words, None, cx)
        } else {
            let scroll = &self.words;
            line("no-room-for-camera", looks, words, scroll, [], window, cx)
        })
    }
}

/// Puts the card into the lower left corner of the room above a line, or tells the engine that there is none. The room
/// begins where the view does.
pub(super) fn in_the_corner(small: Small) -> impl IntoElement {
    let place = move |room: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
        let Some(card) = size_in(room.size, cx) else {
            tell(&small.engine, &small.scene, None, cx);
            return None;
        };
        let edge = scaled(EDGE, cx);
        let at = point(room.left() + edge, room.bottom() - edge - card.height);
        let mut all = make(small, room.origin, cx).into_any_element();
        let space = card.map(AvailableSpace::Definite);
        all.prepaint_as_root(at, space, window, cx);
        Some(all)
    };
    canvas(place, |_, all, window, cx| {
        if let Some(mut all) = all {
            all.paint(window, cx);
        }
    })
    .flex_1()
    .min_h_0()
    .w_full()
}

fn tell(engine: &Entity<Engine>, scene: &PathInProject, at: Option<PixelArea>, cx: &mut App) {
    if engine.read(cx).needs_small(scene, at) {
        engine.update(cx, |engine, cx| engine.place_small(at, cx));
    }
}

fn make(small: Small, view: gpui_kit::Point<Pixels>, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let (card, letters) = (theme.popover, theme.popover_foreground);
    // The view behind it is dark in both themes, so the border is light in both.
    let border = if theme.mode.is_dark() { letters } else { card };
    let label = match &small.note {
        Some(note) => format!("{}. {note}", small.title).into(),
        None => small.title.clone(),
    };
    let (engine, scene, picture) = (small.engine, small.scene, small.picture);
    let (owner, camera, focus) = (engine.clone(), small.camera, small.focus);
    let look = Button::new("look-through")
        .flat(cx)
        .only_icon_in_row(IconName::Maximize)
        .accessibility_label(tools::LOOK)
        .with_tip(tools::LOOK)
        .on_click(move |_, window, cx| {
            focus.focus(window, cx);
            owner.update(cx, |engine, cx| engine.look_through(camera, cx));
        });
    let part = small.part;
    let inner = (theme.radius_lg - scaled(1., cx)).max(Pixels::ZERO);
    let screen = canvas(
        move |bounds, window, cx| {
            let place = part.map_or(bounds, |part| in_form(part, bounds));
            let at = area(place, view, window.scale_factor());
            tell(&engine, &scene, at, cx);
            place
        },
        move |bounds, place, window, _| {
            if let Some((picture, at)) = picture {
                // One with plain edges beside it does not reach the corners of the card.
                let radius = if place == bounds { inner } else { Pixels::ZERO };
                paint(picture, at, place, radius, window);
            }
        },
    );
    let words = |words: SharedString| div().px(scaled(10., cx)).truncate().child(words);
    v_flex()
        .id("small-picture")
        .test_support()
        // The view behind it hears nothing of the pointer.
        .occlude()
        .size_full()
        .bg(card)
        .text_color(letters)
        .border_1()
        .border_color(border)
        .rounded(theme.radius_lg)
        .shadow_md()
        .child(
            h_flex()
                .flex_row_dir(cx)
                .h(scaled(TITLE, cx))
                .flex_shrink_0()
                .pr(scaled(4., cx))
                .child(words(small.title).flex_1().min_w_0())
                .child(look),
        )
        .child(
            div()
                .id("camera-picture")
                .role(Role::Image)
                .aria_label(label)
                .flex_1()
                .min_h_0()
                .relative()
                .child(screen.size_full())
                .children(small.note.map(|note| {
                    // It lies over the picture, so nothing moves when it comes.
                    words(note)
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .w_full()
                        .max_h(relative(1.))
                        .py(scaled(5., cx))
                        .bg(card)
                        .rounded_b(inner)
                })),
        )
}

/// Returns the largest place in the middle of the card that has the form of a part of the window.
fn in_form(part: PixelSize, room: Bounds<Pixels>) -> Bounds<Pixels> {
    let count = |pixels: u32| f64::from(pixels);
    let (width, height) = (count(part.width()), count(part.height()));
    let across = f64::from(f32::from(room.size.width)) / width;
    let down = f64::from(f32::from(room.size.height)) / height;
    let by = across.min(down);
    let size = size(Pixels::from(width * by), Pixels::from(height * by));
    let free = room.size - size;
    Bounds::new(room.origin + point(free.width / 2., free.height / 2.), size)
}

/// Returns the pixels of the view that a part of it covers.
fn area(part: Bounds<Pixels>, view: gpui_kit::Point<Pixels>, scale: f32) -> Option<PixelArea> {
    let left = between(view.x, part.left(), scale);
    let top = between(view.y, part.top(), scale);
    let width = between(part.left(), part.right(), scale);
    let height = between(part.top(), part.bottom(), scale);
    Some(PixelArea::new(left, top, PixelSize::new(width, height)?))
}

/// Paints the part of the picture that the engine drew for the camera.
fn paint(
    picture: Arc<RenderImage>,
    at: PixelArea,
    to: Bounds<Pixels>,
    radius: Pixels,
    window: &mut Window,
) {
    let count = |pixels: u32| f64::from(pixels.max(1));
    let (whole, part) = (picture.size(0).map(i32::from), at.size);
    let across = f64::from(f32::from(to.size.width)) / count(part.width());
    let down = f64::from(f32::from(to.size.height)) / count(part.height());
    let left = Pixels::from(f64::from(at.left) * across);
    let top = Pixels::from(f64::from(at.top) * down);
    let whole = Bounds::new(
        point(to.left() - left, to.top() - top),
        size(
            Pixels::from(f64::from(whole.width) * across),
            Pixels::from(f64::from(whole.height) * down),
        ),
    );
    let corners = Corners {
        bottom_left: radius,
        bottom_right: radius,
        ..Corners::default()
    };
    if let Err(error) = window.paint_image(to, whole, corners, picture, 0, false) {
        tracing::error!(%error, "the small picture of a camera was not painted");
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "a picture has its size in pixels"
)]
mod tests {
    use gpui_kit::{Bounds, point, px, size};
    use wrensmith_link::message::PixelSize;

    use super::in_form;

    #[test]
    fn a_part_of_the_window_keeps_its_form_in_the_middle_of_the_card() {
        let room = Bounds::new(point(px(10.), px(20.)), size(px(160.), px(90.)));
        let of = |width, height| in_form(PixelSize::new(width, height).unwrap(), room);
        let half = Bounds::new(point(px(50.), px(20.)), size(px(80.), px(90.)));
        assert_eq!(of(960, 1080), half);
        let low = Bounds::new(point(px(10.), px(42.5)), size(px(160.), px(45.)));
        assert_eq!(of(1280, 360), low);
    }
}
