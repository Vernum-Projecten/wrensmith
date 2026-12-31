// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io::{self, Read as _};
use std::sync::Arc;
use std::thread;

use super::shared::{Incoming, Outgoing, Shared};
use super::{Ended, Gone};
use crate::alarm::Alarm;
use crate::message::{InputNumber, Refusal};
use crate::picture::send;
use crate::queue::Next;
use crate::wire::{
    Frame, Kind, LARGEST_MESSAGE, ReadError, Reader, Rubbish, WriteError, Writer, read_body,
};

/// The name of a thread, and what it does.
type Thread = (&'static str, fn(&Shared));

/// Starts the threads of a connection. They end with it, or with the process.
pub(super) fn start(shared: &Arc<Shared>) -> io::Result<()> {
    let threads: [Thread; 4] = [
        ("app reader", read_messages),
        ("app writer", write_messages),
        ("app pictures", send_pictures),
        ("app watch", watch),
    ];
    let alarm: Option<Thread> = Alarm::NEEDED.then_some(("app alarm", ring));
    for (name, run) in threads.into_iter().chain(alarm) {
        let shared = Arc::clone(shared);
        thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || run(&shared))?;
    }
    Ok(())
}

fn ring(shared: &Shared) {
    shared.alarm.ring(|| shared.inbox.wake());
}

fn read_messages(shared: &Shared) {
    let mut reader = Reader::new(&shared.connection.messages, LARGEST_MESSAGE);
    let how = loop {
        let next = reader.read().and_then(|frame| {
            let taken = take_message(shared, &frame);
            taken.map_err(ReadError::Rubbish)
        });
        match next {
            Ok(false) => {}
            Ok(true) => break Gone::Left,
            Err(ReadError::Gone(_)) => break Gone::Lost,
            Err(ReadError::Rubbish(rubbish)) => break Gone::Rubbish(rubbish),
        }
    };
    shared.end(how);
}

/// Works on one message. Returns whether it is a goodbye.
///
/// When the main loop is far behind this waits, and in the end the app does.
fn take_message(shared: &Shared, frame: &Frame<'_>) -> Result<bool, Rubbish> {
    let number = frame.number;
    let incoming = match frame.kind {
        Kind::Question => {
            let cancelled = shared.asked(number)?;
            let Some(question) = read_body(frame.body) else {
                let refusal = Refusal::NotUnderstood;
                shared.answer(number, Outgoing::Refusal { number, refusal });
                return Ok(false);
            };
            Incoming::Asked {
                number,
                question,
                cancelled,
            }
        }
        Kind::Input => {
            let number = InputNumber(number);
            read_body(frame.body).map_or(Incoming::UnknownInput { number }, |input| {
                Incoming::Input { number, input }
            })
        }
        Kind::Ping => {
            shared.ping(number);
            return Ok(false);
        }
        Kind::Cancel => {
            shared.cancel(number);
            return Ok(false);
        }
        Kind::Goodbye => return Ok(true),
        Kind::Invitation
        | Kind::Greeting
        | Kind::Welcome
        | Kind::Answer
        | Kind::Refusal
        | Kind::Event
        | Kind::Pong => return Err(Rubbish::WrongKind),
    };
    shared.inbox.put_waiting(incoming);
    Ok(false)
}

/// Waits for the end of the app on the connection for pictures. The other one can stand still, when
/// the main loop is busy and more messages wait than fit.
///
/// The app writes there only when it leaves, so anything that comes is the end.
fn watch(shared: &Shared) {
    drop((&shared.connection.pictures).read(&mut [0]));
    shared.over.note(Ended::ByTheApp);
}

fn write_messages(shared: &Shared) {
    let mut writer = Writer::new(&shared.connection.messages, LARGEST_MESSAGE);
    while let Some(outgoing) = shared.outbox.take_waiting() {
        let written = match &outgoing {
            Outgoing::Answer { number, answer } => {
                let answered =
                    writer.write_with(Kind::Answer, *number, |buffer| answer.write(buffer));
                match answered {
                    Err(WriteError::DoesNotFit) => {
                        writer.write(Kind::Refusal, *number, &Refusal::AnswerTooLarge)
                    }
                    other => other,
                }
            }
            Outgoing::Refusal { number, refusal } => write_refusal(&mut writer, *number, refusal),
            Outgoing::Event(event) => match writer.write(Kind::Event, 0, event) {
                Err(WriteError::DoesNotFit) => match event.shorter() {
                    Some(shorter) => writer.write(Kind::Event, 0, &shorter),
                    None => Ok(()),
                },
                other => other,
            },
            Outgoing::Pong(number) => writer.write_empty(Kind::Pong, *number),
            Outgoing::Mark(mark) => {
                shared.connection.messages.wait_until_read();
                mark.put_always(());
                Ok(())
            }
            Outgoing::Goodbye(why) => {
                let written = writer.write(Kind::Goodbye, 0, why);
                shared.connection.messages.wait_until_read();
                written
            }
        };
        if matches!(written, Err(WriteError::Gone(_))) {
            // The reader says how it ended.
            shared.outbox.close();
            break;
        }
    }
    while let Next::Item(left) = shared.outbox.take() {
        if let Outgoing::Mark(mark) = left {
            mark.close();
        }
    }
    shared.written.close();
}

/// Writes a refusal. The app takes one without a body for a reason that it does not know.
fn write_refusal(
    writer: &mut Writer<impl io::Write>,
    number: u64,
    refusal: &Refusal,
) -> Result<(), WriteError> {
    match writer.write(Kind::Refusal, number, refusal) {
        Err(WriteError::DoesNotFit) => writer.write_empty(Kind::Refusal, number),
        other => other,
    }
}

fn send_pictures(shared: &Shared) {
    // When it fails the app is gone, which the messages say.
    drop(send(&shared.connection.pictures, &shared.pictures));
    shared.pictures.close();
}
