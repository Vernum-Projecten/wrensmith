// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::unix::fs::DirBuilderExt as _;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rustix::net::sockopt::{set_socket_recv_buffer_size, set_socket_send_buffer_size};
use wrensmith_project::Folders;

use super::{Address, random_name};

/// The folder that every system has for temporary files, with a short path.
const SHORT_TEMPORARY: &str = "/tmp";

/// A socket in a folder of its own, which is gone when this is dropped.
#[derive(Debug)]
pub struct Listener {
    socket: UnixListener,
    folder: PathBuf,
    address: Address,
}

impl Listener {
    /// Starts to listen.
    ///
    /// The path of a socket has room for about 100 bytes, so a long folder needs another place.
    /// The rights of the folder protect the socket, because macOS cannot set those of a socket
    /// before it can be used.
    ///
    /// # Errors
    ///
    /// Returns what the system answered when no folder takes a socket.
    pub fn open(folders: &Folders) -> io::Result<Self> {
        let places = [
            folders.runtime(),
            Some(folders.temporary()),
            Some(Path::new(SHORT_TEMPORARY)),
        ];
        let mut last = io::Error::from(io::ErrorKind::NotFound);
        for place in places.into_iter().flatten() {
            match Self::open_in(place) {
                Ok(listener) => return Ok(listener),
                Err(error) => last = error,
            }
        }
        Err(last)
    }

    fn open_in(place: &Path) -> io::Result<Self> {
        let folder = place.join(format!("wrensmith-{}", random_name()?));
        let path = folder.join("s");
        let text = path.to_str().ok_or(io::ErrorKind::InvalidFilename)?;
        let address = Address(text.to_owned());
        // This fails when the folder is there, so nobody can have prepared it.
        fs::DirBuilder::new().mode(0o700).create(&folder)?;
        match UnixListener::bind(&path) {
            Ok(socket) => Ok(Self {
                socket,
                folder,
                address,
            }),
            Err(error) => {
                drop(fs::remove_dir(&folder));
                Err(error)
            }
        }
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
        self.socket.accept().map(|(stream, _)| Stream(stream))
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        drop(fs::remove_file(self.folder.join("s")));
        drop(fs::remove_dir(&self.folder));
    }
}

/// A connection that both sides read and write. A shared one works too, so two threads can use it.
#[derive(Debug)]
pub struct Stream(UnixStream);

impl Stream {
    /// Connects to a listener on this computer.
    ///
    /// # Errors
    ///
    /// Returns what the system answered, also for an address that leads elsewhere.
    pub fn connect(address: &Address) -> io::Result<Self> {
        UnixStream::connect(address.here()?).map(Self)
    }

    /// Makes room for this many bytes on their way. The system may give less, which is slower
    /// and nothing else.
    pub(crate) fn make_room(&self, bytes: usize) {
        let _given = set_socket_send_buffer_size(&self.0, bytes);
        let _given = set_socket_recv_buffer_size(&self.0, bytes);
    }

    /// Limits how long one read or write may take.
    pub(crate) fn limit_waits(&self, limit: Option<Duration>) -> io::Result<()> {
        self.0.set_read_timeout(limit)?;
        self.0.set_write_timeout(limit)
    }

    /// Reads what is there, or returns nothing when nothing comes in this time.
    pub(super) fn read_within(
        &self,
        buffer: &mut [u8],
        limit: Duration,
    ) -> io::Result<Option<usize>> {
        self.0.set_read_timeout(Some(limit))?;
        match (&self.0).read(buffer) {
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                Ok(None)
            }
            read => read.map(Some),
        }
    }

    /// Ends the connection, also for a thread that waits in it.
    pub(crate) fn close(&self) {
        // It fails when the other side was first.
        drop(self.0.shutdown(Shutdown::Both));
    }

    /// What was written stays in the socket of the other side, also when this process ends.
    pub fn wait_until_read(&self) {}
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
    use std::os::unix::fs::PermissionsExt as _;

    use wrensmith_project::Build;

    use super::{Folders, Listener, Stream, fs};

    #[test]
    fn only_the_user_can_open_the_folder_of_the_socket() -> Result<(), Box<dyn Error>> {
        let around = tempfile::tempdir()?;
        let listener = Listener::open(&Folders::inside(around.path(), Build::Release))?;
        let rights = fs::metadata(&listener.folder)?.permissions().mode() & 0o777;
        assert_eq!(rights, 0o700);
        let folder = listener.folder.clone();
        drop(listener);
        assert!(!folder.exists());
        Ok(())
    }

    #[test]
    fn a_long_folder_for_temporary_files_is_no_problem() -> Result<(), Box<dyn Error>> {
        let around = tempfile::tempdir()?;
        let long = around.path().join("long".repeat(40));
        fs::create_dir_all(&long)?;
        let listener = Listener::open(&Folders::inside(&long, Build::Release))?;
        assert!(Stream::connect(listener.address()).is_ok());
        assert_eq!(fs::read_dir(&long)?.count(), 0, "nothing stays behind");
        Ok(())
    }
}
