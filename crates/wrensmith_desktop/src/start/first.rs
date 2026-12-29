// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError, Weak};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use interprocess::local_socket::traits::{Listener as _, Stream as _};
use interprocess::local_socket::{Listener, Stream};
use wrensmith_project::Folders;

use super::address::{self, Address};
use super::message::{Answer, read_request, write_answer};
use super::{Request, StartError, wire};

/// Requests that are handled at the same time. Only the user's own programs can reach us.
const AT_ONCE: usize = 16;

/// How long a connection may take to send its request, where the system can limit that.
const SLOWEST: Duration = Duration::from_secs(5);

/// How long to wait when a connection cannot be accepted. The other side may just be gone.
const PAUSE: Duration = Duration::from_millis(20);

/// The only running app. It listens for later starts until this value is dropped.
pub struct First {
    folder: PathBuf,
    address: Address,
    stop: Arc<AtomicBool>,
    waiting: Arc<Waiting>,
    listening: Option<JoinHandle<()>>,
    /// Released last, so nobody becomes the first while this one still cleans up.
    _lock: File,
}

impl First {
    pub(super) fn listen(
        lock: File,
        folder: &Path,
        folders: &Folders,
        on_request: impl Fn(Incoming) + Send + Sync + 'static,
    ) -> Result<Self, StartError> {
        Address::remove(folder);
        let (listener, name) = address::listen(folder, folders).map_err(StartError::Listen)?;
        let address = Address::save(name, folder).map_err(StartError::Address)?;
        let stop = Arc::new(AtomicBool::new(false));
        let waiting = Arc::new(Waiting::default());
        let listening = {
            let (stop, waiting) = (Arc::clone(&stop), Arc::clone(&waiting));
            thread::Builder::new()
                .name("later starts".to_owned())
                .spawn(move || accept_all(&listener, &stop, &waiting, &Arc::new(on_request)))
                .map_err(StartError::Listen)?
        };
        Ok(Self {
            folder: folder.to_owned(),
            address,
            stop,
            waiting,
            listening: Some(listening),
            _lock: lock,
        })
    }
}

impl Drop for First {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.waiting.end();
        // Accepting waits for a connection, so make one. Without it the thread stays until
        // the process ends, which is soon.
        let woken = self.address.socket().and_then(Stream::connect);
        if let (Ok(_), Some(listening)) = (woken, self.listening.take()) {
            // It only fails after a panic, which has its own report.
            drop(listening.join());
        }
        Address::remove(&self.folder);
    }
}

impl fmt::Debug for First {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("First").finish_non_exhaustive()
    }
}

fn accept_all<F>(
    listener: &Listener,
    stop: &AtomicBool,
    waiting: &Arc<Waiting>,
    on_request: &Arc<F>,
) where
    F: Fn(Incoming) + Send + Sync + 'static,
{
    let busy = Arc::new(AtomicUsize::new(0));
    loop {
        let accepted = listener.accept();
        if stop.load(Ordering::Acquire) {
            return;
        }
        let Ok(stream) = accepted else {
            thread::sleep(PAUSE);
            continue;
        };
        let place = Place::take(&busy);
        let (waiting, on_request) = (Arc::clone(waiting), Arc::clone(on_request));
        // Without a place or a thread the connection closes, and the other side tries again.
        if let Some(place) = place {
            let handler = thread::Builder::new().name("later start".to_owned());
            drop(handler.spawn(move || {
                answer_one(stream, &waiting, &*on_request);
                drop(place);
            }));
        }
    }
}

/// One of the places for requests at the same time, which comes free when this is dropped.
struct Place(Arc<AtomicUsize>);

impl Place {
    fn take(busy: &Arc<AtomicUsize>) -> Option<Self> {
        let place = Self(Arc::clone(busy));
        (busy.fetch_add(1, Ordering::AcqRel) < AT_ONCE).then_some(place)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Reads one request and answers it. A connection that breaks needs no answer.
fn answer_one(mut stream: Stream, waiting: &Waiting, on_request: &impl Fn(Incoming)) {
    // NOTE: interprocess, `local_socket::traits::Stream`; pipes of Windows have no time
    // limits, so there a silent program keeps its place until it ends.
    drop(stream.set_recv_timeout(Some(SLOWEST)));
    drop(stream.set_send_timeout(Some(SLOWEST)));
    let Ok(message) = wire::receive(&mut stream) else {
        return;
    };
    let answer = match read_request(&message) {
        Ok((request, wait)) => waiting.offer(request, wait, on_request),
        Err(answer) => answer,
    };
    if let Ok(message) = write_answer(answer, process::id()) {
        drop(wire::send(&mut stream, &message));
    }
}

/// The requests that the app did not take yet.
#[derive(Debug, Default)]
struct Waiting(Mutex<State>);

#[derive(Debug, Default)]
struct State {
    ending: bool,
    decisions: Vec<Weak<Decision>>,
}

impl Waiting {
    /// Offers a request to the app, and waits until it takes it.
    fn offer(&self, request: Request, wait: Duration, on_request: &impl Fn(Incoming)) -> Answer {
        let decision = Arc::new(Decision::default());
        {
            let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            if state.ending {
                return Answer::Ending;
            }
            state.decisions.retain(|other| other.strong_count() > 0);
            state.decisions.push(Arc::downgrade(&decision));
        }
        on_request(Incoming {
            request,
            decision: Arc::clone(&decision),
        });
        decision.wait(wait)
    }

    /// Tells everyone who waits, and everyone who comes, that the app is ending.
    fn end(&self) {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        state.ending = true;
        for decision in state.decisions.drain(..) {
            if let Some(decision) = decision.upgrade() {
                decision.make(Answer::Ending);
            }
        }
    }
}

/// What happened to a request, which the app and the one who waits for it both decide.
#[derive(Debug, Default)]
struct Decision {
    answer: Mutex<Option<Answer>>,
    changed: Condvar,
}

impl Decision {
    /// Decides, unless the other side was first. Returns what holds from now on.
    fn make(&self, answer: Answer) -> Answer {
        let mut decided = self.answer.lock().unwrap_or_else(PoisonError::into_inner);
        let answer = *decided.get_or_insert(answer);
        self.changed.notify_all();
        answer
    }

    /// Waits for the app, and gives up after `limit`.
    fn wait(&self, limit: Duration) -> Answer {
        let decided = self.answer.lock().unwrap_or_else(PoisonError::into_inner);
        let waited = self
            .changed
            .wait_timeout_while(decided, limit, |decided| decided.is_none());
        drop(waited);
        self.make(Answer::NotTaken)
    }
}

/// What a later start asks, until the app takes it.
#[derive(Debug)]
pub struct Incoming {
    request: Request,
    decision: Arc<Decision>,
}

impl Incoming {
    /// Takes the request and tells the second process that it can end.
    ///
    /// Call it on the interface thread, just before opening what it asks for, so that an app
    /// that hangs does not take it. Returns nothing when the second process stopped waiting
    /// and told the user so, or when this app is ending.
    ///
    /// Dropping an `Incoming` without this says that the app is ending. The second process
    /// then tries to become the first one, until its time is over.
    #[must_use]
    pub fn take(mut self) -> Option<Request> {
        let taken = self.decision.make(Answer::Taken) == Answer::Taken;
        taken.then(|| std::mem::take(&mut self.request))
    }
}

impl Drop for Incoming {
    fn drop(&mut self) {
        self.decision.make(Answer::Ending);
    }
}
