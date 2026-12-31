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

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::sync::{Arc, Mutex, PoisonError};

    use ureq::config::Config;
    use ureq::http::Uri;
    use ureq::unversioned::resolver::{ResolvedSocketAddrs, Resolver};
    use ureq::unversioned::transport::{
        Buffers, ConnectionDetails, Connector, LazyBuffers, NextTimeout, Transport,
    };

    use super::*;

    /// Stands for a server with a good certificate, which no server on this computer can have. The first answer
    /// leads to another address, and the next one has a file.
    #[derive(Clone, Debug)]
    struct Elsewhere {
        leads_to: &'static str,
        asked: Arc<Mutex<Vec<String>>>,
    }

    impl Connector for Elsewhere {
        type Out = Line;

        fn connect(
            &self,
            details: &ConnectionDetails<'_>,
            _: Option<()>,
        ) -> Result<Option<Line>, ureq::Error> {
            let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
            asked.push(details.uri.to_string());
            Ok(Some(Line {
                says: if asked.len() == 1 {
                    format!(
                        "HTTP/1.1 302 Found\r\nlocation: {}\r\ncontent-length: 0\r\n\r\n",
                        self.leads_to
                    )
                } else {
                    "HTTP/1.1 200 OK\r\ncontent-length: 4\r\n\r\nfile".to_owned()
                },
                buffers: LazyBuffers::new(4096, 4096),
                is_tls: details.needs_tls(),
            }))
        }
    }

    impl Resolver for Elsewhere {
        fn resolve(
            &self,
            _: &Uri,
            _: &Config,
            _: NextTimeout,
        ) -> Result<ResolvedSocketAddrs, ureq::Error> {
            let mut found = self.empty();
            found.push(([127, 0, 0, 1], 9).into());
            Ok(found)
        }
    }

    #[derive(Debug)]
    struct Line {
        says: String,
        buffers: LazyBuffers,
        is_tls: bool,
    }

    impl Transport for Line {
        fn buffers(&mut self) -> &mut dyn Buffers {
            &mut self.buffers
        }

        fn transmit_output(&mut self, _: usize, _: NextTimeout) -> Result<(), ureq::Error> {
            Ok(())
        }

        fn await_input(&mut self, _: NextTimeout) -> Result<bool, ureq::Error> {
            let says = std::mem::take(&mut self.says);
            let place = self.buffers.input_append_buf();
            for (byte, said) in place.iter_mut().zip(says.bytes()) {
                *byte = said;
            }
            self.buffers.input_appended(says.len());
            Ok(!says.is_empty())
        }

        fn is_open(&mut self) -> bool {
            false
        }

        fn is_tls(&self) -> bool {
            self.is_tls
        }
    }

    #[test]
    fn a_redirect_stays_on_https() -> Result<(), Box<dyn Error>> {
        for agent in [
            for_small_files(false),
            for_large_files(false, Duration::from_secs(1)),
        ] {
            for (leads_to, comes) in [("https://b.test/file", true), ("http://b.test/file", false)]
            {
                let server = Elsewhere {
                    leads_to,
                    asked: Arc::default(),
                };
                let agent =
                    Agent::with_parts(agent.config().clone(), server.clone(), server.clone());
                let answer = get(&agent, "https://a.test/file", 100);
                let asked = server.asked.lock().unwrap_or_else(PoisonError::into_inner);
                let is_right = match &answer {
                    Ok(file) => comes && file == b"file" && asked.len() == 2,
                    Err(problem) => {
                        !comes && asked.len() == 1 && problem.whole().contains("https only")
                    }
                };
                if !is_right {
                    return Err(format!("{leads_to}: {answer:?} after {asked:?}").into());
                }
            }
        }
        Ok(())
    }
}
