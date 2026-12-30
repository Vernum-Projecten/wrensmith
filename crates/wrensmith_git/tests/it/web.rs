// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A small web server on this computer that wants a sign-in, as GitHub does for a private project.
//!
//! It gives out files, which is the older way of Git to copy a project.
//! <https://git-scm.com/docs/gitprotocol-http>

use std::fs;
use std::io::{BufRead as _, BufReader, Write as _};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

/// `ann:hunter2!secret` in Base64.
const SIGN_IN: &str = "Basic YW5uOmh1bnRlcjIhc2VjcmV0";
pub(crate) const NAME: &str = "ann";
pub(crate) const PASSWORD: &str = "hunter2!secret";

pub(crate) struct Web {
    address: SocketAddr,
    shared: Arc<Shared>,
}

struct Shared {
    folder: PathBuf,
    ends: AtomicBool,
    /// Whether each request came with the right sign-in.
    requests: Mutex<Vec<bool>>,
}

impl Web {
    /// Gives out the files of a folder to whoever has the sign-in.
    pub(crate) fn open(folder: &Path) -> std::io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let web = Self {
            address: listener.local_addr()?,
            shared: Arc::new(Shared {
                folder: folder.to_owned(),
                ends: AtomicBool::new(false),
                requests: Mutex::default(),
            }),
        };
        let shared = Arc::clone(&web.shared);
        thread::spawn(move || {
            for stream in listener.incoming() {
                if shared.ends.load(Ordering::Acquire) {
                    return;
                }
                let shared = Arc::clone(&shared);
                if let Ok(stream) = stream {
                    thread::spawn(move || drop(shared.answer(&stream)));
                }
            }
        });
        Ok(web)
    }

    pub(crate) fn address(&self, path: &str) -> String {
        format!("http://{}/{path}", self.address)
    }

    /// Says how many requests came with the sign-in, and how many without.
    pub(crate) fn requests(&self) -> (usize, usize) {
        let requests = self
            .shared
            .requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let with = requests.iter().filter(|signed_in| **signed_in).count();
        (with, requests.len() - with)
    }
}

impl Drop for Web {
    fn drop(&mut self) {
        self.shared.ends.store(true, Ordering::Release);
        drop(TcpStream::connect(self.address));
    }
}

impl Shared {
    fn answer(&self, stream: &TcpStream) -> std::io::Result<()> {
        let mut lines = BufReader::new(stream).lines();
        let first = lines.next().unwrap_or_else(|| Ok(String::new()))?;
        let mut signed_in = false;
        for line in lines {
            let line = line?;
            if line.is_empty() {
                break;
            }
            let (name, value) = line.split_once(": ").unwrap_or((&line, ""));
            signed_in |= name.eq_ignore_ascii_case("authorization") && value == SIGN_IN;
        }
        self.requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(signed_in);
        let path = first.split(' ').nth(1).unwrap_or("/");
        let path = path.split('?').next().unwrap_or(path);
        let file = self.folder.join(path.trim_start_matches('/'));
        let (status, more, body) = if !signed_in {
            (
                "401 Unauthorized",
                "WWW-Authenticate: Basic realm=\"games\"\r\n",
                Vec::new(),
            )
        } else if let (false, Ok(body)) = (path.contains(".."), fs::read(file)) {
            ("200 OK", "", body)
        } else {
            ("404 Not Found", "", Vec::new())
        };
        let mut stream = stream;
        write!(
            stream,
            "HTTP/1.1 {status}\r\n{more}Content-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )?;
        stream.write_all(&body)
    }
}
