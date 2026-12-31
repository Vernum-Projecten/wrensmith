// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! In each case only one thing is wrong, and the reason says which one. So no other check can hide that one of them
//! is gone.

use std::error::Error;
use std::fs;
use std::io::Cursor;

use minisign::{KeyAlgorithm, KeyPair};

use super::*;

type Tried = Result<(), Box<dyn Error>>;

const RIGHT: &str = "version:0.2.0 file:one";
const FILE: &[u8] = b"the package";

struct Key(KeyPair);

impl Key {
    fn new() -> Result<Self, Box<dyn Error>> {
        let pair = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519)?;
        Ok(Self(pair))
    }

    fn sign(&self, file: &[u8], words: &str) -> Result<String, Box<dyn Error>> {
        let (public, secret) = (&self.0.pk, &self.0.sk);
        let signed = minisign::sign(Some(public), secret, Cursor::new(file), Some(words), None)?;
        Ok(signed.into_string())
    }

    fn keys(&self) -> Keys {
        Keys {
            key: self.0.pk.to_base64(),
            other: None,
        }
    }
}

fn package(file: &[u8], signature: String) -> Result<Package, Box<dyn Error>> {
    Ok(Package {
        url: String::new(),
        size: u64::try_from(file.len())?,
        sha256: Sha256::digest(file)[..].try_into()?,
        signature,
    })
}

/// Goes the whole way with this file, and returns why it is refused.
fn refused(package: &Package, keys: &Keys, file: &[u8]) -> Result<String, Box<dyn Error>> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("one");
    fs::write(&path, file)?;
    let seal = Seal::of(package, &Version::new(0, 2, 0), keys);
    match seal.and_then(|seal| seal.check(fs::File::open(&path).map_err(Problem::of_the_system)?)) {
        Err(Problem::NotTrusted(why)) => Ok(why.to_string()),
        Err(problem) => Err(problem.into()),
        Ok(_) => Ok("nothing is wrong".into()),
    }
}

/// Says an error when it is not so. An assertion cannot stand beside `?`.
fn so(found: &str, wanted: &str) -> Tried {
    if found.contains(wanted) {
        Ok(())
    } else {
        Err(format!("{found:?}, and not {wanted:?}").into())
    }
}

#[test]
fn the_right_file_is_ours() -> Tried {
    let key = Key::new()?;
    let right = package(FILE, key.sign(FILE, RIGHT)?)?;
    so(&refused(&right, &key.keys(), FILE)?, "nothing is wrong")
}

#[test]
fn another_size_is_refused() -> Tried {
    let key = Key::new()?;
    let mut wrong = package(FILE, key.sign(FILE, RIGHT)?)?;
    wrong.size += 1;
    so(
        &refused(&wrong, &key.keys(), FILE)?,
        "has 11 bytes, and not 12",
    )
}

#[test]
fn another_hash_is_refused() -> Tried {
    let key = Key::new()?;
    let mut wrong = package(FILE, key.sign(FILE, RIGHT)?)?;
    wrong.sha256[31] ^= 1;
    so(&refused(&wrong, &key.keys(), FILE)?, "another hash")
}

/// Our signature stands under another package.
#[test]
fn a_signature_for_another_file_is_refused() -> Tried {
    let key = Key::new()?;
    let wrong = package(FILE, key.sign(b"THE PACKAGE", RIGHT)?)?;
    let why = refused(&wrong, &key.keys(), FILE)?;
    so(&why, &minisign_verify::Error::InvalidSignature.to_string())
}

/// The number of the key is the right one, and the words in the signature are not what we signed.
#[test]
fn changed_words_in_the_signature_are_refused() -> Tried {
    let key = Key::new()?;
    let old = key.sign(FILE, "version:0.1.9 file:one")?;
    let wrong = package(FILE, old.replace("version:0.1.9", "version:0.2.0"))?;
    let why = refused(&wrong, &key.keys(), FILE)?;
    so(&why, &minisign_verify::Error::InvalidSignature.to_string())
}

#[test]
fn another_key_is_refused() -> Tried {
    let wrong = package(FILE, Key::new()?.sign(FILE, RIGHT)?)?;
    so(
        &refused(&wrong, &Key::new()?.keys(), FILE)?,
        "none of our keys",
    )
}

#[test]
fn a_signature_names_one_version_and_the_right_one() -> Tried {
    let key = Key::new()?;
    for (words, why) in [
        (
            "version:0.1.9 file:one",
            "for version \"0.1.9\", and not 0.2.0",
        ),
        ("version:0.2.0-1 file:one", "for version \"0.2.0-1\""),
        ("file:one", "does not name one version"),
        (
            "version:0.2.0 version:0.1.9 file:one",
            "does not name one version",
        ),
        (
            "version:0.2.0 version:0.2.0 file:one",
            "does not name one version",
        ),
    ] {
        let wrong = package(FILE, key.sign(FILE, words)?)?;
        so(&refused(&wrong, &key.keys(), FILE)?, why)?;
    }
    Ok(())
}

/// `minisign -S -l` made it with a key that is gone. The signature is right, and of the older kind.
#[test]
fn a_signature_of_the_older_kind_is_refused() -> Tried {
    const KEY: &str = "RWRWz4Y4097KIVJjhKkRWH5oc2D2d0Kr7Kyqu2k3MihDu1+rmZfQOsh2";
    const SIGNATURE: &str = "untrusted comment: a key for one test\n\
        RWRWz4Y4097KIdNq025GPOGzj6zwfOh9aQ//Do8JHrwTtO9yv966h/4InrnNTGq5wGaUTbtbwJIAh/fdfw1nSF0szhco7rKZXAE=\n\
        trusted comment: version:0.2.0 file:one\n\
        Wp2Mz9Zoh1FTxzFCffLLqHBkqF4BqpnrpffJO2LKxX2bNcqm89OgcRk1vRuvBRLYo4+dZPFn3hdQ9RgxvN7+AA==\n";
    let keys = Keys {
        key: KEY.into(),
        other: None,
    };
    let signature = Signature::decode(SIGNATURE)?;
    PublicKey::from_base64(KEY)?.verify(b"one", &signature, true)?;
    let small = check_bytes(b"one", SIGNATURE, &keys);
    so(&format!("{small:?}"), "none of our keys")?;
    let wrong = package(b"one", SIGNATURE.into())?;
    so(&refused(&wrong, &keys, b"one")?, "none of our keys")
}

/// Whoever checked a file goes on with the same one, from its first byte.
#[test]
fn a_file_that_is_right_comes_back_at_its_begin() -> Tried {
    use std::io::Read as _;
    let key = Key::new()?;
    let file = b"a package";
    let package = package(file, key.sign(file, "version:0.2.0 file:package")?)?;
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("one");
    fs::write(&path, file)?;
    let seal = Seal::of(&package, &Version::new(0, 2, 0), &key.keys())?;
    let mut found = Vec::new();
    seal.check(fs::File::open(&path)?)?
        .read_to_end(&mut found)?;
    so(&String::from_utf8(found)?, "a package")
}
