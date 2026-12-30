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
        drop_inputs(waiting, number);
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

/// Gives up the inputs that wait, and says so. A key that went up must not stay down for ever.
fn drop_inputs(waiting: &mut VecDeque<Outgoing>, number: u64) {
    let (mut view, mut focus) = (None, None);
    waiting.retain_mut(|outgoing| {
        let Outgoing::Input { input, .. } = outgoing else {
            return true;
        };
        match input {
            Input::View { .. } => view = Some(input.clone()),
            Input::Focus { .. } => focus = Some(input.clone()),
            _ => {}
        }
        false
    });
    let kept = [view, focus, Some(Input::AllReleased {})];
    waiting.extend(
        kept.into_iter()
            .flatten()
            .map(|input| Outgoing::Input { number, input }),
    );
}

#[cfg(test)]
mod tests {
    use super::{Input, MOST_WAITING, Outgoing, VecDeque, add_input};
    use crate::message::{Button, PixelSize, Point, ViewSize};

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
    fn an_engine_that_is_far_behind_gets_the_size_and_no_key_that_stays_down() {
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
        let left: Vec<_> = inputs(&waiting)
            .into_iter()
            .map(|(_, input)| input)
            .collect();
        let focus = Input::Focus { has: true };
        assert_eq!(left, [view(20), focus, Input::AllReleased {}, moved(7.0)]);
    }
}
