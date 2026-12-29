// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::sync::mpsc::{RecvTimeoutError, sync_channel};
use std::thread;
use std::time::Duration;

use interprocess::local_socket::Stream;
use interprocess::local_socket::traits::Stream as _;

use super::address::Address;
use super::message::{Answer, read_answer, write_request};
use super::{Request, wire};

/// What came of asking the first process.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Asked {
    Answered { answer: Answer, process: u32 },
    NobodyThere,
    TooLate,
}

/// Asks the process at an address, and waits at most for `limit`.
///
/// The conversation has a thread of its own, because pipes of Windows have no time limits.
/// When it takes too long, the thread stays until this process ends.
pub(super) fn ask(address: &Address, request: &Request, limit: Duration) -> Asked {
    // The first process gives up a little earlier, so its answer still arrives.
    let wait = limit.mul_f32(0.8);
    let (done, answered) = sync_channel(1);
    let address = address.clone();
    let message = write_request(request, wait);
    let conversation = thread::Builder::new().name("first start".to_owned());
    let started = conversation.spawn(move || {
        let answer = message
            .map_err(io::Error::from)
            .and_then(|message| talk(&address, &message));
        // Nobody listens any more when it took too long.
        drop(done.try_send(answer));
    });
    if started.is_err() {
        return Asked::NobodyThere;
    }
    match answered.recv_timeout(limit) {
        Ok(Ok((answer, process))) => Asked::Answered { answer, process },
        Ok(Err(_)) | Err(RecvTimeoutError::Disconnected) => Asked::NobodyThere,
        Err(RecvTimeoutError::Timeout) => Asked::TooLate,
    }
}

fn talk(address: &Address, message: &[u8]) -> io::Result<(Answer, u32)> {
    let mut stream = Stream::connect(address.socket()?)?;
    wire::send(&mut stream, message)?;
    let answer = wire::receive(&mut stream)?;
    read_answer(&answer).ok_or_else(|| io::ErrorKind::InvalidData.into())
}
