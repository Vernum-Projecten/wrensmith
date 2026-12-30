// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::sync_channel;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use wrensmith_link::channel::{Address, Listener, Stream, Timed};
use wrensmith_project::{Folders, Foreign};

use super::question::{About, Hint, Question, Secret};
use super::wire::{Answers, Asks, hear, say};

/// How long a stand-in may take to say its question. It does so at once.
const SLOWEST: Duration = Duration::from_secs(10);

/// How long to wait when a connection cannot be accepted.
const PAUSE: Duration = Duration::from_millis(20);

/// Questions that can be open at the same time. Git and SSH ask one after the other.
const MOST: usize = 8;

/// What came in.
pub(crate) enum Asked {
    Question(Question),
    /// SSH tells something and wants no answer.
    Notice(Foreign<String>),
}

/// Where the questions of one command of Git arrive. Nobody can come in when this is dropped.
pub(crate) struct Door {
    address: Address,
    shared: Arc<Shared>,
}

#[derive(Default)]
struct Shared {
    closed: AtomicBool,
    refused: AtomicBool,
    /// The secrets that were given, to take them out of what Git says.
    given: Mutex<Vec<Secret>>,
    /// How many questions are open now.
    open: Mutex<usize>,
}

impl Door {
    /// Opens a door. `tell` gets each question in a thread of its own.
    pub(crate) fn open(
        folders: &Folders,
        tell: impl Fn(Asked) + Clone + Send + 'static,
    ) -> io::Result<Self> {
        let listener = Listener::open(folders)?;
        let address = listener.address().clone();
        let shared = Arc::new(Shared::default());
        let theirs = Arc::clone(&shared);
        thread::Builder::new()
            .name("questions of git".into())
            .spawn(move || accept_all(&listener, &theirs, &tell))?;
        Ok(Self { address, shared })
    }

    /// Returns what the stand-in needs, for [`VARIABLE`](super::VARIABLE).
    pub(crate) fn address(&self) -> &Path {
        self.address.as_path()
    }

    /// Says whether the person gave no answer to a question.
    pub(crate) fn was_refused(&self) -> bool {
        self.shared.refused.load(Ordering::Acquire)
    }

    /// Says whether a question waits for the person.
    pub(crate) fn is_waiting(&self) -> bool {
        *self.shared.open() > 0
    }

    /// Takes every secret that was given out of a text.
    pub(crate) fn without_secrets(&self, text: String) -> String {
        /// A shorter one would take half of the words with it.
        const SHORTEST: usize = 4;
        let given = self
            .shared
            .given
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        given
            .iter()
            .filter(|secret| secret.0.len() >= SHORTEST)
            .fold(text, |text, secret| text.replace(&secret.0, "..."))
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.shared.closed.store(true, Ordering::Release);
        // This ends the wait for the next one.
        drop(Stream::connect(&self.address));
    }
}

impl Shared {
    fn open(&self) -> std::sync::MutexGuard<'_, usize> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes a place for one more question, if there is one.
    fn enter(&self) -> bool {
        let mut open = self.open();
        let has_room = *open < MOST;
        if has_room {
            *open = open.saturating_add(1);
        }
        has_room
    }

    fn leave(&self) {
        let mut open = self.open();
        *open = open.saturating_sub(1);
    }
}

fn accept_all(
    listener: &Listener,
    shared: &Arc<Shared>,
    tell: &(impl Fn(Asked) + Clone + Send + 'static),
) {
    loop {
        let stream = listener.accept();
        if shared.closed.load(Ordering::Acquire) {
            return;
        }
        let Ok(stream) = stream else {
            thread::sleep(PAUSE);
            continue;
        };
        if !shared.enter() {
            continue;
        }
        let (theirs, tell) = (Arc::clone(shared), tell.clone());
        let started = thread::Builder::new()
            .name("a question of git".into())
            .spawn(move || {
                if let Err(error) = hand_over(&stream, &theirs, &tell) {
                    tracing::debug!(%error, "a question of git was not understood");
                }
                theirs.leave();
            });
        if let Err(error) = started {
            tracing::warn!(%error, "a question of git gets no answer");
            shared.leave();
        }
    }
}

/// Reads one question, waits for the person, and brings the answer back.
fn hand_over(stream: &Stream, shared: &Shared, tell: &impl Fn(Asked)) -> io::Result<()> {
    let asks: Asks = hear(Timed::new(stream, SLOWEST))?;
    let hint = match asks.hint.as_deref() {
        Some("confirm") => Hint::YesOrNo,
        Some("none") => Hint::Nothing,
        _ => Hint::Answer,
    };
    if hint == Hint::Nothing {
        tell(Asked::Notice(asks.words.into()));
        return answer(stream, None);
    }
    let about = About::read(&asks.words, hint);
    let (reply, replied) = sync_channel(1);
    let question = Question::new(asks.words, about, reply);
    let is_secret = question.is_secret();
    tell(Asked::Question(question));
    // A question that is dropped gives an error here, and that is a refusal too.
    let given = replied.recv().ok().flatten();
    match &given {
        Some(secret) if is_secret => shared
            .given
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(secret.clone()),
        Some(_) => {}
        None => shared.refused.store(true, Ordering::Release),
    }
    answer(stream, given)
}

fn answer(stream: &Stream, given: Option<Secret>) -> io::Result<()> {
    let answer = given.map(|secret| secret.0);
    say(stream, &Answers { answer })?;
    stream.wait_until_read();
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use wrensmith_project::Build;

    use super::*;

    const LONG: Duration = Duration::from_secs(60);

    fn ask(door: &Door, words: &str, hint: Option<&str>) -> io::Result<Option<String>> {
        let stream = Stream::connect(&door.address)?;
        let asks = Asks {
            words: words.into(),
            hint: hint.map(Into::into),
        };
        say(&stream, &asks)?;
        hear::<Answers>(&stream).map(|answers| answers.answer)
    }

    #[test]
    fn a_question_finds_its_answer_and_leaves_no_trace() -> Result<(), Box<dyn std::error::Error>> {
        let around = tempfile::tempdir()?;
        let folders = Folders::inside(around.path(), Build::Release);
        let (tell, told) = mpsc::channel();
        let door = Door::open(&folders, move |asked| drop(tell.send(asked)))?;
        thread::scope(|scope| {
            let asked = scope.spawn(|| ask(&door, "Password for 'https://a.b': ", None));
            let Ok(Asked::Question(question)) = told.recv_timeout(LONG) else {
                panic!("no question");
            };
            assert!(question.is_secret() && door.is_waiting());
            question.answer(Secret::typed("hunter2".into()));
            let answer = asked.join().expect("a thread").expect("an answer");
            assert_eq!(answer.as_deref(), Some("hunter2"));
            let said = door.without_secrets("no hunter2 here".into());
            assert_eq!(said, "no ... here");
            assert!(!door.was_refused());

            let asked = scope.spawn(|| ask(&door, "Username for 'https://a.b': ", None));
            drop(told.recv_timeout(LONG));
            let answer = asked.join().expect("a thread").expect("an answer");
            assert_eq!(answer, None);
            assert!(door.was_refused());

            let asked = scope.spawn(|| ask(&door, "Touch your key", Some("none")));
            assert!(matches!(told.recv_timeout(LONG), Ok(Asked::Notice(_))));
            assert!(asked.join().expect("a thread").is_ok());
        });
        let address = door.address.clone();
        drop(door);
        // The door closes in its own thread.
        while Stream::connect(&address).is_ok() {
            thread::yield_now();
        }
        Ok(())
    }

    #[test]
    fn rubbish_asks_nothing() -> Result<(), Box<dyn std::error::Error>> {
        let around = tempfile::tempdir()?;
        let folders = Folders::inside(around.path(), Build::Release);
        let (tell, told) = mpsc::channel();
        let door = Door::open(&folders, move |asked| drop(tell.send(asked)))?;
        for text in ["\n", "{}\n", "[1]\n", "{\"words\":1}\n"] {
            let stream = Stream::connect(&door.address)?;
            io::Write::write_all(&mut &stream, text.as_bytes())?;
            assert!(hear::<Answers>(&stream).is_err());
        }
        assert!(told.try_recv().is_err());
        Ok(())
    }
}
