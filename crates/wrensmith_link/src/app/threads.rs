// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use super::last_state::Ended;
use super::outbox::Outgoing;
use super::shared::Shared;
use super::waits::{Outcome, Task};
use super::{Gone, News};
use crate::message::{Event, Leaving, Refusal};
use crate::picture::{Picture, receive};
use crate::queue::Next;
use crate::wire::{
    Frame, Kind, LARGEST_MESSAGE, ReadError, Reader, Rubbish, WriteError, Writer, read_body,
};

/// How long after the pictures the messages may still end, before it counts as broken.
const BOTH_END: Duration = Duration::from_secs(1);

/// The name of a thread, and what it does.
type Thread = (&'static str, fn(&Shared));

/// Starts the threads of a connection. They end with it, or with the process.
pub(super) fn start(shared: &Arc<Shared>) -> io::Result<()> {
    let threads: [Thread; 4] = [
        ("engine reader", read_messages),
        ("engine writer", write_messages),
        ("engine pictures", read_pictures),
        ("engine clock", keep_time),
    ];
    for (name, run) in threads {
        let shared = Arc::clone(shared);
        thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || run(&shared))?;
    }
    Ok(())
}

fn read_messages(shared: &Shared) {
    let mut reader = Reader::new(&shared.connection.messages, LARGEST_MESSAGE);
    let how = loop {
        let next = reader.read().and_then(|frame| {
            let taken = take_message(shared, &frame);
            taken.map_err(ReadError::Rubbish)
        });
        match next {
            Ok(None) => {}
            Ok(Some(leaving)) => break Gone::Left(leaving),
            Err(ReadError::Gone(_)) => break Gone::Lost,
            Err(ReadError::Rubbish(rubbish)) => break Gone::Rubbish(rubbish),
        }
    };
    shared.end(how);
}

/// Works on one message. Returns the reason when it is a goodbye.
fn take_message(shared: &Shared, frame: &Frame<'_>) -> Result<Option<Leaving>, Rubbish> {
    let number = frame.number;
    match frame.kind {
        Kind::Answer => {
            shared.answered(number, Ended::Worked);
            shared.waits.end(number, Outcome::Answered(frame.body))?;
        }
        Kind::Refusal => {
            let refusal = read_body(frame.body).unwrap_or(Refusal::Unknown);
            shared.answered(number, (&refusal).into());
            shared.waits.end(number, Outcome::Refused(refusal))?;
        }
        Kind::Event => {
            let event = read_body(frame.body);
            if let Some(Event::Problem {
                file: Some(scene),
                reason: Some(reason),
                ..
            }) = &event
                && reason.code.blames_the_scene()
            {
                shared.state().blame(scene.clone());
            }
            let news = event.map_or(News::NotUnderstood, News::Event);
            // An app that does not take its news makes the engine wait in the end.
            shared.news.put_waiting(news);
        }
        Kind::Pong => {
            shared.waits.pong(number)?;
            shared.tell_pulse();
        }
        Kind::Goodbye => {
            return Ok(Some(read_body(frame.body).unwrap_or(Leaving::Unknown)));
        }
        Kind::Invitation
        | Kind::Greeting
        | Kind::Welcome
        | Kind::Question
        | Kind::Cancel
        | Kind::Input
        | Kind::Ping => return Err(Rubbish::WrongKind),
    }
    Ok(None)
}

fn write_messages(shared: &Shared) {
    let mut writer = Writer::new(&shared.connection.messages, LARGEST_MESSAGE);
    while let Some(outgoing) = shared.outbox.take_waiting() {
        let written = match &outgoing {
            Outgoing::Question { number, question } => {
                writer.write(Kind::Question, *number, question)
            }
            Outgoing::Cancel(number) => writer.write_empty(Kind::Cancel, *number),
            Outgoing::Input { number, input } => writer.write(Kind::Input, *number, input),
            Outgoing::Ping(number) => writer.write_empty(Kind::Ping, *number),
            Outgoing::Goodbye => writer.write_empty(Kind::Goodbye, 0),
        };
        match (written, outgoing) {
            (Err(WriteError::Gone(_)), _) => {
                // The reader may still have a goodbye before it, so it says how it ended.
                shared.outbox.close();
                return;
            }
            (Err(WriteError::DoesNotFit), Outgoing::Question { number, .. }) => {
                shared.answered(number, Ended::NotBegun);
                // It is only gone already when the connection is over.
                let _known = shared.waits.end(number, Outcome::DoesNotFit);
            }
            // Everything else has a limit that fits.
            (Ok(()) | Err(WriteError::DoesNotFit), _) => {}
        }
    }
}

fn read_pictures(shared: &Shared) {
    let shown = |picture: &Picture| shared.shown(picture.input());
    match receive(&shared.connection.pictures, &shared.pictures, shown) {
        ReadError::Rubbish(rubbish) => shared.end(Gone::Rubbish(rubbish)),
        ReadError::Gone(_) => {
            // The messages know better why, so they come first.
            if shared.over.take_within(BOTH_END) == Next::Nothing {
                shared.end(Gone::Lost);
            }
        }
    }
}

fn keep_time(shared: &Shared) {
    loop {
        match shared.waits.next_task() {
            Task::TimeOut(late) => {
                for (number, tell) in late {
                    shared.outbox.put_always(Outgoing::Cancel(number));
                    tell(Outcome::TimedOut);
                }
            }
            Task::Ping(number) => {
                shared.outbox.put_always(Outgoing::Ping(number));
            }
            Task::Silent => shared.tell_pulse(),
            Task::Settled(questions) => shared.settle(&questions),
            Task::End => return,
        }
    }
}
