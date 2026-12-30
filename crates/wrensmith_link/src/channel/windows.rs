// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io::{self, Read, Write};
use std::time::Duration;

use interprocess::os::windows::named_pipe::pipe_mode::Bytes;
use interprocess::os::windows::named_pipe::{DuplexPipeStream, PipeListener, PipeListenerOptions};
use interprocess::os::windows::security_descriptor::SecurityDescriptor;
use widestring::U16CString;
use wrensmith_project::Folders;

use super::{Address, ROOM_FOR_PICTURES, random_name, rights};

/// A named pipe, which is gone when this is dropped.
#[derive(Debug)]
pub(crate) struct Listener {
    pipe: PipeListener<Bytes, Bytes>,
    address: Address,
}

impl Listener {
    pub(crate) fn open(folders: &Folders) -> io::Result<Self> {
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

    pub(crate) fn address(&self) -> &Address {
        &self.address
    }

    pub(crate) fn accept(&self) -> io::Result<Stream> {
        self.pipe.accept().map(Stream)
    }
}

#[derive(Debug)]
pub(crate) struct Stream(DuplexPipeStream<Bytes>);

impl Stream {
    pub(crate) fn connect(address: &Address) -> io::Result<Self> {
        DuplexPipeStream::connect_by_path(address.here()?).map(Self)
    }

    /// The pipe got its room when it was made.
    #[expect(clippy::unused_self, reason = "a socket needs it")]
    pub(crate) fn make_room(&self, _: usize) {}

    /// Pipes have no time limits. Who waits for one has the limit.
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
    pub(crate) fn wait_until_read(&self) {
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

    use wrensmith_project::Build;

    use super::{Address, Folders, Listener, Stream};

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
    fn a_pipe_of_another_computer_is_refused() {
        let other = Address(r"\\other\pipe\x".to_owned());
        assert!(Stream::connect(&other).is_err());
    }
}
