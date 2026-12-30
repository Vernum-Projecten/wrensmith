// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io::Write as _;
use std::thread;
use std::time::Duration;

use wrensmith_project::{Build, Folders};

use super::{Door, LONG, NO_PULSE, Outcome, expected, introduction};
use crate::app::{AskError, MeetError};
use crate::channel::Stream;
use crate::engine::{FromApp, JoinError, Link, knock_for_tests};
use crate::handshake::{Greeting, Protocols, Token};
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
    assert!(engine.join().expect("no panic").is_ok());
    drop((silent, loud, liar, early));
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
    let _first = first.join().expect("no panic")?;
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
                oldest: 0,
                newest: 0,
            },
            "0.20.1",
        ),
        (
            Protocols {
                oldest: 2,
                newest: 9,
            },
            "0.20.1",
        ),
        (Protocols::OURS, "0.21.0"),
    ];
    for (protocols, bevy) in cases {
        let (_around, door) = open()?;
        let greeting = messages(door.invitation().token.clone(), protocols, bevy);
        let engine = greet(&door, &greeting)?;
        let app = door.wait(&expected(NO_PULSE), LONG).err();
        let told = crate::engine::hear_welcome_for_tests(&engine).err();
        match (app, told) {
            (Some(MeetError::EngineTooOld { .. }), Some(JoinError::AppTooNew { .. }))
                if protocols.newest == 0 => {}
            (Some(MeetError::EngineTooNew { .. }), Some(JoinError::AppTooOld { .. }))
                if protocols.oldest == 2 => {}
            (Some(MeetError::OtherBevy { expected, found }), Some(JoinError::OtherBevy)) => {
                assert_eq!((expected.minor, found.minor), (20, 21));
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
    let link = engine.join().expect("no panic")?;
    assert!(!app.can::<CloseProject>() && app.can::<End>());
    let answer = app.ask(CloseProject {}, Duration::from_millis(50)).wait();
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
    let waited = waiting.join().expect("no panic");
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
