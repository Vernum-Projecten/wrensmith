// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person chooses while the field of a colour is open: the colour itself, its numbers and its glow.
//!
//! NOTE: gpui-base 1.2.0, `ColorPickerState` keeps the colour, its code and its four sliders. It has no numbers for
//! red, green and blue, no glow and no pipette, so they stand around it here.

use gpui_kit::base::StepAction;
use gpui_kit::component::color_picker::{ColorPickerEvent, ColorPickerState};
use gpui_kit::component::input::{InputEvent, InputState, MaskPattern, NumberInputEvent};
use gpui_kit::{
    App, AppContext, Context, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable,
    Hsla, Pixels, Point, Rgba, SharedString, Subscription, Task, Window,
};

use super::colour::opaque;
use super::light::{Light, MOST, read, times_for_person};
use super::texts::{self, NoValue};
use super::used_colours;
use crate::engine::Engine;
use crate::language::Text;
use crate::project::Project;

/// How bright a colour begins when a person lets it glow.
const GLOW: f32 = 4.;

/// How a person chooses a colour.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum Way {
    #[default]
    Field,
    Sliders,
    Colours,
}

impl Way {
    pub(super) const ALL: [Self; 3] = [Self::Field, Self::Sliders, Self::Colours];
}

/// What the numbers of a colour are.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum Kind {
    #[default]
    Rgb,
    Hsl,
}

impl Kind {
    pub(super) const fn letters(self) -> [&'static str; 4] {
        match self {
            Self::Rgb => ["R", "G", "B", "A"],
            Self::Hsl => ["H", "S", "L", "A"],
        }
    }

    const fn most(self) -> [f32; 4] {
        match self {
            Self::Rgb => [255., 255., 255., 100.],
            Self::Hsl => [360., 100., 100., 100.],
        }
    }

    fn numbers(self, colour: Hsla) -> [f32; 4] {
        let parts = match self {
            Self::Rgb => {
                let Rgba { r, g, b, a } = colour.into();
                [r, g, b, a]
            }
            Self::Hsl => [colour.h, colour.s, colour.l, colour.a],
        };
        let mut most = self.most().into_iter();
        parts.map(|part| (part * most.next().unwrap_or(1.)).round())
    }
}

/// A number of a colour, or how many times its light is there.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Wrong {
    Number(usize),
    Glow,
}

/// Somebody chose a colour, perhaps the same one.
pub(super) struct Chose;

pub(super) struct Chooser {
    pub(super) state: Entity<ColorPickerState>,
    pub(super) way: Way,
    pub(super) kind: Kind,
    pub(super) numbers: [Entity<InputState>; 4],
    pub(super) glow: Entity<InputState>,
    pub(super) has_glow: bool,
    /// How many times the light is there when it glows.
    times: f32,
    /// Saturation and brightness in the square, which a dark or a grey colour does not have any more.
    pointed: Option<(Hsla, [f32; 2])>,
    pub(super) square: FocusHandle,
    /// The colour from before it opened.
    pub(super) before: Light,
    /// The colour of a simple shape, which lets nothing through and never glows.
    pub(super) is_of_shape: bool,
    /// A field whose text was no number for it when the person left it.
    wrong: Option<Wrong>,
    /// The next click takes a colour from the 3D view.
    pub(super) takes_from_view: bool,
    /// The colours in the scenes of the project, the most used first.
    pub(super) here: Vec<Hsla>,
    pub(super) lately: Vec<Hsla>,
    project: Entity<Project>,
    /// The look at the used colours, which is there while it is open.
    look: Option<Task<()>>,
    _hears: Vec<Subscription>,
}

impl EventEmitter<Chose> for Chooser {}

impl Chooser {
    pub(super) fn new(
        was: Light,
        is_of_shape: bool,
        project: Entity<Project>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let state = cx.new(|cx| ColorPickerState::new(window, cx).default_value(was.colour));
        let field = |cx: &mut Context<Self>, window: &mut Window| {
            cx.new(|cx| {
                let mut input = InputState::new(window, cx).mask_pattern(MaskPattern::None);
                // Without a step it tells us about the arrow keys.
                input.set_step(None, window, cx);
                input
            })
        };
        let numbers = [(); 4].map(|()| field(cx, window));
        let glow = field(cx, window);
        let code = state.read(cx).hex_input().clone();
        let mut hears = vec![
            cx.observe_in(&state, window, |this, _, window, cx| {
                if this.opens_or_closes(cx) {
                    this.write_all(window, cx);
                }
                this.write_numbers(window, cx);
                cx.notify();
            }),
            cx.subscribe(&state, |_, _, _: &ColorPickerEvent, cx| cx.emit(Chose)),
            // The code only tells what a person typed there.
            cx.subscribe(&code, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.emit(Chose);
                }
            }),
            cx.subscribe_in(
                &glow,
                window,
                |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => this.typed_glow(cx),
                    InputEvent::Blur | InputEvent::PressEnter { .. } => {
                        this.leaves(Wrong::Glow, window, cx);
                    }
                    InputEvent::Focus => {}
                },
            ),
            cx.subscribe_in(&glow, window, |_, input, event, window, cx| {
                count(input, event, [1., MOST], window, cx);
            }),
        ];
        for (at, input) in numbers.iter().enumerate() {
            hears.push(cx.subscribe_in(
                input,
                window,
                move |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => this.typed_number(at, window, cx),
                    InputEvent::Blur | InputEvent::PressEnter { .. } => {
                        this.leaves(Wrong::Number(at), window, cx);
                    }
                    InputEvent::Focus => {}
                },
            ));
            hears.push(
                cx.subscribe_in(input, window, move |this, input, event, window, cx| {
                    let most = this.kind.most().get(at).copied().unwrap_or(1.);
                    count(input, event, [0., most], window, cx);
                }),
            );
        }
        let chooser = Self {
            state,
            way: Way::default(),
            kind: Kind::default(),
            numbers,
            glow,
            has_glow: was.has_glow(),
            times: if was.has_glow() { was.times } else { GLOW },
            pointed: None,
            square: cx.focus_handle().tab_stop(true),
            before: was,
            is_of_shape,
            wrong: None,
            takes_from_view: false,
            here: Vec::new(),
            lately: Vec::new(),
            project,
            look: None,
            _hears: hears,
        };
        chooser.write_numbers(window, cx);
        chooser.write_glow(window, cx);
        chooser
    }

    pub(super) fn is_open(&self, cx: &App) -> bool {
        self.state.read(cx).is_open()
    }

    pub(super) fn set_open(&self, is_open: bool, cx: &mut App) {
        self.state
            .update(cx, |state, cx| state.set_open(is_open, cx));
    }

    /// Opens or closes for a click or a key. The click that the pipette waits for leaves it open.
    pub(super) fn turns(&self, is_open: bool, window: &Window, cx: &mut App) {
        let at = window.mouse_position();
        if is_open || !self.takes_from_view || self.in_view(at, window, cx).is_none() {
            self.set_open(is_open, cx);
        }
    }

    pub(super) fn code(&self, cx: &App) -> Entity<InputState> {
        self.state.read(cx).hex_input().clone()
    }

    /// Returns the glow of any colour that is chosen now.
    pub(super) fn times(&self) -> f32 {
        if self.has_glow { self.times } else { 1. }
    }

    /// Looks at the colours of this game when it opens, and keeps a new colour when it closes. Returns whether it did
    /// one of them.
    fn opens_or_closes(&mut self, cx: &mut Context<Self>) -> bool {
        let is_open = self.is_open(cx);
        if self.look.is_some() == is_open {
            return false;
        }
        self.look = None;
        self.takes_from_view = false;
        let now = Light {
            colour: self.now(cx),
            times: self.times(),
        };
        if is_open {
            self.before = now;
            self.look_for_colours(cx);
        } else if !now.looks_like(self.before) {
            used_colours::remember(now.colour, cx);
        }
        true
    }

    fn look_for_colours(&mut self, cx: &mut Context<Self>) {
        let found = used_colours::look(self.project.read(cx).game_folder(), cx);
        self.look = Some(cx.spawn(async move |this, cx| {
            let found = found.await;
            // Fails when the field is gone.
            drop(this.update(cx, |this, cx| {
                (this.here, this.lately) = (found.here, found.lately);
                cx.notify();
            }));
        }));
    }

    /// Shows a colour that nobody chose here.
    pub(super) fn show(&mut self, light: Light, window: &mut Window, cx: &mut Context<Self>) {
        self.has_glow = light.has_glow();
        if self.has_glow {
            self.times = light.times;
        }
        self.write_glow(window, cx);
        self.state.update(cx, |state, cx| {
            state.set_value(light.colour, window, cx);
        });
        cx.notify();
    }

    /// Takes another colour, and the field stays open.
    pub(super) fn choose(&mut self, colour: Hsla, window: &mut Window, cx: &mut Context<Self>) {
        let colour = if self.is_of_shape {
            opaque(colour)
        } else {
            colour
        };
        self.state
            .update(cx, |state, cx| state.update_color(colour, window, cx));
    }

    fn now(&self, cx: &App) -> Hsla {
        self.state.read(cx).displayed_color().unwrap_or_default()
    }

    /// Returns saturation and brightness for the place in the square.
    pub(super) fn in_square(&self, cx: &App) -> [f32; 2] {
        let now = self.now(cx);
        match self.pointed {
            Some((colour, place)) if colour == now => place,
            _ => place_of(now),
        }
    }

    pub(super) fn point_at(
        &mut self,
        place: [f32; 2],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let place = place.map(|part| part.clamp(0., 1.));
        let now = self.now(cx);
        let colour = colour_at(now, place);
        self.pointed = Some((colour, place));
        if colour != now {
            self.choose(colour, window, cx);
        }
    }

    pub(super) fn turn_glow(&mut self, is_on: bool, cx: &mut Context<Self>) {
        self.has_glow = is_on;
        cx.emit(Chose);
        cx.notify();
    }

    /// Writes what the field of a number has in the end. A text that is no number for it stays, and the field says why.
    fn leaves(&mut self, which: Wrong, window: &mut Window, cx: &mut Context<Self>) {
        let is_wrong = self.number_in(which, cx).is_none();
        self.wrong = is_wrong.then_some(which);
        if !is_wrong {
            match which {
                Wrong::Number(at) => self.write_number(at, window, cx),
                Wrong::Glow => self.write_glow(window, cx),
            }
        }
        cx.notify();
    }

    /// Returns the number in a field, when it is one that it can have.
    fn number_in(&self, which: Wrong, cx: &App) -> Option<f32> {
        let input = match which {
            Wrong::Number(at) => self.numbers.get(at)?,
            Wrong::Glow => &self.glow,
        };
        let [least, most] = self.limits(which);
        typed(&input.read(cx).value()).filter(|number| (least..=most).contains(number))
    }

    fn limits(&self, which: Wrong) -> [f32; 2] {
        match which {
            Wrong::Number(at) => [0., self.kind.most().get(at).copied().unwrap_or(1.)],
            Wrong::Glow => [1., MOST],
        }
    }

    /// Whether a person sees this field with a text that is no number for it.
    fn is_wrong(&self, which: Wrong, cx: &App) -> bool {
        let is_shown = match which {
            Wrong::Number(3) if self.is_of_shape => false,
            Wrong::Number(_) => self.way == Way::Field,
            Wrong::Glow => self.has_glow,
        };
        is_shown && self.number_in(which, cx).is_none()
    }

    fn why_not(&self, which: Wrong) -> NoValue {
        let [least, most] = self.limits(which);
        NoValue::Part { least, most }
    }

    /// Returns a text that is no number for its field, and why, while the field of the colour is open. Nothing is saved
    /// and no game starts as if it counted.
    pub(super) fn no_number(&self, cx: &App) -> Option<(SharedString, NoValue)> {
        if !self.is_open(cx) {
            return None;
        }
        let all = (0..self.numbers.len()).map(Wrong::Number);
        let mut all = all.chain([Wrong::Glow]);
        let which = all.find(|which| self.is_wrong(*which, cx))?;
        let input = match which {
            Wrong::Number(at) => self.numbers.get(at)?,
            Wrong::Glow => &self.glow,
        };
        Some((input.read(cx).value(), self.why_not(which)))
    }

    /// Says what a person has to know about the colour, with whether it is a mistake.
    pub(super) fn says(&self, cx: &App) -> Option<(SharedString, bool)> {
        // Another choice can have put a right number there.
        let wrong = self.wrong.filter(|which| self.is_wrong(*which, cx));
        if let Some(which) = wrong {
            return Some((self.why_not(which).words(), true));
        }
        let colour = self.now(cx);
        if self.is_of_shape {
            let words = Text::new("inspector.colour_parts.no_opacity");
            return (colour.a < 1.).then(|| (words.into(), false));
        }
        let light = Light {
            colour,
            times: self.times(),
        };
        let is_dark = light.has_glow() && light.amounts().iter().all(|amount| *amount <= 1.);
        is_dark.then(|| (Text::new("inspector.colour_parts.dark").into(), false))
    }

    fn typed_glow(&mut self, cx: &mut Context<Self>) {
        self.wrong = None;
        if let Some(times) = self.number_in(Wrong::Glow, cx) {
            self.times = times;
            cx.emit(Chose);
        }
        cx.notify();
    }

    fn write_glow(&self, window: &mut Window, cx: &mut App) {
        write(&self.glow, times_for_person(self.times), window, cx);
    }

    fn typed_number(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.wrong = None;
        cx.notify();
        let Some(typed) = self.number_in(Wrong::Number(at), cx) else {
            return;
        };
        let [_, most] = self.limits(Wrong::Number(at));
        let (now, part) = (self.now(cx), typed / most);
        let colour = match (self.kind, at) {
            (_, 3) => Hsla { a: part, ..now },
            (Kind::Hsl, 0) => Hsla { h: part, ..now },
            (Kind::Hsl, 1) => Hsla { s: part, ..now },
            (Kind::Hsl, _) => Hsla { l: part, ..now },
            (Kind::Rgb, _) => {
                let mut parts = Rgba::from(now);
                match at {
                    0 => parts.r = part,
                    1 => parts.g = part,
                    _ => parts.b = part,
                }
                parts.into()
            }
        };
        self.choose(colour, window, cx);
    }

    pub(super) fn show_numbers_as(
        &mut self,
        kind: Kind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.kind = kind;
        self.write_numbers(window, cx);
        cx.notify();
    }

    fn write_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.wrong = None;
        for at in 0..self.numbers.len() {
            self.write_number(at, window, cx);
        }
        self.write_glow(window, cx);
    }

    /// Writes the numbers of the colour. One in which somebody types stays.
    fn write_numbers(&self, window: &mut Window, cx: &mut App) {
        for (at, input) in self.numbers.iter().enumerate() {
            if !input.focus_handle(cx).is_focused(window) {
                self.write_number(at, window, cx);
            }
        }
    }

    fn write_number(&self, at: usize, window: &mut Window, cx: &mut App) {
        let all = self.kind.numbers(self.now(cx));
        if let (Some(input), Some(number)) = (self.numbers.get(at), all.get(at)) {
            write(input, format!("{number:.0}"), window, cx);
        }
    }

    /// Whether there is a 3D view to take a colour from.
    pub(super) fn has_view(&self, cx: &App) -> bool {
        self.project.read(cx).engine().read(cx).shows_a_scene()
    }

    /// Lets the next click take a colour from the 3D view, or calls that off.
    pub(super) fn turn_pipette(&mut self, cx: &mut Context<Self>) {
        self.takes_from_view = !self.takes_from_view && self.has_view(cx);
        if self.takes_from_view {
            // Only one of them can have the next click.
            let engine = self.project.read(cx).engine().clone();
            engine.update(cx, Engine::end_pointing);
        }
        cx.notify();
    }

    pub(super) fn put_pipette_away(&mut self, cx: &mut Context<Self>) {
        self.takes_from_view = false;
        cx.notify();
    }

    /// Shows another way to choose, which has no place for the pipette.
    pub(super) fn go(&mut self, way: Way, cx: &mut Context<Self>) {
        self.way = way;
        self.put_pipette_away(cx);
    }

    /// Returns the colour of the scene at this place of the window, where nothing is over it.
    fn in_view(&self, at: Point<Pixels>, window: &Window, cx: &App) -> Option<[u8; 3]> {
        let engine = self.project.read(cx).engine().read(cx);
        engine.colour_at(at, window, cx)
    }

    /// Takes the colour below the pointer as the whole value, without the glow from before. Returns whether the scene is
    /// there.
    pub(super) fn take_from_view(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(parts) = self.in_view(at, window, cx) else {
            return false;
        };
        (self.takes_from_view, self.has_glow) = (false, false);
        let [r, g, b] = parts.map(|part| f32::from(part) / 255.);
        let a = self.now(cx).a;
        self.choose(Rgba { r, g, b, a }.into(), window, cx);
        cx.emit(Chose);
        cx.notify();
        true
    }
}

/// Reads what a person typed, as every field for a number does.
fn typed(text: &str) -> Option<f32> {
    read(&texts::plain(text, None)?)
}

fn write(input: &Entity<InputState>, text: String, window: &mut Window, cx: &mut App) {
    input.update(cx, |input, cx| {
        if input.value().as_ref() != text {
            input.set_value(text, window, cx);
        }
    });
}

/// Counts one up or down for the arrow keys.
fn count(
    input: &Entity<InputState>,
    event: &NumberInputEvent,
    [least, most]: [f32; 2],
    window: &mut Window,
    cx: &mut App,
) {
    let NumberInputEvent::Step(action) = event;
    input.update(cx, |input, cx| {
        let text = input.value();
        let Some(now) = typed(&text) else {
            return;
        };
        let next = match action {
            StepAction::Increment => now + 1.,
            StepAction::Decrement => now - 1.,
        };
        let all = 0..text.encode_utf16().count();
        let next = times_for_person(next.clamp(least, most));
        // This way undo in the field takes it back.
        input.replace_text_in_range(Some(all), &next, window, cx);
    });
}

/// Returns saturation and brightness as the square has them.
fn place_of(colour: Hsla) -> [f32; 2] {
    let bright = colour.l + colour.s * colour.l.min(1. - colour.l);
    let saturation = if bright > 0. {
        2. * (1. - colour.l / bright)
    } else {
        0.
    };
    [saturation, bright].map(|part| part.clamp(0., 1.))
}

/// Returns the colour at a place of the square, with the hue and the opacity of another one.
fn colour_at(other: Hsla, [saturation, bright]: [f32; 2]) -> Hsla {
    let light = bright * (1. - saturation * 0.5);
    let room = light.min(1. - light);
    Hsla {
        s: if room > 0. {
            ((bright - light) / room).clamp(0., 1.)
        } else {
            0.
        },
        l: light,
        ..other
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::Hsla;

    use super::{Kind, colour_at, place_of};

    const fn of(h: f32, s: f32, l: f32, a: f32) -> Hsla {
        Hsla { h, s, l, a }
    }

    #[test]
    fn a_place_in_the_square_is_a_colour_and_back() {
        let red = of(0., 1., 0.5, 1.);
        for (place, wanted) in [
            ([1., 1.], [1., 0.5]),
            ([0., 1.], [0., 1.]),
            ([0., 0.5], [0., 0.5]),
            ([1., 0.5], [1., 0.25]),
        ] {
            let colour = colour_at(red, place);
            assert_eq!([colour.s, colour.l], wanted, "{place:?}");
            assert_eq!(place_of(colour), place);
        }
        let Hsla { h, l, a, .. } = colour_at(of(0.3, 1., 0.5, 0.5), [0.7, 0.]);
        assert_eq!((h, l, a), (0.3, 0., 0.5), "black keeps the rest");
    }

    #[test]
    fn a_person_reads_whole_numbers() {
        let orange = of(32. / 360., 1., 0.5, 0.5);
        assert_eq!(Kind::Rgb.numbers(orange), [255., 136., 0., 50.]);
        assert_eq!(Kind::Hsl.numbers(orange), [32., 100., 50., 50.]);
    }
}
