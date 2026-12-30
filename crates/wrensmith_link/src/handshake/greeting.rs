// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use semver::Version;
use serde::{Deserialize, Serialize};

use super::{Introduction, Protocols, Token, WhyNot};

/// The first message of each connection, from the engine.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Greeting {
    /// This connection is for messages.
    Messages {
        token: Token,
        protocols: Protocols,
        introduction: Introduction,
    },
    /// This connection is for pictures.
    Pictures { token: Token },
}

/// What the app says to a greeting. A wrong token gets no word.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Welcome {
    /// Both speak this version. The token is for the connection with pictures.
    Messages {
        protocol: u32,
        app: Version,
        pictures: Token,
    },
    Pictures {},
    Refused {
        why: WhyNot,
        protocols: Protocols,
        app: Version,
    },
}
