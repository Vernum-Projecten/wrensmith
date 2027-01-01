// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io::{Read as _, Write as _};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

use wrensmith_project::{Build, Folders};

use super::{Door, LONG, NO_PULSE, Outcome, expected, introduction};
use crate::app::{AskError, MeetError};
use crate::channel::Stream;
use crate::engine::{FromApp, JoinError, Link, knock_for_tests};
use crate::handshake::{Greeting, PROTOCOL, Protocols, Token};
use crate::in_time::finish;
use crate::message::{Asked, CloseProject, Done, End};
use crate::wire::{Kind, LARGEST_GREETING, Writer};

fn open() -> Result<(tempfile::TempDir, Door), Box<dyn std::error::Error>> {
    let around = tempfile::tempdir()?;
    let door = Door::open(&Folders::inside(around.path(), Build::Release))?;
    Ok((around, door))
}

fn greet(door: &Door, greeting: &Greeting) -> Result<Stream, Box<dyn std::error::Error>> {
    let stream = Stream::connect(&door.invitation().address)?;
    Writer::new(&stream, LARGEST_GREETING).write(Kind::Greeting, 0, greeting)?;
    Ok(stream)
}

fn messages(token: Token, protocols: Protocols, bevy: &str) -> Greeting {
    let mut introduction = introduction();
    introduction.bevy = bevy.parse().expect("a version");
    Greeting::Messages {
        token,
        protocols,
        introduction,
    }
}

#[test]
fn strangers_do_not_come_in_and_the_engine_still_does() -> Outcome {
    let (_around, door) = open()?;
    let silent = Stream::connect(&door.invitation().address)?;
    let loud = Stream::connect(&door.invitation().address)?;
    (&loud).write_all(b"GET / HTTP/1.1\r\n\r\n")?;
    let liar = greet(
        &door,
        &messages(Token::random()?, Protocols::OURS, "0.20.1"),
    )?;
    let early = Greeting::Pictures {
        token: door.invitation().token.clone(),
    };
    let early = greet(&door, &early)?;
    let invitation = door.invitation().clone();
    let engine = thread::spawn(move || knock_for_tests(&invitation, introduction()));
    let app = door.wait(&expected(NO_PULSE), LONG)?;
    assert_eq!(app.introduction(), &introduction());
    assert!(finish("the engine joins", engine).is_ok());
    for stranger in [silent, loud, liar, early] {
        let mut stranger = &stranger;
        // Writing fails when the door has closed the connection, and reading ends then.
        let start = Instant::now();
        while stranger.write_all(&[0]).is_ok() {
            assert!(start.elapsed() < LONG, "a stranger can stay");
            thread::sleep(Duration::from_millis(5));
        }
        let heard = stranger.read(&mut [0; 64]);
        assert!(matches!(heard, Ok(0) | Err(_)), "a stranger hears nothing");
    }
    Ok(())
}

#[test]
fn strangers_who_talk_slowly_only_keep_the_engine_waiting_for_a_moment() -> Outcome {
    let (_around, door) = open()?;
    let strangers: Vec<_> = (0..8)
        .map(|_| Stream::connect(&door.invitation().address))
        .collect::<Result<_, _>>()?;
    for stranger in &strangers {
        // The start of a greeting that is long enough for everything that follows.
        let mut stranger = stranger;
        stranger.write_all(&[0, 0, 63, 0, 2])?;
    }
    let (stop, stopped) = channel::<()>();
    let slow = thread::spawn(move || {
        while stopped.recv_timeout(Duration::from_millis(100)) == Err(RecvTimeoutError::Timeout) {
            for stranger in &strangers {
                let mut stranger = stranger;
                // It fails when the door is closed for this one.
                drop(stranger.write_all(&[0]));
            }
        }
    });
    let invitation = door.invitation().clone();
    let engine = thread::spawn(move || Link::join(invitation, introduction(), LONG));
    let app = door.wait(&expected(NO_PULSE), LONG)?;
    assert_eq!(app.introduction(), &introduction());
    assert!(finish("the engine joins", engine).is_ok());
    drop(stop);
    finish("the slow strangers", slow);
    Ok(())
}

/// The door is dropped just before the app gets its engine, so this must not wait. On Windows
/// a pipe with only taken places is busy for some seconds.
#[test]
fn a_door_closes_at_once_also_when_every_place_is_taken() -> Outcome {
    let (_around, door) = open()?;
    let strangers: Vec<_> = (0..8)
        .map(|_| Stream::connect(&door.invitation().address))
        .collect::<Result<_, _>>()?;
    let start = Instant::now();
    drop(door);
    assert!(start.elapsed() < Duration::from_secs(1));
    drop(strangers);
    Ok(())
}

#[test]
fn an_invitation_counts_once() -> Outcome {
    let (_around, door) = open()?;
    let invitation = door.invitation().clone();
    let first = {
        let invitation = invitation.clone();
        thread::spawn(move || Link::join(invitation, introduction(), LONG))
    };
    let _app = door.wait(&expected(NO_PULSE), LONG)?;
    let _first = finish("the first engine joins", first)?;
    let second = Link::join(invitation, introduction(), LONG);
    assert!(
        matches!(second, Err(JoinError::Connection(_))),
        "{second:?}"
    );
    Ok(())
}

#[test]
fn versions_that_do_not_fit_are_explained_to_both() -> Outcome {
    let cases = [
        (
            Protocols {
                oldest: 1,
                newest: 1,
            },
            "0.20.1",
        ),
        (
            Protocols {
                oldest: PROTOCOL + 1,
                newest: PROTOCOL + 1,
            },
            "0.20.1",
        ),
        (Protocols::OURS, "0.21.0"),
        (Protocols::OURS, "0.20.1-rc.1"),
    ];
    for (protocols, bevy) in cases {
        let (_around, door) = open()?;
        let greeting = messages(door.invitation().token.clone(), protocols, bevy);
        let engine = greet(&door, &greeting)?;
        let app = door.wait(&expected(NO_PULSE), LONG).err();
        let told = crate::engine::hear_welcome_for_tests(&engine).err();
        match (app, told) {
            (Some(MeetError::EngineTooOld { .. }), Some(JoinError::AppTooNew { .. }))
                if protocols.newest == 1 => {}
            (Some(MeetError::EngineTooNew { .. }), Some(JoinError::AppTooOld { .. }))
                if protocols.oldest > PROTOCOL => {}
            (Some(MeetError::OtherBevy { expected, found }), Some(JoinError::OtherBevy)) => {
                assert_eq!(
                    (expected.to_string(), found.to_string()),
                    ("0.20.1".into(), bevy.into())
                );
            }
            other => panic!("{other:?}"),
        }
    }
    Ok(())
}

#[test]
fn an_engine_is_not_asked_what_it_cannot_do() -> Outcome {
    let (_around, door) = open()?;
    let invitation = door.invitation().clone();
    let mut known = introduction();
    known.abilities = known.abilities.without::<CloseProject>();
    let engine = thread::spawn(move || Link::join(invitation, known, LONG));
    let app = door.wait(&expected(NO_PULSE), LONG)?;
    let link = finish("the engine joins", engine)?;
    assert!(!app.can::<CloseProject>() && app.can::<End>());
    let answer = app
        .ask(CloseProject::default(), Duration::from_millis(50))
        .wait();
    assert_eq!(answer, Err(AskError::EngineCannot));
    let end = app.ask(End {}, LONG);
    // The first question that comes is the second one.
    let Some(FromApp::Asked(Asked::End(_, reply))) = link.next_within(LONG) else {
        return Err("the question to end".into());
    };
    reply.give(Done::new());
    assert_eq!(end.wait(), Ok(Done::new()));
    Ok(())
}

#[test]
fn an_engine_that_does_not_come_is_noticed() -> Outcome {
    let (_around, door) = open()?;
    let waited = door.wait(&expected(NO_PULSE), Duration::ZERO);
    assert!(matches!(waited, Err(MeetError::TimedOut)));

    let (_around, door) = open()?;
    let stopper = door.stopper();
    let waiting = thread::spawn(move || door.wait(&expected(NO_PULSE), LONG));
    stopper.stop();
    let waited = finish("the app stops waiting", waiting);
    assert!(matches!(waited, Err(MeetError::Stopped)));
    Ok(())
}

#[test]
fn an_app_that_says_nothing_is_noticed() -> Outcome {
    let (_around, door) = open()?;
    let invitation = door.invitation().clone();
    let limit = Duration::from_millis(50);
    let joined = Link::join(invitation, introduction(), limit);
    assert!(matches!(joined, Err(JoinError::TimedOut)), "{joined:?}");
    Ok(())
}
