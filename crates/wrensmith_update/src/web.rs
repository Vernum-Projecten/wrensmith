// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Asks servers for a file.

use std::io::Read as _;
use std::time::Duration;

use ureq::Agent;
use ureq::config::ConfigBuilder;
use ureq::tls::{RootCerts, TlsConfig};
use ureq::typestate::AgentScope;

use crate::Problem;

const CONNECT: Duration = Duration::from_secs(15);

/// The time for one small file.
const SMALL: Duration = Duration::from_mins(1);

/// Speaks HTTPS only, also after a redirect. Without it, only a server on this computer answers, as in a test.
///
/// `ureq` finds a proxy in the environment, such as in `HTTPS_PROXY`.
fn agent(is_here: bool) -> ConfigBuilder<AgentScope> {
    let tls = TlsConfig::builder()
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    Agent::config_builder()
        .user_agent("Wrensmith")
        .tls_config(tls)
        .https_only(!is_here)
        .max_redirects(if is_here { 0 } else { 5 })
        .timeout_resolve(Some(CONNECT))
        .timeout_connect(Some(CONNECT))
}

/// Fetches files that are small.
pub(crate) fn for_small_files(is_here: bool) -> Agent {
    agent(is_here).timeout_global(Some(SMALL)).build().into()
}

/// Fetches files that can take any time, as long as the server is never silent for longer than this.
pub(crate) fn for_large_files(is_here: bool, silent: Duration) -> Agent {
    agent(is_here)
        .timeout_recv_response(Some(silent))
        .timeout_per_read(Some(silent))
        .build()
        .into()
}

/// Returns a small file.
pub(crate) fn get(agent: &Agent, address: &str, most: u64) -> Result<Vec<u8>, Problem> {
    let answer = agent.get(address).call().map_err(no_answer)?;
    let mut bytes = Vec::new();
    answer
        .into_body()
        .into_with_config()
        .limit(most)
        .reader()
        .read_to_end(&mut bytes)
        .map_err(no_answer)?;
    Ok(bytes)
}

pub(crate) fn no_answer(error: impl Into<crate::Cause>) -> Problem {
    Problem::NoAnswer(error.into())
}
