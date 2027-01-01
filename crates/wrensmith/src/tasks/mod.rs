// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Work on the interface thread that lives as long as the app, and work that can wait for a disk.
//!
//! A detached task can outlive the app, and GPUI panics when it then asks for it. A task that
//! the app itself holds is cancelled together with the app.

mod look;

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
    cx.background_spawn(begin(name, work))
}

/// Does the same, and its answer needs no background thread of GPUI either.
///
/// The end of the app waits for its last work like this, because all those threads can be busy then.
pub(crate) fn begin<T: Send + 'static>(
    name: &str,
    work: impl FnOnce() -> T + Send + 'static,
) -> impl Future<Output = T> + Send + 'static {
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
    if let Err(error) = thread::Builder::new().name(name.into()).spawn(does) {
        tracing::warn!(%error, "the system gives no thread");
    }
    async move {
        if let Ok(answer) = told.recv().await {
            return answer;
        }
        let work = work.lock().unwrap_or_else(PoisonError::into_inner).take();
        match work {
            // There was no thread for it.
            Some(work) => work(),
            // It panicked, and the report of that is written.
            None => std::future::pending().await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::begin;

    /// Nothing of GPUI runs here, so an end of the app does not wait for its busy threads.
    #[test]
    fn the_answer_of_the_last_work_needs_no_thread_of_gpui() {
        assert_eq!(futures_lite::future::block_on(begin("work", || 7)), 7);
    }
}
