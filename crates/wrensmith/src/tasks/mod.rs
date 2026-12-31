// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Work on the interface thread that lives as long as the app, and work that can wait for a disk.
//!
//! A detached task can outlive the app, and GPUI panics when it then asks for it. A task that
//! the app itself holds is cancelled together with the app.

mod look;

use std::future::poll_fn;
use std::pin::pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::Poll;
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

/// Waits for work, and returns nothing when the limit is over first. The work then goes on, and nobody hears
/// of it.
pub(crate) async fn within<T: 'static>(
    limit: impl Future<Output = ()>,
    work: Task<T>,
) -> Option<T> {
    let (mut limit, mut work) = (pin!(limit), pin!(work));
    poll_fn(|cx| {
        if let Poll::Ready(done) = work.as_mut().poll(cx) {
            return Poll::Ready(Some(done));
        }
        limit.as_mut().poll(cx).map(|()| None)
    })
    .await
}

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
    cx.background_spawn(async move {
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
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui_kit::{Task, TestAppContext};

    use super::within;

    #[gpui_kit::test]
    async fn work_without_an_end_ends_with_its_limit(cx: &mut TestAppContext) {
        let clock = cx.executor();
        let limit = || clock.timer(Duration::from_secs(60));
        assert_eq!(within(limit(), Task::ready(7)).await, Some(7));
        let never = clock.spawn(std::future::pending::<u8>());
        assert_eq!(within(limit(), never).await, None);
    }
}
