// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io::{self, Read, Write};
use std::thread;
use std::time::Duration;

use interprocess::ConnectWaitMode;
use interprocess::os::windows::named_pipe::pipe_mode::Bytes;
use interprocess::os::windows::named_pipe::{DuplexPipeStream, PipeListener, PipeListenerOptions};
use interprocess::os::windows::security_descriptor::SecurityDescriptor;
use widestring::U16CString;
use wrensmith_project::Folders;

use super::{Address, ROOM_FOR_PICTURES, random_name, rights};

/// How long to wait for a place at a pipe. It is longer than a stranger can keep one.
const CONNECT: Duration = Duration::from_secs(5);

/// How often to look whether something came.
const POLL: Duration = Duration::from_millis(5);

/// A named pipe, where nobody comes in any more when this is dropped.
///
/// Its name stays as long as one of its connections is open.
#[derive(Debug)]
pub struct Listener {
    pipe: PipeListener<Bytes, Bytes>,
    address: Address,
}

impl Listener {
    /// Starts to listen.
    ///
    /// # Errors
    ///
    /// Returns what the system answered when it gives no pipe.
    pub fn open(folders: &Folders) -> io::Result<Self> {
        let id = folders.build().app_id();
        let name = format!(r"\\.\pipe\{id}-{}{}", random_name()?, random_name()?);
        let rule = U16CString::from_str(rights::only_this_user()).map_err(io::Error::other)?;
        // A pipe has its size from the start, and what goes through it is known later.
        let room = u32::try_from(ROOM_FOR_PICTURES).map_err(io::Error::other)?;
        let pipe = PipeListenerOptions::new()
            .path(name.as_str())
            .security_descriptor(Some(SecurityDescriptor::deserialize(&rule)?))
            .input_buffer_size_hint(room)
            .output_buffer_size_hint(room)
            .create_duplex::<Bytes>()?;
        Ok(Self {
            pipe,
            address: Address(name),
        })
    }

    /// Returns what the other process needs to come in.
    #[must_use]
    pub fn address(&self) -> &Address {
        &self.address
    }

    /// Waits for the next connection. Connect once more to end that wait.
    ///
    /// # Errors
    ///
    /// Returns what the system answered.
    pub fn accept(&self) -> io::Result<Stream> {
        self.pipe.accept().map(Stream)
    }
}

/// A connection that both sides read and write. A shared one works too, so two threads can use it.
#[derive(Debug)]
pub struct Stream(DuplexPipeStream<Bytes>);

impl Stream {
    /// Connects, or gives up after some seconds.
    ///
    /// When the listener is gone and a connection is still open, the system says that the pipe
    /// is busy, and would wait for a place for ever.
    ///
    /// # Errors
    ///
    /// Returns what the system answered, also for an address that leads elsewhere.
    pub fn connect(address: &Address) -> io::Result<Self> {
        let wait = ConnectWaitMode::Timeout(CONNECT);
        DuplexPipeStream::connect_by_path_with_wait_mode(address.here()?, wait).map(Self)
    }

    /// Reads what is there, or returns nothing when nothing comes in this time.
    ///
    /// The library says the same when nothing is there and when the other side is gone, so
    /// this returns nothing for both.
    pub(super) fn read_within(
        &self,
        buffer: &mut [u8],
        limit: Duration,
    ) -> io::Result<Option<usize>> {
        self.0.set_nonblocking(true)?;
        let read = (&self.0).read(buffer);
        self.0.set_nonblocking(false)?;
        match read {
            Ok(0) => {}
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
            read => return read.map(Some),
        }
        thread::sleep(limit.min(POLL));
        Ok(None)
    }

    /// The pipe got its room when it was made.
    #[expect(clippy::unused_self, reason = "a socket needs it")]
    pub(crate) fn make_room(&self, _: usize) {}

    /// Pipes have no time limits for writing. What is written with one has room in the pipe.
    #[expect(
        clippy::unused_self,
        clippy::unnecessary_wraps,
        reason = "a socket needs it"
    )]
    pub(crate) fn limit_waits(&self, _: Option<Duration>) -> io::Result<()> {
        Ok(())
    }

    /// Nothing in the library ends a wait of another thread. That thread ends when the other
    /// side closes the pipe, which it does after a goodbye, and also when it dies.
    #[expect(clippy::unused_self, reason = "a socket needs it")]
    pub(crate) fn close(&self) {}

    /// Waits until the other side has read everything.
    pub fn wait_until_read(&self) {
        // It fails when the other side is gone, and then nobody reads any more.
        drop(self.0.flush());
    }
}

impl Read for &Stream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        (&self.0).read(buffer)
    }
}

impl Write for &Stream {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        (&self.0).write(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::time::Instant;

    use wrensmith_project::Build;

    use super::{Address, CONNECT, Folders, Listener, Stream};

    #[test]
    fn the_pipe_is_gone_with_its_listener() -> Result<(), Box<dyn Error>> {
        let around = tempfile::tempdir()?;
        let listener = Listener::open(&Folders::inside(around.path(), Build::Release))?;
        let address = listener.address().clone();
        assert!(Stream::connect(&address).is_ok());
        drop(listener);
        assert!(Stream::connect(&address).is_err());
        Ok(())
    }

    #[test]
    fn a_connection_that_stays_open_lets_nobody_wait_for_ever() -> Result<(), Box<dyn Error>> {
        let around = tempfile::tempdir()?;
        let listener = Listener::open(&Folders::inside(around.path(), Build::Release))?;
        let address = listener.address().clone();
        let engine = Stream::connect(&address)?;
        let app = listener.accept()?;
        drop(listener);
        let start = Instant::now();
        assert!(Stream::connect(&address).is_err());
        assert!(start.elapsed() < CONNECT * 4, "{:?}", start.elapsed());
        drop((engine, app));
        Ok(())
    }

    #[test]
    fn a_pipe_of_another_computer_is_refused() {
        let other = Address(r"\\other\pipe\x".to_owned());
        assert!(Stream::connect(&other).is_err());
    }
}
