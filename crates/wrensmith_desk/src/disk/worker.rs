// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread;

use tracing::error;
use wrensmith_link::message::{PathInProject, SceneState, UnixMillis};
use wrensmith_project::{ProjectPath, SaveError};
use wrensmith_scene::file::{Recovery, SaveSceneError, Saved, SceneName, ToSave};

use crate::ask::Reply;
use crate::bell::Bell;
use crate::read::describe;

/// Something to write.
pub(super) enum Job {
    Save {
        path: PathInProject,
        place: ProjectPath,
        to_save: ToSave,
        reply: Reply<SceneState>,
    },
    /// Keeps unsaved edits for a crash.
    Keep {
        path: PathInProject,
        folder: PathBuf,
        recovery: Recovery,
        /// The older ones of the same scene, which go once these are written.
        instead_of: Option<SceneName>,
    },
    /// Throws kept edits away.
    Forget {
        folder: PathBuf,
        name: SceneName,
        /// Whether the edits go too that the scene would get although nobody knows whose they are.
        claims: bool,
    },
    /// Says that all before it is done.
    Tell(Sender<()>),
    /// Is as slow as a busy disk.
    #[cfg(test)]
    Rest(std::time::Duration),
}

/// Something that was written, or not.
pub(super) enum Finished {
    Saved {
        path: PathInProject,
        result: Result<(Saved, Option<UnixMillis>), SaveSceneError>,
        reply: Reply<SceneState>,
    },
    Kept {
        path: PathInProject,
        result: Result<(), SaveError>,
    },
}

/// The thread that writes. It starts with the first job, and ends after the last one when this is
/// dropped.
#[derive(Default)]
pub(super) struct Worker {
    running: Option<Running>,
}

struct Running {
    jobs: Sender<Job>,
    /// Only the desk takes from it. The lock lets other threads hold this.
    finished: Mutex<Receiver<Finished>>,
    /// How many answers are still to come.
    open: usize,
}

impl Worker {
    /// Hands over a job. Returns it when the system gives no thread for it.
    pub(super) fn start(&mut self, job: Job, bell: &Bell) -> Option<Job> {
        if self.running.is_none() {
            self.running = begin(bell);
        }
        let Some(running) = &mut self.running else {
            return Some(job);
        };
        let answers = matches!(job, Job::Save { .. } | Job::Keep { .. });
        match running.jobs.send(job) {
            Ok(()) => {
                running.open = running.open.saturating_add(usize::from(answers));
                None
            }
            // It is gone after a panic, and the next job gets another one.
            Err(refused) => {
                self.running = None;
                Some(refused.0)
            }
        }
    }

    pub(super) fn take(&mut self) -> Option<Finished> {
        let running = self.running.as_mut()?;
        match running.finished.get_mut().ok()?.try_recv() {
            Ok(finished) => {
                running.open = running.open.saturating_sub(1);
                Some(finished)
            }
            Err(TryRecvError::Empty) => None,
            // It is gone after a panic, and nothing that waited for it is written.
            Err(TryRecvError::Disconnected) => {
                self.running = None;
                None
            }
        }
    }

    pub(super) const fn is_running(&self) -> bool {
        self.running.is_some()
    }

    pub(super) fn wait(&mut self, bell: &Bell) -> Wait {
        if self.running.is_none() {
            return Wait(None);
        }
        let (tell, told) = channel();
        self.start(Job::Tell(tell), bell);
        Wait(Some(told))
    }

    /// Leaves it as after a panic of the thread.
    #[cfg(test)]
    pub(super) fn lose_the_thread(&mut self) {
        self.running = Some(Running {
            jobs: channel().0,
            finished: Mutex::new(channel().1),
            open: 1,
        });
    }

    #[cfg(test)]
    pub(super) const fn is_idle(&self) -> bool {
        match &self.running {
            Some(running) => running.open == 0,
            None => true,
        }
    }
}

/// Waits until everything before it is written.
pub(crate) struct Wait(Option<Receiver<()>>);

impl Wait {
    /// Waits as long as it takes. Call it on a thread for the disk.
    pub(crate) fn until_done(self) {
        if let Some(told) = self.0 {
            // An error says that the thread is gone, and then nothing is written any more.
            let _is_gone = told.recv();
        }
    }
}

/// Asks the system when a file was written last.
pub(crate) fn saved_at(place: &ProjectPath) -> Option<UnixMillis> {
    UnixMillis::of(place.about().ok()?.changed?)
}

fn begin(bell: &Bell) -> Option<Running> {
    let (jobs, wanted) = channel::<Job>();
    let (tell, finished) = channel();
    let bell = bell.clone();
    let write = move || {
        // After a panic the room has to hear that nothing comes any more. What is made later goes first.
        let _rings = bell.at_the_end();
        let tell = tell;
        for job in wanted {
            let done = match job {
                Job::Save {
                    path,
                    place,
                    to_save,
                    reply,
                } => Finished::Saved {
                    result: to_save.save(&place).map(|saved| (saved, saved_at(&place))),
                    path,
                    reply,
                },
                Job::Keep {
                    path,
                    folder,
                    recovery,
                    instead_of,
                } => {
                    let result = recovery.save(&folder);
                    if let Some(old) = instead_of.filter(|_| result.is_ok())
                        && let Err(error) = Recovery::forget(&folder, &old)
                    {
                        error!(kind = ?error.kind(), "kept edits stay where they are");
                    }
                    Finished::Kept { path, result }
                }
                Job::Forget {
                    folder,
                    name,
                    claims,
                } => {
                    let claimed = if claims {
                        Recovery::claim(&folder, &name).map(drop)
                    } else {
                        Ok(())
                    };
                    if let Err(error) = claimed.and_then(|()| Recovery::forget(&folder, &name)) {
                        error!(kind = ?error.kind(), "kept edits stay where they are");
                    }
                    continue;
                }
                #[cfg(test)]
                Job::Rest(time) => {
                    thread::sleep(time);
                    continue;
                }
                Job::Tell(tell) => {
                    // Nobody may wait any more.
                    let _is_heard = tell.send(());
                    continue;
                }
            };
            if tell.send(done).is_err() {
                return;
            }
            bell.ring();
        }
    };
    let thread = thread::Builder::new().name("write".to_owned()).spawn(write);
    if let Err(error) = thread {
        error!("the system gives no thread to write: {}", describe(&error));
        return None;
    }
    Some(Running {
        jobs,
        finished: Mutex::new(finished),
        open: 0,
    })
}
