// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The engine against an app that sends whatever a test wants.

use std::error::Error;
use std::io::Write as _;
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use wrensmith_project::trust::FolderMark;
use wrensmith_project::{Build, Folders};

use super::shared::{Incoming, LastPicture};
use super::{Drawing, Ended, FromApp, Gone, Link, PixelFormat, Reply};
use crate::app::MOST_QUESTIONS;
use crate::app::tests::{LONG, Outcome, introduction};
use crate::channel::{Listener, Stream};
use crate::handshake::{Invitation, Token, Welcome};
use crate::in_time::{finish, in_time};
use crate::message::{Asked, Done, InputNumber, PixelSize, Question as _, Refusal};
use crate::message::{
    CloseProject, Event, Input, Leaving, OpenProject, ProjectFolder, SceneChanges, SceneState,
    SceneText, Text, ThingNumber, ThingParts, UnsavedEdits,
};
use crate::queue::Next;
use crate::wire::{Kind, LARGEST_MESSAGE, Reader, Rubbish, Writer, read_body};

/// An app that says what a test wants.
struct Puppet {
    messages: Stream,
    pictures: Stream,
}

impl Puppet {
    fn say(&self, kind: Kind, number: u64, body: &impl Serialize) -> Outcome {
        Writer::new(&self.messages, LARGEST_MESSAGE).write(kind, number, body)?;
        Ok(())
    }

    fn ask(&self, number: u64) -> Outcome {
        self.say(Kind::Question, number, &CloseProject::default().into_any())
    }
}

fn meet() -> Result<(Link, Puppet), Box<dyn Error>> {
    let around = tempfile::tempdir()?;
    let listener = Listener::open(&Folders::inside(around.path(), Build::Release))?;
    let invitation = Invitation {
        address: listener.address().clone(),
        token: Token::random()?,
    };
    let link = thread::spawn(move || Link::join(invitation, introduction(), LONG));
    let welcome = Welcome::Messages {
        protocol: 1,
        app: "0.1.0".parse()?,
        pictures: Token::random()?,
    };
    let accept = |welcome: &Welcome| -> Result<Stream, Box<dyn Error>> {
        let stream = listener.accept()?;
        Reader::new(&stream, LARGEST_MESSAGE).read()?;
        Writer::new(&stream, LARGEST_MESSAGE).write(Kind::Welcome, 0, welcome)?;
        Ok(stream)
    };
    let messages = accept(&welcome)?;
    let pictures = accept(&Welcome::Pictures {})?;
    let link = finish("the engine joins", link)?;
    Ok((link, Puppet { messages, pictures }))
}

/// Reads the messages of the engine until it says goodbye. On Windows the connection only ends
/// with the process of the engine, which is the one of this test.
fn all_said(messages: &Stream) -> Vec<(Kind, u64, Option<Refusal>)> {
    let mut reader = Reader::new(messages, LARGEST_MESSAGE);
    let mut said = Vec::new();
    while let Ok(frame) = reader.read() {
        said.push((frame.kind, frame.number, read_body(frame.body)));
        if frame.kind == Kind::Goodbye {
            break;
        }
    }
    said
}

#[test]
fn a_question_that_nobody_knows_is_refused_and_the_next_one_works() -> Outcome {
    let (link, app) = meet()?;
    app.say(Kind::Question, 1, &"a question of tomorrow")?;
    app.ask(2)?;
    let Some(FromApp::Asked(Asked::CloseProject(_, reply))) = link.next_within(LONG) else {
        return Err("the second question".into());
    };
    reply.give(Done::new());
    drop(link);
    let said = all_said(&app.messages);
    assert_eq!(said[0], (Kind::Refusal, 1, Some(Refusal::NotUnderstood)));
    assert_eq!((said[1].0, said[1].1), (Kind::Answer, 2));
    assert_eq!((said[2].0, said.len()), (Kind::Goodbye, 3));
    Ok(())
}

/// A crash at the first scene cannot take this answer along, because the engine does not go on before.
#[test]
fn the_answer_about_a_project_waits_until_it_is_out() -> Outcome {
    waits_until_it_is_out(Kind::Answer, |reply| reply.give(Done::new()))
}

#[test]
fn a_refused_project_waits_until_that_is_out() -> Outcome {
    waits_until_it_is_out(Kind::Refusal, |reply| reply.refuse(Refusal::FolderAway))
}

fn waits_until_it_is_out(expected: Kind, answer: impl FnOnce(Reply<OpenProject>)) -> Outcome {
    const BUSY: Duration = Duration::from_millis(300);
    let (link, app) = meet()?;
    let around = tempfile::tempdir()?;
    let mark = FolderMark::try_from("1-2".to_owned())?;
    let folder = ProjectFolder::new(&around.path().canonicalize()?, mark)?;
    let question = OpenProject {
        folder,
        unsaved: UnsavedEdits::Keep,
    };
    app.say(Kind::Question, 1, &question.into_any())?;
    let Some(FromApp::Asked(Asked::OpenProject(_, reply))) = link.next_within(LONG) else {
        return Err("the question".into());
    };
    // The connection is full, because the app does not read.
    let news = || Event::Problem {
        file: None,
        scene: None,
        text: Text::shortened(&"n".repeat(4000)),
        reason: None,
    };
    while link.tell(news()).is_ok() {}
    let messages = app.messages;
    let reads = thread::spawn(move || {
        thread::sleep(BUSY);
        all_said(&messages)
    });
    let start = Instant::now();
    answer(reply);
    assert!(start.elapsed() >= BUSY, "{:?}", start.elapsed());
    drop(link);
    let said = finish("the app reads", reads);
    assert!(
        said.iter()
            .any(|(kind, number, _)| (*kind, *number) == (expected, 1))
    );
    Ok(())
}

#[test]
fn a_dropped_question_and_a_cancelled_one_get_their_answer() -> Outcome {
    let (link, app) = meet()?;
    app.ask(1)?;
    drop(link.next_within(LONG));
    app.ask(2)?;
    let Some(FromApp::Asked(Asked::CloseProject(_, working))) = link.next_within(LONG) else {
        return Err("the second question".into());
    };
    assert!(!working.is_cancelled());
    app.ask(3)?;
    app.say(Kind::Cancel, 77, &())?;
    app.say(Kind::Cancel, 3, &())?;
    app.say(Kind::Cancel, 2, &())?;
    app.say(Kind::Input, 1, &"an input of tomorrow")?;
    // Cancelling overtakes what waits, so afterwards the third one is taken back too.
    let start = Instant::now();
    while !working.is_cancelled() {
        assert!(start.elapsed() < LONG, "nobody took it back");
        thread::yield_now();
    }
    let next = link.next_within(LONG);
    assert!(
        matches!(next, Some(FromApp::UnknownInput { .. })),
        "{next:?}"
    );
    working.refuse(Refusal::Cancelled);
    drop(link);
    let mut said = all_said(&app.messages);
    said.sort_by_key(|(_, number, _)| *number);
    let refused = |number, refusal| (Kind::Refusal, number, Some(refusal));
    assert_eq!(said[1], refused(1, Refusal::NotAnswered));
    assert_eq!(said[2], refused(2, Refusal::Cancelled));
    assert_eq!(said[3], refused(3, Refusal::NotBegun));
    Ok(())
}

/// Waits for the end, and returns how it came.
fn end_of(link: &Link) -> Option<Gone> {
    while let Some(message) = link.next_within(LONG) {
        if let FromApp::Gone(how) = message {
            assert!(link.next().is_none(), "nothing comes after it");
            return Some(how);
        }
    }
    None
}

/// Compares with a sleep of the standard library, because a busy computer is late for both.
/// The best quarter of some waits has to be good once. Where the system only ends a wait at a
/// step of its clock, it never is.
#[test]
fn a_wait_for_the_next_picture_ends_in_time() -> Outcome {
    const STEP: Duration = Duration::from_nanos(8_333_333);
    const CLOSE: Duration = Duration::from_millis(2);
    let (link, _app) = meet()?;
    let late = |wait: &dyn Fn()| {
        let start = Instant::now();
        wait();
        start.elapsed().saturating_sub(STEP)
    };
    let mut rounds = Vec::new();
    for _ in 0..20 {
        let (mut waits, mut sleeps) = (Vec::new(), Vec::new());
        for _ in 0..20 {
            waits.push(late(&|| assert!(link.next_within(STEP).is_none())));
            sleeps.push(late(&|| thread::sleep(STEP)));
        }
        waits.sort();
        sleeps.sort();
        if waits[5] < sleeps[5] + CLOSE {
            return Ok(());
        }
        rounds.push((waits[5], sleeps[5]));
    }
    panic!("late by, and a sleep: {rounds:?}");
}

#[test]
fn an_app_that_breaks_the_rules_loses_its_engine() -> Outcome {
    let (link, app) = meet()?;
    app.ask(5)?;
    // Who drops a question answers it, and then its number is free again.
    let _open = link.next_within(LONG);
    app.ask(5)?;
    assert_eq!(end_of(&link), Some(Gone::Rubbish(Rubbish::WrongNumber(5))));

    let (link, app) = meet()?;
    for number in 0..=u64::try_from(MOST_QUESTIONS)? {
        app.ask(number)?;
    }
    // Nobody answers, so all of them stay open.
    let mut kept = Vec::new();
    let how = loop {
        match link.next_within(LONG) {
            Some(FromApp::Gone(how)) => break Some(how),
            Some(message) => kept.push(message),
            None => break None,
        }
    };
    assert_eq!(how, Some(Gone::Rubbish(Rubbish::TooManyQuestions)));
    assert_eq!(kept.len(), MOST_QUESTIONS);

    let (link, app) = meet()?;
    app.say(Kind::Answer, 1, &Done::new())?;
    assert_eq!(end_of(&link), Some(Gone::Rubbish(Rubbish::WrongKind)));

    let (link, app) = meet()?;
    (&app.messages).write_all(b"hello, is anybody there?")?;
    assert!(matches!(
        end_of(&link),
        Some(Gone::Rubbish(Rubbish::TooLong(_)))
    ));
    Ok(())
}

#[test]
fn an_app_that_ends_is_gone_and_one_that_says_goodbye_left() -> Outcome {
    let (link, app) = meet()?;
    app.say(Kind::Goodbye, 0, &())?;
    assert_eq!(end_of(&link), Some(Gone::Left));

    let (link, app) = meet()?;
    drop(app);
    assert_eq!(end_of(&link), Some(Gone::Lost));
    Ok(())
}

#[test]
fn an_app_that_reads_nothing_stops_nobody() -> Outcome {
    let (link, app) = meet()?;
    let (tell, told) = channel();
    let engine = thread::spawn(move || {
        draw_and_tell(&link).expect("valid pictures and texts");
        link.leave(Leaving::NoGraphics);
        // The test hears nothing when one of these waits.
        tell.send(()).expect("the test waits");
    });
    told.recv_timeout(LONG)?;
    finish("the engine leaves", engine);
    drop((app.messages, app.pictures));
    Ok(())
}

/// Makes more pictures and events than there is room for.
fn draw_and_tell(link: &Link) -> Outcome {
    let size = PixelSize::new(2000, 2000).ok_or("a size")?;
    let text = Text::new("x".repeat(4000))?;
    let mut refused = 0;
    for number in 0..3000 {
        // One of these fills the way to the app, and the later ones wait or are dropped.
        if number < 20 {
            let (pixels, input) = (vec![1; 16_000_000], InputNumber(number));
            link.show(Drawing::new(
                size,
                PixelFormat::Bgra8Srgb,
                8000,
                pixels,
                input,
            )?);
        }
        let (file, text) = (None, text.clone());
        if link
            .tell(Event::Problem {
                file,
                scene: None,
                text,
                reason: None,
            })
            .is_err()
        {
            refused += 1;
        }
    }
    assert!(refused > 0, "the engine hears that the app is behind");
    Ok(())
}

#[test]
fn inputs_that_nobody_takes_wait_in_the_app_and_none_is_lost() -> Outcome {
    // Far more than the queue and the connection hold.
    const MANY: u64 = 20_000;
    let (link, app) = meet()?;
    let sender = thread::spawn(move || {
        let input = Input::Focus { has: true };
        let sent = (0..MANY).all(|number| app.say(Kind::Input, number, &input).is_ok());
        // The connection stays until the last one is taken.
        (sent, app)
    });
    let mut most = 0;
    for expected in 0..MANY {
        let next = link.next_within(LONG);
        let Some(FromApp::Input { number, .. }) = next else {
            panic!("input {expected}, not {next:?}");
        };
        assert_eq!(number, InputNumber(expected));
        link.shared
            .inbox
            .change(|waiting| most = most.max(waiting.len()));
    }
    assert!(most <= 1024, "{most} waited");
    let (sent, _app) = finish("the app sends", sender);
    assert!(sent);
    Ok(())
}

#[test]
fn another_thread_ends_the_wait_of_the_main_loop_once() -> Outcome {
    let (link, app) = meet()?;
    let handle = link.handle();
    // Before the wait it counts too, and many times as once.
    for _ in 0..10 {
        handle.wake();
    }
    assert!(link.next_within(LONG).is_none());
    let short = Duration::from_millis(50);
    let start = Instant::now();
    assert!(link.next_within(short).is_none());
    assert!(start.elapsed() >= short, "it woke twice");
    let waker = thread::spawn(move || {
        thread::sleep(short);
        handle.wake();
    });
    assert!(link.next_within(LONG).is_none());
    finish("the waker", waker);
    // Nothing that comes from the app is lost by that.
    let input = Input::Focus { has: true };
    link.handle().wake();
    app.say(Kind::Input, 1, &input)?;
    assert!(link.next_within(LONG).is_none());
    assert!(matches!(
        link.next_within(LONG),
        Some(FromApp::Input { .. })
    ));
    link.handle().wake();
    app.say(Kind::Input, 2, &input)?;
    let start = Instant::now();
    while start.elapsed() < LONG {
        if let Some(message) = link.next() {
            assert!(matches!(message, FromApp::Input { .. }));
            return Ok(());
        }
    }
    Err("the wake hides the input".into())
}

/// Nobody calls `next` here, as in an engine that is stuck in a long round.
fn end_of_a_busy(link: &Link) -> Ended {
    let handle = link.handle();
    in_time("the engine hears of the end", move || {
        handle.wait_for_the_end()
    })
}

#[test]
fn a_busy_engine_hears_who_ended_the_connection() -> Outcome {
    let (link, app) = meet()?;
    drop(app);
    assert_eq!(end_of_a_busy(&link), Ended::ByTheApp);
    let (link, app) = meet()?;
    let handle = link.handle();
    let waiting = thread::spawn(move || handle.wait_for_the_end());
    in_time("the engine leaves", || link.leave(Leaving::Asked));
    assert_eq!(finish("the end is heard", waiting), Ended::ByTheEngine);
    drop(app);
    Ok(())
}

/// The engine does not read as far as the goodbye, and on Windows the connections stay open as
/// long as the process of the app.
#[test]
fn a_busy_engine_hears_that_an_app_left_that_still_runs() -> Outcome {
    let (link, app) = meet()?;
    // More than the engine takes in.
    for number in 0..1100 {
        app.say(Kind::Input, number, &Input::Focus { has: true })?;
    }
    app.say(Kind::Goodbye, 0, &())?;
    app.pictures.say_gone();
    assert_eq!(end_of_a_busy(&link), Ended::ByTheApp);
    drop(app);
    Ok(())
}

/// Reads until the next answer to a ping, and returns its number.
fn next_pong(messages: &Stream) -> Result<u64, Box<dyn Error>> {
    let mut reader = Reader::new(messages, LARGEST_MESSAGE);
    let frame = reader.read()?;
    assert_eq!(frame.kind, Kind::Pong);
    Ok(frame.number)
}

/// Nobody calls `next` here, as while a very long edit goes on.
#[test]
fn an_engine_that_says_that_it_works_is_not_silent() -> Outcome {
    let (link, app) = meet()?;
    app.say(Kind::Ping, 1, &())?;
    app.ask(2)?;
    // The ping is in the engine before the work begins, or comes after that. Both get an answer.
    let working = link.handle().works(LONG);
    let messages = app.messages;
    let (pong, app) = in_time("the ping before the work", move || {
        let pong = next_pong(&messages).map_err(|error| error.to_string());
        (pong, Puppet { messages, ..app })
    });
    assert_eq!(pong?, 1);
    app.say(Kind::Ping, 3, &())?;
    let messages = app.messages;
    let (pong, app) = in_time("the ping in the work", move || {
        let pong = next_pong(&messages).map_err(|error| error.to_string());
        (pong, Puppet { messages, ..app })
    });
    assert_eq!(pong?, 3);
    // The question waits for the main loop.
    let next = link.shared.inbox.take_within(LONG);
    assert!(matches!(
        next,
        Next::Item(Incoming::Asked { number: 2, .. })
    ));
    drop(working);
    // After it, and after its limit, the main loop has to answer itself.
    for number in [4, 5] {
        app.say(Kind::Ping, number, &())?;
        let next = link.shared.inbox.take_within(LONG);
        assert!(matches!(next, Next::Item(Incoming::Ping(of)) if of == number));
        *link.shared.works() = Some(Instant::now());
    }
    Ok(())
}

#[test]
fn news_that_is_too_large_says_that_everything_changed() -> Outcome {
    let (link, app) = meet()?;
    let mut changes = SceneChanges::default();
    let key = SceneText::from("x".repeat(LARGEST_MESSAGE));
    changes.parts = vec![ThingParts {
        thing: ThingNumber(1),
        keys: vec![key],
    }];
    let news = |changes| Event::SceneChanged {
        scene: "assets/a.bsn".to_owned().try_into().expect("a path"),
        changes,
        state: SceneState::new(7),
    };
    link.tell(news(changes))?;
    let messages = app.messages;
    let told: Option<Event> = in_time("the news", move || {
        let mut reader = Reader::new(&messages, LARGEST_MESSAGE);
        read_body(reader.read().ok()?.body)
    });
    assert_eq!(told, Some(news(SceneChanges::everything())));
    Ok(())
}

#[test]
fn the_engine_knows_when_its_last_words_are_out() -> Outcome {
    let (link, app) = meet()?;
    let flush = |link: Link, what, limit| {
        let (flushed, link) = in_time(what, move || (link.flush(limit), link));
        (flushed, link)
    };
    let (nothing_waits, link) = flush(link, "nothing waits", LONG);
    assert!(nothing_waits);
    // The app reads nothing, so in the end the engine cannot get rid of its news.
    let text = Text::new("x".repeat(4000))?;
    let event = Event::Problem {
        file: None,
        scene: None,
        text,
        reason: None,
    };
    while link.tell(event.clone()).is_ok() {}
    let short = Duration::from_millis(50);
    let (read, link) = flush(link, "nobody reads", short);
    assert!(!read);
    let reader = thread::spawn(move || all_said(&app.messages).len());
    let (read, link) = flush(link, "the app reads", LONG);
    assert!(read);
    in_time("the goodbye", move || drop(link));
    assert!(finish("the app reads as far as the goodbye", reader) > 1);
    Ok(())
}

/// The engine then still has unsaved edits to keep, and only a second for it.
#[test]
fn the_engine_does_not_wait_for_an_app_that_is_gone() -> Outcome {
    const SOON: Duration = Duration::from_secs(20);
    let news = || Event::Problem {
        file: None,
        scene: None,
        text: Text::shortened(&"n".repeat(4000)),
        reason: None,
    };
    for goes_before in [true, false] {
        let (link, app) = meet()?;
        while link.tell(news()).is_ok() {}
        let start = Instant::now();
        let goes = thread::spawn(move || {
            if !goes_before {
                thread::sleep(Duration::from_millis(300));
            }
            drop(app);
        });
        if goes_before {
            finish("the app goes", goes);
            while !matches!(link.next_within(LONG), Some(FromApp::Gone(_)) | None) {}
        }
        assert!(!link.flush(LONG));
        assert!(start.elapsed() < SOON, "{goes_before}");
    }
    Ok(())
}

#[test]
fn the_engine_knows_which_picture_shows_an_input_first() {
    let mut last = LastPicture::default();
    let seen = [0, 0, 3, 3, 3, 7].map(|input| {
        last.follow(InputNumber(input));
        (last.number, last.first, last.input.get())
    });
    let expected = [
        (1, 1, 0),
        (2, 1, 0),
        (3, 3, 3),
        (4, 3, 3),
        (5, 3, 3),
        (6, 6, 7),
    ];
    assert_eq!(seen, expected);
}
