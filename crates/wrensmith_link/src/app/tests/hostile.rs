// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io::Write as _;
use std::thread;
use std::time::Duration;

use super::{
    Gone, Kind, LONG, NO_PULSE, News, Outcome, Pulse, end_of, hear, meet, shared_without_threads,
};
use crate::app::AskError;
use crate::app::waits::Task;
use crate::message::{
    CloseProject, Done, Event, Leaving, Loaded, PathInProject, Reason, ReasonCode, Refusal,
    ShowScene, Text,
};
use crate::queue::Next;
use crate::wire::{LARGEST_MESSAGE, Reader, Rubbish};

#[test]
fn an_answer_to_no_question_ends_the_connection() -> Outcome {
    for kind in [Kind::Answer, Kind::Refusal, Kind::Pong] {
        let (engine, puppet) = meet(NO_PULSE)?;
        puppet.say(kind, 999, &Done::new())?;
        assert_eq!(
            end_of(&engine),
            Some(Gone::Rubbish(Rubbish::WrongNumber(999)))
        );
    }
    Ok(())
}

#[test]
fn a_question_gets_one_answer_and_no_second() -> Outcome {
    let (engine, puppet) = meet(NO_PULSE)?;
    let pending = engine.ask(CloseProject::default(), LONG);
    let number = puppet.hear(Kind::Question)?;
    puppet.say(Kind::Answer, number, &Done::new())?;
    assert_eq!(pending.wait(), Ok(Done::new()));
    puppet.say(Kind::Answer, number, &Done::new())?;
    assert_eq!(
        end_of(&engine),
        Some(Gone::Rubbish(Rubbish::WrongNumber(number)))
    );
    Ok(())
}

#[test]
fn a_message_that_only_the_app_sends_ends_the_connection() -> Outcome {
    for kind in [Kind::Question, Kind::Input, Kind::Greeting, Kind::Ping] {
        let (engine, puppet) = meet(NO_PULSE)?;
        puppet.say(kind, 1, &Done::new())?;
        assert_eq!(end_of(&engine), Some(Gone::Rubbish(Rubbish::WrongKind)));
    }
    Ok(())
}

#[test]
fn bytes_that_are_no_message_end_the_connection_and_every_question() -> Outcome {
    let (engine, puppet) = meet(NO_PULSE)?;
    let pending = engine.ask(CloseProject::default(), LONG);
    puppet.say_bytes(b"GET / HTTP/1.1\r\n\r\n")?;
    assert_eq!(pending.wait(), Err(AskError::Gone));
    assert!(matches!(
        end_of(&engine),
        Some(Gone::Rubbish(Rubbish::TooLong(_)))
    ));
    assert_eq!(
        engine.ask(CloseProject::default(), LONG).wait(),
        Err(AskError::Gone)
    );
    Ok(())
}

#[test]
fn a_picture_that_is_none_ends_the_connection() -> Outcome {
    let (engine, puppet) = meet(NO_PULSE)?;
    (&puppet.pictures).write_all(&[7; 64])?;
    assert_eq!(end_of(&engine), Some(Gone::Rubbish(Rubbish::NoPicture)));
    Ok(())
}

#[test]
fn what_cannot_be_read_is_left_out_and_the_connection_stays() -> Outcome {
    let (engine, puppet) = meet(NO_PULSE)?;
    puppet.say(Kind::Event, 0, &"an event of tomorrow")?;
    assert_eq!(hear(&engine), Some(News::NotUnderstood));

    let pending = engine.ask(CloseProject::default(), LONG);
    puppet.say(Kind::Answer, puppet.hear(Kind::Question)?, &17)?;
    assert_eq!(pending.wait(), Err(AskError::NotUnderstood));

    let pending = engine.ask(CloseProject::default(), LONG);
    puppet.say(
        Kind::Refusal,
        puppet.hear(Kind::Question)?,
        &"a reason of tomorrow",
    )?;
    assert_eq!(pending.wait(), Err(Refusal::Unknown.into()));

    puppet.say(Kind::Goodbye, 0, &"a goodbye of tomorrow")?;
    assert_eq!(end_of(&engine), Some(Gone::Left(Leaving::Unknown)));
    Ok(())
}

/// Whether the engine is silent is decided when it is the turn of this news, and not before.
#[test]
fn news_that_waited_for_their_turn_say_how_it_is_now() -> Outcome {
    let pulse = Pulse {
        every: Duration::ZERO,
        patience: Duration::ZERO,
    };
    let shared = shared_without_threads(pulse)?;
    let Task::Ping(number) = shared.waits.next_task() else {
        return Err("a ping".into());
    };
    assert!(matches!(shared.waits.next_task(), Task::Silent));
    thread::scope(|scope| {
        shared.news.change(|_| {
            scope.spawn(|| shared.tell_pulse());
            // Long enough for the thread to come as far as it can.
            thread::sleep(Duration::from_millis(100));
            assert_eq!(shared.waits.pong(number), Ok(()));
        });
    });
    assert_eq!(shared.news.take(), Next::Nothing);
    Ok(())
}

#[test]
fn a_question_with_no_time_goes_out_before_it_is_taken_back() -> Outcome {
    let (engine, puppet) = meet(NO_PULSE)?;
    let mut reader = Reader::new(&puppet.messages, LARGEST_MESSAGE);
    for _ in 0..2000 {
        // The app may still have to read the refusals of the questions before.
        let late = loop {
            match engine.ask(CloseProject::default(), Duration::ZERO).wait() {
                Err(AskError::TooMany) => thread::yield_now(),
                late => break late,
            }
        };
        assert_eq!(late, Err(AskError::TimedOut));
        let asked = loop {
            let frame = reader.read()?;
            if frame.kind != Kind::Ping {
                break (frame.kind, frame.number);
            }
        };
        assert_eq!(asked.0, Kind::Question);
        let taken_back = reader.read()?;
        assert_eq!(
            (taken_back.kind, taken_back.number),
            (Kind::Cancel, asked.1)
        );
        puppet.say(Kind::Refusal, asked.1, &Refusal::NotBegun)?;
    }
    Ok(())
}

#[test]
fn a_message_that_breaks_off_is_a_crash() -> Outcome {
    let (engine, puppet) = meet(NO_PULSE)?;
    puppet.say_bytes(&[0, 0, 1, 0, 5, 1])?;
    drop(puppet);
    assert_eq!(end_of(&engine), Some(Gone::Lost));
    Ok(())
}

#[test]
fn an_engine_that_only_closes_its_pictures_is_broken() -> Outcome {
    let (engine, puppet) = meet(NO_PULSE)?;
    puppet.pictures.close();
    // A pipe of Windows closes with the value, and a socket with the call.
    let messages = puppet.messages;
    drop(puppet.pictures);
    assert_eq!(end_of(&engine), Some(Gone::Lost));
    drop(messages);
    Ok(())
}

#[test]
fn an_engine_that_does_not_get_to_its_messages_is_silent_until_it_does() -> Outcome {
    let pulse = Pulse {
        every: Duration::from_millis(1),
        patience: Duration::from_millis(50),
    };
    let (engine, puppet) = meet(pulse)?;
    let number = puppet.hear(Kind::Ping)?;
    assert_eq!(hear(&engine), Some(News::Silent));
    puppet.say(Kind::Pong, number, &())?;
    assert_eq!(hear(&engine), Some(News::Answering));
    assert!(puppet.hear(Kind::Ping)? > number, "it asks again");
    Ok(())
}

/// Long after the first picture nobody could know this without a word from the engine.
#[test]
fn the_scene_that_the_engine_blames_is_the_only_suspect() -> Outcome {
    let (app, engine) = meet(NO_PULSE)?;
    let scene = |name: &str| PathInProject::try_from(name.to_owned());
    for name in ["a.bsn", "b.bsn"] {
        let piece = ShowScene {
            scene: scene(name)?,
            version: 1,
            at: 0,
            more: 0,
            piece: Vec::new().into(),
        };
        let answer = app.ask(piece, LONG);
        let number = engine.hear(Kind::Question)?;
        engine.say(Kind::Answer, number, &Loaded::new(false))?;
        answer.wait()?;
    }
    let problem = |file, code| {
        let (text, reason) = (Text::shortened("it stops"), Some(Reason::new(code)));
        let problem = Event::Problem {
            file: Some(file),
            scene: None,
            text,
            reason,
        };
        engine.say(Kind::Event, 0, &problem)
    };
    // Most problems do not end the engine.
    problem(scene("b.bsn")?, ReasonCode::UnknownComponents)?;
    problem(scene("a.bsn")?, ReasonCode::MemoryFull)?;
    drop(engine);
    let state = loop {
        if let News::Gone { state, .. } = hear(&app).ok_or("no end")? {
            break state;
        }
    };
    let suspects: Vec<_> = state.suspects().collect();
    assert_eq!(suspects, [&scene("a.bsn")?]);
    assert_eq!(state.blamed(), Some(&scene("a.bsn")?));
    Ok(())
}
