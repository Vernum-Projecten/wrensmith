// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io::{BufRead, Read, Write};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use rustix::process::getppid;
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::iterator::Signals;

use super::ANSWER;
use crate::ending::Kin;
use crate::records::{Recorded, end_all};

/// How long the programs may take when they are asked to end.
const POLITE: Duration = Duration::from_secs(3);
/// The same when the computer is stopping, which does not wait long for anyone.
const HASTY: Duration = Duration::from_secs(1);
/// How often to look whether the app is still there, besides waiting for the pipe.
const LOOK: Duration = Duration::from_secs(2);
/// The same after the guard was asked to end.
const LOOK_AGAIN: Duration = Duration::from_millis(50);
/// How long the app may outlive the guard after the guard was asked to end.
const TOGETHER: Duration = Duration::from_secs(5);
/// No list is longer than this.
const LONGEST: u64 = 4_000_000;

enum Heard {
    List(Vec<Recorded>),
    /// The pipe is closed, so the app is gone.
    AppIsGone,
    /// Someone wants the guard to end.
    AskedToEnd,
}

/// Reads one list after another, and ends what the last one names when the app is gone.
///
/// It answers each list, so that the app knows that someone listens.
pub(super) fn stand(app: impl BufRead, mut answers: impl Write + Send) {
    let parent = getppid();
    let (tell, heard) = sync_channel(16);
    listen_for_signals(tell.clone());
    // Reading happens here and waiting in a thread, because the input stays with `main`.
    thread::scope(|scope| {
        scope.spawn(move || {
            let answer = || {
                // NOTE: an app that is gone hears nothing, and the pipe of the lists says so too.
                drop(answers.write_all(&[ANSWER]).and_then(|()| answers.flush()));
            };
            let app_lives = || getppid() == parent;
            if let Some((programs, limit)) = watch(&heard, answer, app_lives, TOGETHER) {
                let mut programs: Vec<Kin> = programs.iter().map(Recorded::kin).collect();
                // Nobody listens to the guard. What stays is in the file for the next start.
                if let Err(error) = end_all(&mut programs, limit) {
                    tracing::warn!(%error, "programs of the app are still running");
                }
            }
            // The other thread can still wait for the pipe, and there is nothing left to do.
            leave();
        });
        read(app, &tell);
    });
}

/// Waits until the app is gone, and returns what to end and how long that may take.
///
/// Returns `None` when the guard was asked to end and the app goes on without it.
fn watch(
    heard: &Receiver<Heard>,
    mut answer: impl FnMut(),
    app_lives: impl Fn() -> bool,
    together: Duration,
) -> Option<(Vec<Recorded>, Duration)> {
    let mut last = Vec::new();
    let mut asked: Option<Instant> = None;
    loop {
        let look = if asked.is_some() { LOOK_AGAIN } else { LOOK };
        let gone = match heard.recv_timeout(look) {
            Ok(Heard::List(programs)) => {
                last = programs;
                answer();
                false
            }
            Ok(Heard::AskedToEnd) => {
                asked.get_or_insert_with(Instant::now);
                false
            }
            // The pipe can stay open by accident in a program of the app.
            Err(RecvTimeoutError::Timeout) => !app_lives(),
            Ok(Heard::AppIsGone) | Err(RecvTimeoutError::Disconnected) => true,
        };
        if gone {
            let limit = if asked.is_some() { HASTY } else { POLITE };
            return Some((last, limit));
        }
        if asked.is_some_and(|asked| asked.elapsed() > together) {
            return None;
        }
    }
}

fn listen_for_signals(tell: SyncSender<Heard>) {
    // NOTE: without this the guard still works, and only ends too early when it is asked to.
    let Ok(mut signals) = Signals::new([SIGTERM, SIGHUP, SIGINT]) else {
        return;
    };
    let listening = thread::Builder::new()
        .name("signals".into())
        .spawn(move || {
            for _signal in signals.forever() {
                if tell.send(Heard::AskedToEnd).is_err() {
                    return;
                }
            }
        });
    if let Err(error) = listening {
        tracing::warn!(%error, "the guard does not hear that it is asked to end");
    }
}

fn read(mut app: impl BufRead, tell: &SyncSender<Heard>) {
    loop {
        let mut line = Vec::new();
        let heard = match app.by_ref().take(LONGEST).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => Heard::AppIsGone,
            // A line that was cut off by the end of the app is no list.
            Ok(_) => match serde_json::from_slice(&line) {
                Ok(programs) => Heard::List(programs),
                Err(_cut_off) => continue,
            },
        };
        let gone = matches!(heard, Heard::AppIsGone);
        if tell.send(heard).is_err() || gone {
            return;
        }
    }
}

#[expect(
    clippy::exit,
    reason = "the guard is a process of its own, and this is its end"
)]
fn leave() {
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn programs() -> Vec<Recorded> {
        vec![Recorded::new("tool", &Kin::new(5, true, []))]
    }

    #[test]
    fn a_guard_that_is_asked_to_end_does_its_work_when_the_app_ends_too() {
        let (tell, heard) = sync_channel(8);
        for message in [Heard::List(programs()), Heard::AskedToEnd, Heard::AppIsGone] {
            tell.send(message).expect("a listener");
        }
        let result = watch(&heard, || {}, || true, TOGETHER);
        assert_eq!(result, Some((programs(), HASTY)));
    }

    #[test]
    fn a_guard_alone_ends_when_it_is_asked_and_the_app_stays() {
        let (tell, heard) = sync_channel(8);
        tell.send(Heard::List(programs())).expect("a listener");
        tell.send(Heard::AskedToEnd).expect("a listener");
        assert_eq!(watch(&heard, || {}, || true, Duration::ZERO), None);
    }

    #[test]
    fn the_guard_sees_that_the_app_is_gone_while_the_pipe_stays_open() {
        let (tell, heard) = sync_channel(8);
        tell.send(Heard::List(programs())).expect("a listener");
        let result = watch(&heard, || {}, || false, TOGETHER);
        assert_eq!(result, Some((programs(), POLITE)));
    }

    #[test]
    fn the_guard_answers_each_list() {
        let (tell, heard) = sync_channel(8);
        for message in [
            Heard::List(programs()),
            Heard::AskedToEnd,
            Heard::List(programs()),
            Heard::AppIsGone,
        ] {
            tell.send(message).expect("a listener");
        }
        let mut answers = 0;
        assert!(watch(&heard, || answers += 1, || true, TOGETHER).is_some());
        assert_eq!(answers, 2);
    }
}
