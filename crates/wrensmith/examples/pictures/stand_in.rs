// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! New versions that nobody made. It asks nobody on the internet and installs nothing, and it writes down
//! what the app wants of it. The tests use it too.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use wrensmith::{NewUpdater, Tell, Updater};
use wrensmith_update::{
    Amount, Asked, Change, Fits, Keeper, Next, Offer, Problem, State, Step, Version,
};

pub(crate) struct StandIn {
    pub(crate) keeper: Keeper,
    pub(crate) checked: Option<SystemTime>,
    pub(crate) is_due: bool,
    /// What a restart starts.
    pub(crate) installed: Option<PathBuf>,
    /// Whether the version takes its place at the end.
    pub(crate) takes_its_place: bool,
    is_seen: Mutex<bool>,
    state: Mutex<State>,
    tell: Mutex<Option<Tell>>,
    wanted: Mutex<Vec<&'static str>>,
}

impl StandIn {
    pub(crate) fn new(state: State) -> Self {
        Self {
            keeper: Keeper::App,
            checked: None,
            is_due: false,
            installed: None,
            takes_its_place: true,
            is_seen: Mutex::default(),
            state: Mutex::new(state),
            tell: Mutex::default(),
            wanted: Mutex::default(),
        }
    }

    /// Returns what the app gets for it.
    pub(crate) fn updater(self: &Arc<Self>) -> NewUpdater {
        let this = Arc::clone(self);
        NewUpdater::new(move |_, tell| {
            *held(&this.tell) = Some(tell);
            Arc::<Self>::clone(&this)
        })
    }

    /// Goes on to another state, and tells the app.
    pub(crate) fn becomes(&self, state: &State) {
        held(&self.state).clone_from(state);
        if let Some(tell) = held(&self.tell).as_ref() {
            tell(state);
        }
    }

    /// Returns what the app wanted since the last question.
    pub(crate) fn wanted(&self) -> Vec<&'static str> {
        std::mem::take(&mut *held(&self.wanted))
    }

    /// Says whether a person has seen the state.
    #[allow(dead_code, reason = "only the tests ask")]
    pub(crate) fn is_seen(&self) -> bool {
        *held(&self.is_seen)
    }

    fn wants(&self, what: &'static str) {
        held(&self.wanted).push(what);
    }
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Updater for StandIn {
    fn state(&self) -> State {
        held(&self.state).clone()
    }

    fn keeper(&self) -> Keeper {
        self.keeper
    }

    fn last_checked(&self) -> Option<SystemTime> {
        self.checked
    }

    fn is_due(&self, _: SystemTime) -> bool {
        self.is_due
    }

    fn was_seen(&self) {
        *held(&self.is_seen) = true;
    }

    fn check(&self, asked: Asked, _: SystemTime) {
        self.wants(match asked {
            Asked::ByApp => "check by the app",
            Asked::ByPerson => "check",
        });
    }

    fn download(&self) {
        self.wants("download");
    }

    fn stop(&self) {
        self.wants("stop");
    }

    fn skip(&self) {
        self.wants("skip");
    }

    fn remind_later(&self, _: SystemTime) {
        self.wants("later");
    }

    fn put_in_place(&self, next: Next) -> Result<Option<PathBuf>, Arc<Problem>> {
        self.wants(match next {
            Next::End => "install",
            Next::StartAgain => "install and start",
        });
        if self.takes_its_place {
            Ok(self.installed.clone().filter(|_| next == Next::StartAgain))
        } else {
            Err(Arc::new(Problem::NotAllowed("no".into())))
        }
    }

    fn installed(&self) -> Option<PathBuf> {
        self.installed.clone()
    }
}

/// Returns version 0.3.0, as the design shows it.
pub(crate) fn offer() -> Offer {
    Offer {
        version: Version::new(0, 3, 0),
        released: None,
        size: Some(48_200_000),
        changes: vec![
            Change {
                version: Version::new(0, 3, 0),
                heading: "30 January 2027".to_owned(),
                text: NEWEST.to_owned(),
            },
            Change {
                version: Version::new(0, 2, 0),
                heading: "15 January 2027".to_owned(),
                text: "### New\n\n- The inspector shows every value of the thing that you \
                       selected.\n"
                    .to_owned(),
            },
        ],
        page: None,
        deb: None,
        fits: Fits::Yes,
        newer: None,
    }
}

const NEWEST: &str = "### New\n\n\
    - The Scene panel. Move, turn and scale things in the 3D view.\n\
    - Checkpoints before an agent starts, so that you can always go back.\n\
    - New games have a file `.wrensmith/project.toml` with their settings.\n\n\
    ### Fixed\n\n\
    - The 3D view goes on after the computer slept.\n\n\
    You can read [how a scene is saved](https://example.com/scenes).\n";

pub(crate) fn offered() -> State {
    State::Offered(Arc::new(offer()))
}

pub(crate) fn loading(done: u64, total: Option<u64>) -> State {
    State::Downloading {
        offer: Arc::new(offer()),
        amount: Amount { done, total },
    }
}

pub(crate) fn preparing() -> State {
    State::Preparing(Arc::new(offer()))
}

pub(crate) fn ready() -> State {
    State::Ready(Arc::new(offer()))
}

/// Returns a version that is ready, beside a newer one that needs a newer system.
pub(crate) fn ready_beside_a_newer_one() -> State {
    let newer = Offer {
        version: Version::new(0, 4, 0),
        fits: Fits::Needs {
            oldest: "15".to_owned(),
            present: "14.6".to_owned(),
        },
        ..offer()
    };
    State::Ready(Arc::new(Offer {
        newer: Some(Arc::new(newer)),
        ..offer()
    }))
}

/// Returns the state after a problem with version 0.3.0.
pub(crate) fn failed(step: Step, problem: Problem) -> State {
    State::Failed {
        step,
        problem: Arc::new(problem),
        offer: (step != Step::Check).then(|| Arc::new(offer())),
    }
}
