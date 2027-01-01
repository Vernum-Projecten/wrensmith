// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Input and output, also of a program that never stops to write.

use std::io::{self, Read as _, Write as _};
use std::time::Duration;

use wrensmith_process::{Ended, Input, Output, UserChoice, Word};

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
fn a_program_that_reads_slowly_gets_everything() -> Answer {
    // No pipe holds this much, so the program waits for us, and we wait for the program.
    let sent: Vec<u8> = (0..=u8::MAX).cycle().take(1_000_000).collect();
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
    let mut came = Vec::new();
    std::thread::scope(|threads| {
        let writer = threads.spawn(|| {
            let written = input.write_all(&sent);
            drop(input);
            written
        });
        output.read_to_end(&mut came)?;
        writer
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("the writer stopped")))
    })?;
    assert!(came == sent, "{} of {} bytes came", came.len(), sent.len());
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

/// What a program gets and writes can hold a key, so no text for a log shows it.
#[test]
fn nothing_of_a_program_shows_in_a_debug_text() -> Answer {
    const SECRET: &str = "sk-secret";
    let mut app = App::new()?;
    app.set("API_KEY", SECRET);
    let setup = app.setup();
    let programs = app.open()?;
    let secret = || Word::chosen(UserChoice::made_by_the_user(SECRET));
    let start = app
        .start(HELPER)?
        .argument(Word::fixed("arguments"))
        .argument(secret())
        .set("OTHER_KEY", secret());
    let size = wrensmith_process::TerminalSize {
        columns: 80,
        lines: 24,
        width: 0,
        height: 0,
    };
    let ready = programs.start_in_terminal(start.clone(), size)?;
    let running = programs.start(start)?;
    let output = running.output().ok_or("no output")?;
    assert!(output.wait_for_the_end(LONG));
    let before = format!("{setup:?} {programs:?} {ready:?} {running:?} {output:?}");
    let text = output.take();
    assert_eq!(text.text, format!("{SECRET}\0"));
    for shown in [before, format!("{text:?} {running:?}")] {
        assert!(!shown.contains(SECRET), "{shown}");
        // The same text as a list of numbers.
        assert!(!shown.contains("115, 107, 45"), "{shown}");
    }
    Ok(())
}
