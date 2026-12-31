// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Checks whether a file is from us.
//!
//! A signature is one of minisign: <https://jedisct1.github.io/minisign/>. The older kind, which signs the file
//! itself in place of its hash, does not count.

use std::fs::File;
use std::io::{self, Read as _};
#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt as _;
use std::path::Path;

use minisign_verify::{PublicKey, Signature};
use semver::Version;
use sha2::{Digest as _, Sha256};

use crate::versions::Package;
use crate::{Keys, Problem};

/// The words before the version in the signature of a package.
const VERSION: &str = "version:";

/// Lets others read a file, and neither write to it nor remove it:
/// <https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew>
#[cfg(windows)]
const FILE_SHARE_READ: u32 = 1;

/// Says what a package has to be, before anybody downloads it.
#[derive(Clone)]
pub(crate) struct Seal {
    size: u64,
    sha256: [u8; 32],
    signature: Signature,
    key: PublicKey,
}

fn not_ours(why: impl Into<crate::Cause>) -> Problem {
    Problem::NotTrusted(why.into())
}

/// Returns the one of our keys that made this signature, by the number that both have.
fn key_of(signature: &Signature, keys: &Keys) -> Result<PublicKey, Problem> {
    for key in keys.all() {
        let key = PublicKey::from_base64(key).map_err(not_ours)?;
        if key.verify_stream(signature).is_ok() {
            return Ok(key);
        }
    }
    Err(not_ours("none of our keys made the signature"))
}

/// Checks a file that is in memory.
pub(crate) fn check_bytes(file: &[u8], signature: &str, keys: &Keys) -> Result<(), Problem> {
    let signature = Signature::decode(signature).map_err(not_ours)?;
    key_of(&signature, keys)?
        .verify(file, &signature, false)
        .map_err(not_ours)
}

impl Seal {
    /// Reads the signature of a package, which has to name this version.
    ///
    /// Nobody can trust those words yet. [`Seal::check`] looks at them too, and here they save a download.
    pub(crate) fn of(package: &Package, version: &Version, keys: &Keys) -> Result<Self, Problem> {
        let signature = Signature::decode(&package.signature).map_err(not_ours)?;
        let mut versions = signature
            .trusted_comment()
            .split_whitespace()
            .filter_map(|word| word.strip_prefix(VERSION));
        let (Some(signed), None) = (versions.next(), versions.next()) else {
            return Err(not_ours("the signature does not name one version"));
        };
        if signed != version.to_string() {
            return Err(not_ours(format!(
                "the signature is for version {signed:?}, and not {version}"
            )));
        }
        Ok(Self {
            size: package.size,
            sha256: package.sha256,
            key: key_of(&signature, keys)?,
            signature,
        })
    }

    /// Checks each byte of a file, and the words in the signature. It returns the open file.
    ///
    /// On Windows nobody can write to the file or remove it until that one is closed.
    pub(crate) fn check(&self, file: &Path) -> Result<File, Problem> {
        let mut options = File::options();
        options.read(true);
        #[cfg(windows)]
        options.share_mode(FILE_SHARE_READ);
        let mut file = options.open(file).map_err(Problem::of_the_system)?;
        let size = file.metadata().map_err(Problem::of_the_system)?.len();
        if size != self.size {
            return Err(not_ours(format!(
                "the package has {size} bytes, and not {}",
                self.size
            )));
        }
        let mut signed = self.key.verify_stream(&self.signature).map_err(not_ours)?;
        let mut hash = Sha256::new();
        let mut piece = vec![0; 64 * 1024];
        loop {
            let length = match file.read(&mut piece) {
                Ok(0) => break,
                Ok(length) => length,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(Problem::of_the_system(error)),
            };
            let read = piece.get(..length).unwrap_or_default();
            hash.update(read);
            signed.update(read);
        }
        if hash.finalize()[..] != self.sha256 {
            return Err(not_ours("the package has another hash"));
        }
        signed.finalize().map_err(not_ours)?;
        Ok(file)
    }
}

/// The parts of a signature have no text of their own.
impl std::fmt::Debug for Seal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Seal")
            .field("size", &self.size)
            .field("signed", &self.signature.trusted_comment())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests;
