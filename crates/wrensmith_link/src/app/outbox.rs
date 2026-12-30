// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::VecDeque;

use crate::message::{AnyQuestion, Input};

/// The most messages that wait for the engine. A user makes some hundred inputs in a second.
pub(super) const MOST_WAITING: usize = 1024;

/// What goes to the engine, in its order.
#[derive(Debug, PartialEq)]
pub(super) enum Outgoing {
    Question { number: u64, question: AnyQuestion },
    Cancel(u64),
    Input { number: u64, input: Input },
    Ping(u64),
    Goodbye,
}

/// Adds an input. It takes the place of the one before when only the newest of them counts.
pub(super) fn add_input(waiting: &mut VecDeque<Outgoing>, number: u64, input: Input) {
    if let Some(Outgoing::Input {
        number: last,
        input: before,
    }) = waiting.back_mut()
        && only_the_newest_counts(before, &input)
    {
        *last = number;
        *before = input;
        return;
    }
    if waiting.len() >= MOST_WAITING {
        drop_inputs(waiting);
    }
    waiting.push_back(Outgoing::Input { number, input });
}

fn only_the_newest_counts(before: &Input, after: &Input) -> bool {
    matches!(
        (before, after),
        (Input::View { .. }, Input::View { .. })
            | (Input::PointerMoved { .. }, Input::PointerMoved { .. })
    )
}

/// A thing that an input says anew each time, so the newest input about it is enough.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Lasting {
    View,
    Pointer,
    Modifiers,
    Focus,
}

fn lasting(input: &Input) -> Option<Lasting> {
    match input {
        Input::View { .. } => Some(Lasting::View),
        Input::PointerMoved { .. } | Input::PointerLeft {} => Some(Lasting::Pointer),
        Input::Modifiers { .. } => Some(Lasting::Modifiers),
        Input::Focus { .. } => Some(Lasting::Focus),
        Input::Button { .. }
        | Input::Wheel { .. }
        | Input::Key { .. }
        | Input::Text { .. }
        | Input::AllReleased {} => None,
    }
}

/// Gives up the inputs that wait, and says so. A key that went up must not stay down for ever,
/// and a click must not land where the pointer was before.
fn drop_inputs(waiting: &mut VecDeque<Outgoing>) {
    let mut first = None;
    let mut kept: Vec<(Lasting, Outgoing)> = Vec::new();
    for outgoing in std::mem::take(waiting) {
        let Outgoing::Input { number, input } = outgoing else {
            waiting.push_back(outgoing);
            continue;
        };
        first.get_or_insert(number);
        if let Some(about) = lasting(&input) {
            kept.retain(|(other, _)| *other != about);
            kept.push((about, Outgoing::Input { number, input }));
        }
    }
    if let Some(number) = first {
        let input = Input::AllReleased {};
        waiting.push_back(Outgoing::Input { number, input });
    }
    waiting.extend(kept.into_iter().map(|(_, outgoing)| outgoing));
}

#[cfg(test)]
mod tests {
    use super::{Input, MOST_WAITING, Outgoing, VecDeque, add_input};
    use crate::message::{Button, Modifiers, PixelSize, Point, ViewSize};

    fn moved(x: f32) -> Input {
        let to = Point::new(x, 0.0).expect("a number");
        Input::PointerMoved { to }
    }

    fn press(down: bool) -> Input {
        let button = Button::Left;
        Input::Button { button, down }
    }

    fn view(width: u32) -> Input {
        let pixels = PixelSize::new(width, 100).expect("a size");
        let size = ViewSize::new(pixels, 1.0).expect("a scale");
        Input::View { size }
    }

    fn inputs(waiting: &VecDeque<Outgoing>) -> Vec<(u64, Input)> {
        waiting
            .iter()
            .filter_map(|outgoing| match outgoing {
                Outgoing::Input { number, input } => Some((*number, input.clone())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn moves_in_a_row_become_one_and_a_click_keeps_its_place() {
        let mut waiting = VecDeque::new();
        let all = [
            moved(1.0),
            moved(2.0),
            press(true),
            moved(3.0),
            moved(4.0),
            press(false),
        ];
        for (number, input) in (1..).zip(all) {
            add_input(&mut waiting, number, input);
        }
        let expected = [
            (2, moved(2.0)),
            (3, press(true)),
            (5, moved(4.0)),
            (6, press(false)),
        ];
        assert_eq!(inputs(&waiting), expected);
    }

    #[test]
    fn an_engine_that_is_far_behind_gets_what_still_counts_and_no_key_that_stays_down() {
        let mut waiting = VecDeque::from([Outgoing::Cancel(1)]);
        add_input(&mut waiting, 1, view(10));
        add_input(&mut waiting, 2, press(true));
        add_input(&mut waiting, 3, view(20));
        add_input(&mut waiting, 4, Input::Focus { has: true });
        let last = u64::try_from(MOST_WAITING - 1).expect("a small number");
        for number in 5..=last {
            add_input(&mut waiting, number, press(number % 2 == 0));
        }
        assert_eq!(waiting.len(), MOST_WAITING);
        add_input(&mut waiting, last + 1, moved(7.0));
        assert_eq!(waiting.front(), Some(&Outgoing::Cancel(1)));
        let expected = [
            (1, Input::AllReleased {}),
            (3, view(20)),
            (4, Input::Focus { has: true }),
            (last + 1, moved(7.0)),
        ];
        assert_eq!(inputs(&waiting), expected);
    }

    #[test]
    fn a_click_after_lost_inputs_lands_where_the_pointer_is() {
        let down = Modifiers {
            shift: true,
            ..Modifiers::default()
        };
        let shift = Input::Modifiers { down };
        for pointer in [moved(500.0), Input::PointerLeft {}] {
            let mut waiting = VecDeque::new();
            add_input(&mut waiting, 1, moved(10.0));
            add_input(&mut waiting, 2, shift.clone());
            let last = u64::try_from(MOST_WAITING).expect("a small number");
            for number in 3..last {
                add_input(&mut waiting, number, press(number % 2 == 0));
            }
            add_input(&mut waiting, last, pointer.clone());
            add_input(&mut waiting, last + 1, press(true));
            let expected = [
                (1, Input::AllReleased {}),
                (2, shift.clone()),
                (last, pointer),
                (last + 1, press(true)),
            ];
            assert_eq!(inputs(&waiting), expected);
        }
    }
}
