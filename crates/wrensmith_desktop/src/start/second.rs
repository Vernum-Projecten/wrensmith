// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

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

/// How far the conversation is.
enum Step {
    /// The other process is there, and nothing was sent yet.
    Connected,
    Finished(io::Result<(Answer, u32)>),
}

/// Asks the process at an address, and waits at most for `limit`.
///
/// `before_sending` gets the number of the other process while that one still knows nothing.
/// The conversation has a thread of its own, because pipes of Windows have no time limits.
/// When it takes too long, the thread stays until this process ends.
pub(super) fn ask(
    address: &Address,
    request: &Request,
    limit: Duration,
    before_sending: &mut dyn FnMut(u32),
) -> Asked {
    let end = Instant::now().checked_add(limit);
    let left = || end.map_or(limit, |end| end.saturating_duration_since(Instant::now()));
    // Room for every step, so the thread never waits for somebody who left.
    let (report, steps) = sync_channel(2);
    let (go, may_send) = sync_channel(1);
    let conversation = {
        let (address, request) = (address.clone(), request.clone());
        move || {
            let result = talk(&address, &request, &report, &may_send);
            // Nobody listens any more when it took too long.
            drop(report.try_send(Step::Finished(result)));
        }
    };
    let thread = thread::Builder::new().name("first start".to_owned());
    if thread.spawn(conversation).is_err() {
        return Asked::NobodyThere;
    }
    loop {
        match steps.recv_timeout(left()) {
            Ok(Step::Connected) => {
                before_sending(address.process);
                // The first process gives up a little earlier, so its answer still arrives.
                let wait = left().mul_f32(0.8);
                if go.try_send(wait).is_err() {
                    return Asked::NobodyThere;
                }
            }
            Ok(Step::Finished(Ok((answer, process)))) => {
                return Asked::Answered { answer, process };
            }
            Ok(Step::Finished(Err(_))) | Err(RecvTimeoutError::Disconnected) => {
                return Asked::NobodyThere;
            }
            Err(RecvTimeoutError::Timeout) => return Asked::TooLate,
        }
    }
}

fn talk(
    address: &Address,
    request: &Request,
    report: &SyncSender<Step>,
    may_send: &Receiver<Duration>,
) -> io::Result<(Answer, u32)> {
    let mut stream = Stream::connect(address.socket()?)?;
    // Both only fail when the one who asks stopped waiting.
    let stopped = io::ErrorKind::TimedOut;
    report.try_send(Step::Connected).map_err(|_gone| stopped)?;
    let wait = may_send.recv().map_err(|_gone| stopped)?;
    wire::send(&mut stream, &write_request(request, wait)?)?;
    let answer = wire::receive(&mut stream)?;
    read_answer(&answer).ok_or_else(|| io::ErrorKind::InvalidData.into())
}
