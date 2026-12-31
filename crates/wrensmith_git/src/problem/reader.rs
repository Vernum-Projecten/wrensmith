// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::Problem;
use crate::run::Done;

/// Parts of what Git, curl, SSH and Git LFS say in English, with what they mean. The first one that
/// fits counts.
///
/// None of them is promised, so a new text only leads to [`Problem::Other`]. They come from the source
/// of Git 2.98, curl 8.17 and OpenSSH 10.2.
const KNOWN: [(&str, Means); 59] = [
    ("no space left on device", Means::DiskFull),
    ("not enough space on the disk", Means::DiskFull),
    ("disk quota exceeded", Means::DiskFull),
    ("please tell me who you are", Means::NoIdentity),
    ("empty ident name", Means::NoIdentity),
    ("auto-detection is disabled", Means::NoIdentity),
    ("gpg failed to sign", Means::Signing),
    ("failed to sign the data", Means::Signing),
    ("signing failed", Means::Signing),
    ("gpg.ssh.defaultkeycommand", Means::Signing),
    ("exceeds github's file size limit", Means::FileTooLarge),
    ("this exceeds the maximum file size", Means::FileTooLarge),
    ("requested url returned error: 413", Means::FileTooLarge),
    ("git-lfs: command not found", Means::Lfs),
    ("git-lfs: not found", Means::Lfs),
    ("git-lfs filter-process", Means::Lfs),
    ("git: 'lfs' is not a git command", Means::Lfs),
    ("filter lfs failed", Means::Lfs),
    ("filter 'lfs' failed", Means::Lfs),
    ("external filter", Means::Filter),
    ("smudge filter", Means::Filter),
    ("clean filter", Means::Filter),
    ("host key verification failed", Means::ServerKey),
    ("host identification has changed", Means::ServerKey),
    ("ssl certificate problem", Means::Certificate),
    ("certificate verification failed", Means::Certificate),
    ("peer certificate", Means::Certificate),
    ("certificate chain", Means::Certificate),
    (
        "no alternative certificate subject name",
        Means::Certificate,
    ),
    ("could not resolve host", Means::Unreachable),
    ("name or service not known", Means::Unreachable),
    ("failed to connect to", Means::Unreachable),
    ("couldn't connect to server", Means::Unreachable),
    ("connection refused", Means::Unreachable),
    ("network is unreachable", Means::Unreachable),
    ("no route to host", Means::Unreachable),
    ("operation timed out", Means::Unreachable),
    ("connection timed out", Means::Unreachable),
    ("unable to connect to", Means::Unreachable),
    ("authentication failed", Means::SignIn),
    ("could not read username", Means::SignIn),
    ("could not read password", Means::SignIn),
    ("permission denied (", Means::SignIn),
    ("access denied", Means::SignIn),
    ("requested url returned error: 401", Means::SignIn),
    ("requested url returned error: 403", Means::SignIn),
    ("repository not found", Means::NotThere),
    ("' not found", Means::NotThere),
    ("does not appear to be a git repository", Means::NotThere),
    (
        "could not be found or you don't have permission",
        Means::NotThere,
    ),
    ("does not exist", Means::NotThere),
    ("rpc failed", Means::ConnectionBroke),
    ("early eof", Means::ConnectionBroke),
    ("unexpected disconnect", Means::ConnectionBroke),
    ("remote end hung up", Means::ConnectionBroke),
    ("connection reset", Means::ConnectionBroke),
    // What comes behind it depends on whether Git knows who holds the lock.
    (".lock': file exists", Means::Locked),
    ("config: file exists", Means::Locked),
    ("todo': file exists", Means::Locked),
];

#[derive(Clone, Copy)]
enum Means {
    DiskFull,
    NoIdentity,
    Signing,
    FileTooLarge,
    Lfs,
    Filter,
    ServerKey,
    Certificate,
    Unreachable,
    SignIn,
    NotThere,
    ConnectionBroke,
    Locked,
}

/// Finds the problem of a command that ended with a failure.
pub(super) fn read(done: &Done) -> Problem {
    if done.is_cut {
        return Problem::TooMuch;
    }
    if done.was_refused {
        return Problem::NotAnswered;
    }
    // A hook says what it wants, and its words could look like a problem of Git.
    if let Some(hook) = &done.failed_hook {
        return Problem::Hook(hook.as_str().into());
    }
    from_words(done.words.raw())
}

fn from_words(words: &str) -> Problem {
    let words = words.to_lowercase();
    if words.contains("transport '") && words.contains("' not allowed") {
        return Problem::Address(crate::names::AddressProblem::NamesAProgram);
    }
    // Another program moved it while this command worked, and Git changed nothing. Git 2.34 says this also of
    // the branch of a rebase that was killed at its very end. There, looking again does not help.
    let is_theirs = ["head'", "refs/remotes/"]
        .iter()
        .any(|of| words.contains(&format!("cannot lock ref '{of}")));
    if is_theirs && (words.contains(" but expected ") || words.contains("reference already exists"))
    {
        return Problem::ChangedMeanwhile(Vec::new());
    }
    let found = KNOWN.iter().find(|(text, _)| words.contains(text));
    match found.map(|(_, means)| means) {
        Some(Means::DiskFull) => Problem::DiskFull,
        Some(Means::NoIdentity) => Problem::NoIdentity,
        Some(Means::Signing) => Problem::Signing,
        Some(Means::FileTooLarge) => Problem::FileTooLarge,
        Some(Means::Lfs) => Problem::Filter { is_lfs: true },
        Some(Means::Filter) => Problem::Filter { is_lfs: false },
        Some(Means::ServerKey) => Problem::ServerKey,
        Some(Means::Certificate) => Problem::Certificate,
        Some(Means::Unreachable) => Problem::Unreachable,
        Some(Means::SignIn) => Problem::SignIn,
        Some(Means::NotThere) => Problem::NotThere,
        Some(Means::ConnectionBroke) => Problem::ConnectionBroke,
        Some(Means::Locked) => Problem::Locked,
        None => Problem::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_git_says_has_a_type() {
        let known = |words: &str| format!("{:?}", from_words(words));
        for (words, problem) in [
            (
                "fatal: unable to access 'https://a.b/': Could not resolve host: a.b",
                "Unreachable",
            ),
            (
                "ssh: connect to host a.b port 22: Connection refused\nfatal: Could not read from \
                 remote repository.\n\nPlease make sure you have the correct access rights\nand the \
                 repository exists.",
                "Unreachable",
            ),
            ("fatal: Authentication failed for 'https://a.b/'", "SignIn"),
            (
                "fatal: cannot lock ref 'HEAD': is at acb2cc089ff6 but expected 9c67e29133ea.",
                "ChangedMeanwhile([])",
            ),
            (
                "error: update_ref failed for ref 'refs/heads/other': cannot lock ref 'refs/heads/other': is \
                 at 1462a70e3f06 but expected 09cbc58eb312",
                "Other",
            ),
            (
                "fatal: cannot lock ref 'HEAD': reference already exists",
                "ChangedMeanwhile([])",
            ),
            (
                "git@github.com: Permission denied (publickey).\nfatal: Could not read from remote \
                 repository.",
                "SignIn",
            ),
            (
                "remote: Repository not found.\nfatal: repository 'https://github.com/a/b/' not found",
                "NotThere",
            ),
            (
                "ERROR: Repository not found.\nfatal: Could not read from remote repository.",
                "NotThere",
            ),
            ("Host key verification failed.", "ServerKey"),
            (
                "error: RPC failed; curl 18 transfer closed with outstanding read data remaining\n\
                 fatal: early EOF",
                "ConnectionBroke",
            ),
            (
                "fatal: Unable to create '/a/.git/index.lock': File exists.\n\nAnother git process \
                 seems to be running in this repository",
                "Locked",
            ),
            (
                "fatal: Unable to create '/a/.git/index.lock': File exists.\n\nLock was held by process \
                 7, which is no longer running; the lock file appears to be stale",
                "Locked",
            ),
            (
                "error: could not lock config file .git/config: File exists",
                "Locked",
            ),
            (
                "error: could not lock config file .git/config: Permission denied",
                "Other",
            ),
            (
                "remote: error: File big.glb is 120.00 MB; this exceeds GitHub's file size limit of \
                 100.00 MB",
                "FileTooLarge",
            ),
            (
                "git-lfs filter-process: git-lfs: command not found\nfatal: the remote end hung up \
                 unexpectedly",
                "Filter { is_lfs: true }",
            ),
            (
                "fatal: transport 'ext' not allowed",
                "Address(NamesAProgram)",
            ),
            ("error: gpg failed to sign the data", "Signing"),
            ("something new", "Other"),
        ] {
            assert_eq!(known(words), problem, "{words}");
        }
    }
}
