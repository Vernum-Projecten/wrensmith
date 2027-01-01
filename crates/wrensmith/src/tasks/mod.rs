// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Work on the interface thread that lives as long as the app, and work that can wait for a disk.
//!
//! A detached task can outlive the app, and GPUI panics when it then asks for it. A task that
//! the app itself holds is cancelled together with the app.

mod look;

use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use gpui_kit::{App, AppContext, Global, Task};

pub(crate) use look::{EVERY, Look};

#[derive(Default)]
struct Kept(Vec<Task<()>>);

impl Global for Kept {}

/// Lets a task go on until it is done or the app is gone.
pub(crate) fn keep(task: Task<()>, cx: &mut App) {
    let kept = &mut cx.default_global::<Kept>().0;
    kept.retain(|task| !task.is_ready());
    kept.push(task);
}

/// What a part of the app still has to do when the app ends.
pub(crate) type LastWork = Box<dyn FnOnce() + Send>;

/// Does work that can wait for a disk, on a thread of its own.
///
/// A network disk that is away can hold a question for minutes, and nothing ends it earlier. The
/// background threads of GPUI are few on Linux, and everything else waits for them. When the task
/// is dropped, nobody hears the answer any more.
pub(crate) fn on_own_thread<T: Send + 'static>(
    name: &str,
    work: impl FnOnce() -> T + Send + 'static,
    cx: &App,
) -> Task<T> {
    cx.background_spawn(begin(name, work, cx))
}

/// Does the same, and its answer needs no background thread of GPUI either.
///
/// The end of the app waits for its last work like this, because all those threads can be busy then. Only when the
/// system has no thread left, one of them does the work. Whoever waits never does it, because they could not give up.
pub(crate) fn begin<T: Send + 'static, W: FnOnce() -> T + Send + 'static>(
    name: &str,
    work: W,
    cx: &App,
) -> impl Future<Output = T> + Send + use<T, W> {
    begin_with(|thread, does| thread.spawn(does).map(drop), name, work, cx)
}

/// Gives work to a new thread of the system.
type Gives = fn(thread::Builder, Box<dyn FnOnce() + Send>) -> io::Result<()>;

fn begin_with<T: Send + 'static, W: FnOnce() -> T + Send + 'static>(
    gives: Gives,
    name: &str,
    work: W,
    cx: &App,
) -> impl Future<Output = T> + Send + use<T, W> {
    let (tells, told) = async_channel::bounded(1);
    let work = Arc::new(Mutex::new(Some(work)));
    let does = {
        let work = Arc::clone(&work);
        move || {
            let work = work.lock().unwrap_or_else(PoisonError::into_inner).take();
            if let Some(work) = work {
                // Fails when nobody waits for it any more.
                drop(tells.send_blocking(work()));
            }
        }
    };
    let begun = gives(thread::Builder::new().name(name.into()), Box::new(does));
    let helper = begun.err().and_then(|error| {
        tracing::warn!(%error, "the system gives no thread");
        let work = work.lock().unwrap_or_else(PoisonError::into_inner).take()?;
        Some(cx.background_spawn(async move { work() }))
    });
    async move {
        if let Some(helper) = helper {
            return helper.await;
        }
        match told.recv().await {
            Ok(answer) => answer,
            // It panicked, and the report of that is written.
            Err(_) => std::future::pending().await,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::pin::pin;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use futures_lite::future::{block_on, poll_once};
    use gpui_kit::TestAppContext;

    use super::{begin, begin_with};

    /// Nothing of GPUI runs while this waits, so an end of the app does not wait for its busy threads.
    #[gpui_kit::test]
    fn the_answer_of_the_last_work_needs_no_thread_of_gpui(cx: &mut TestAppContext) {
        let work = cx.update(|cx| begin("work", || 7, cx));
        assert_eq!(block_on(work), 7);
    }

    /// The end of the app gives up after some seconds, which it cannot do while it does the work itself.
    #[gpui_kit::test]
    fn whoever_waits_never_does_the_work_when_there_is_no_thread(cx: &mut TestAppContext) {
        let ran = Arc::new(AtomicBool::new(false));
        let runs = Arc::clone(&ran);
        let work = move || runs.store(true, Ordering::SeqCst);
        let work =
            cx.update(|cx| begin_with(|_, _| Err(io::Error::other("no thread")), "work", work, cx));
        let mut work = pin!(work);
        assert_eq!(block_on(poll_once(work.as_mut())), None);
        assert!(!ran.load(Ordering::SeqCst));
        cx.run_until_parked();
        assert!(ran.load(Ordering::SeqCst));
        assert_eq!(block_on(poll_once(work)), Some(()));
    }
}
