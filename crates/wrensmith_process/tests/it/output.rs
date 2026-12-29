// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Input and output, also of a program that never stops to write.

use std::io::{Read as _, Write as _};
use std::time::Duration;

use wrensmith_process::{Ended, Input, Output, Word};

use crate::support::{Answer, App, HELPER, LONG, all_said};

#[test]
fn characters_that_arrive_in_pieces_are_whole() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let running = programs.start(app.start(HELPER)?.argument(Word::fixed("pieces")))?;
    let output = running.output().ok_or("no output")?;
    let mut text = String::new();
    while output.wait(LONG) {
        text.push_str(&output.take().text);
    }
    assert_eq!(text, "é€🎮");
    Ok(())
}

#[test]
fn endless_output_stays_below_the_limit() -> Answer {
    const LIMIT: usize = 10_000;
    let app = App::new()?;
    let programs = app.open()?;
    let start = app
        .start(HELPER)?
        .argument(Word::fixed("flood"))
        .output(Output::Keep { bytes: LIMIT });
    let mut running = programs.start(start)?;
    let output = running.output().ok_or("no output")?;
    // It wrote a hundred times the limit, so the program did not wait for us.
    let mut lost = 0;
    while lost < 100 * 10_000 {
        assert!(output.wait(LONG));
        let taken = output.take();
        assert!(taken.text.len() <= LIMIT);
        lost += taken.lost;
    }
    assert!(running.ended().is_none());
    running.end(Duration::ZERO)?;
    Ok(())
}

#[test]
fn a_protocol_reads_and_writes_directly() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let start = app
        .start(HELPER)?
        .argument(Word::fixed("copy"))
        .input(Input::Open)
        .output(Output::Direct);
    let mut running = programs.start(start)?;
    let mut input = running.take_input().ok_or("no input")?;
    let mut output = running.take_output().ok_or("no output")?;
    input.write_all(b"ping\n")?;
    let mut answer = [0; 5];
    output.read_exact(&mut answer)?;
    assert_eq!(&answer, b"ping\n");
    drop(input);
    assert_eq!(running.wait(LONG), Some(Ended::Code(0)));
    Ok(())
}

#[test]
fn a_program_that_asks_a_question_gets_no_answer() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let running = programs.start(app.start(HELPER)?.argument(Word::fixed("copy")))?;
    assert_eq!(running.wait(LONG), Some(Ended::Code(0)));
    assert_eq!(all_said(&running), "");
    Ok(())
}
