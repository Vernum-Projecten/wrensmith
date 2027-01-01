// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A server on this computer that does what a bad day on the internet does.

use std::collections::BTreeMap;
use std::io::{self, BufRead as _, BufReader, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

/// What the server does with one file.
#[derive(Clone)]
pub(crate) enum File {
    Whole(Vec<u8>),
    /// Every answer ends in the middle.
    Cut(Vec<u8>),
    /// The first answer ends in the middle, and the next one goes on from there.
    CutOnce(Vec<u8>),
    /// The second half waits until the test lets go.
    Held(Vec<u8>, Arc<Mutex<Receiver<()>>>),
    /// The server refuses, with this status and these headers.
    Refused(&'static str),
}

impl File {
    /// Returns a file whose second half waits until the sender is used or dropped.
    pub(crate) fn held(bytes: Vec<u8>) -> (Self, Sender<()>) {
        let (sender, receiver) = channel();
        (Self::Held(bytes, Arc::new(Mutex::new(receiver))), sender)
    }
}

type Shared<T> = Arc<Mutex<T>>;

pub(crate) struct Server {
    pub(crate) address: String,
    files: Shared<BTreeMap<String, File>>,
    asked: Shared<Vec<String>>,
}

impl Server {
    pub(crate) fn new() -> io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let server = Self {
            address: format!("http://{}", listener.local_addr()?),
            files: Shared::default(),
            asked: Shared::default(),
        };
        let (files, asked) = (Arc::clone(&server.files), Arc::clone(&server.asked));
        // It ends with the program of the test.
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (files, asked) = (Arc::clone(&files), Arc::clone(&asked));
                thread::spawn(move || drop(answer(stream, &files, &asked)));
            }
        });
        Ok(server)
    }

    pub(crate) fn serve(&self, name: &str, file: File) {
        lock(&self.files).insert(format!("/{name}"), file);
    }

    pub(crate) fn remove(&self, name: &str) {
        lock(&self.files).remove(&format!("/{name}"));
    }

    /// How often somebody asked for this file.
    pub(crate) fn asked_for(&self, name: &str) -> usize {
        let name = format!("/{name}");
        lock(&self.asked)
            .iter()
            .filter(|asked| **asked == name)
            .count()
    }
}

fn lock<T>(shared: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

fn answer(
    mut stream: TcpStream,
    files: &Mutex<BTreeMap<String, File>>,
    asked: &Mutex<Vec<String>>,
) -> io::Result<()> {
    let (mut name, mut from) = (String::new(), 0_usize);
    for line in BufReader::new(stream.try_clone()?).lines() {
        let line = line?;
        if line.is_empty() {
            break;
        }
        if let Some(rest) = line.strip_prefix("GET ") {
            let asked = rest.split(' ').next().unwrap_or_default();
            // A proxy gets the whole address.
            let path = asked
                .strip_prefix("http://")
                .and_then(|address| address.find('/').and_then(|begin| address.get(begin..)));
            path.unwrap_or(asked).clone_into(&mut name);
        }
        if let Some(range) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
            from = range.trim_end_matches('-').parse().unwrap_or(0);
        }
    }
    let count = {
        let mut asked = lock(asked);
        asked.push(name.clone());
        asked.iter().filter(|one| **one == name).count()
    };
    let Some(file) = lock(files).get(&name).cloned() else {
        return stream.write_all(b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\n\r\n");
    };
    let bytes = match &file {
        File::Refused(how) => {
            return write!(stream, "HTTP/1.1 {how}\r\ncontent-length: 0\r\n\r\n");
        }
        File::Whole(bytes) | File::Cut(bytes) | File::CutOnce(bytes) | File::Held(bytes, _) => {
            bytes
        }
    };
    let goes_on = matches!(file, File::CutOnce(_)) && from > 0;
    let rest = bytes
        .get(if goes_on { from } else { 0 }..)
        .unwrap_or_default();
    if goes_on {
        let (last, all) = (bytes.len() - 1, bytes.len());
        write!(
            stream,
            "HTTP/1.1 206 Partial Content\r\ncontent-range: bytes {from}-{last}/{all}\r\n"
        )?;
    } else {
        write!(stream, "HTTP/1.1 200 OK\r\n")?;
    }
    if matches!(file, File::CutOnce(_)) {
        write!(stream, "etag: \"one\"\r\n")?;
    }
    write!(
        stream,
        "content-length: {}\r\nconnection: close\r\n\r\n",
        rest.len()
    )?;
    let (first, second) = rest.split_at(rest.len().div_ceil(2));
    stream.write_all(first)?;
    match &file {
        File::Cut(_) => return Ok(()),
        File::CutOnce(_) if count == 1 => return Ok(()),
        File::Held(_, gate) => {
            stream.flush()?;
            // An error means that the test is done with it.
            let _let_go: Result<(), _> = lock(gate).recv();
        }
        _ => {}
    }
    stream.write_all(second)
}
