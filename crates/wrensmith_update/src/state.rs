// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::Arc;
use std::time::SystemTime;

use crate::{Offer, Problem};

/// Says what is known about a new version, and what happens with it.
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub enum State {
    /// Nobody asked yet.
    #[default]
    Unknown,
    /// The file about versions is on its way.
    Checking {
        /// The new version that was known before.
        offer: Option<Arc<Offer>>,
    },
    /// There was nothing newer.
    Newest {
        /// When that was.
        checked: SystemTime,
    },
    /// There is a new version, and nothing was downloaded.
    Offered(Arc<Offer>),
    /// There is a new version, and a person skipped it or wants to hear about it later. One that was ready and is
    /// for later still takes its place when the app ends.
    Declined(Arc<Offer>),
    /// The package is on its way.
    Downloading {
        /// The new version.
        offer: Arc<Offer>,
        /// How far it is.
        amount: Amount,
    },
    /// The package is there. It is checked and laid beside the app.
    Preparing(Arc<Offer>),
    /// The new version takes its place when the app ends.
    Ready(Arc<Offer>),
    /// Something went wrong. The app that is installed works as before.
    Failed {
        /// What the app was doing.
        step: Step,
        /// What went wrong.
        problem: Arc<Problem>,
        /// The version that can be tried again.
        offer: Option<Arc<Offer>>,
    },
}

impl State {
    /// Says whether work goes on in the background.
    #[must_use]
    pub const fn is_busy(&self) -> bool {
        matches!(
            self,
            Self::Checking { .. } | Self::Downloading { .. } | Self::Preparing(_)
        )
    }

    /// Returns the new version, also while it is on its way.
    #[must_use]
    pub const fn offer(&self) -> Option<&Arc<Offer>> {
        match self {
            Self::Offered(offer)
            | Self::Declined(offer)
            | Self::Downloading { offer, .. }
            | Self::Preparing(offer)
            | Self::Ready(offer) => Some(offer),
            Self::Checking { offer } | Self::Failed { offer, .. } => offer.as_ref(),
            Self::Unknown | Self::Newest { .. } => None,
        }
    }
}

/// Says how far a download is.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Amount {
    /// The bytes that are here.
    pub done: u64,
    /// All bytes, when somebody said how many there are.
    pub total: Option<u64>,
}

/// Is a part of an update that can fail.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Step {
    /// Asking for the newest version.
    Check,
    /// Downloading the package and checking its signature.
    Download,
    /// Laying the new version beside the app.
    Prepare,
    /// Putting it in place at the end.
    PutInPlace,
}
