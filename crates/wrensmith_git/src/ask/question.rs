// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::sync::mpsc::SyncSender;

use wrensmith_project::Foreign;

/// A question of Git or SSH that waits for the person. Git waits with it.
///
/// Dropping it is the same as [`Question::refuse`]. It can be answered from any thread.
#[must_use = "Git waits for the answer"]
pub struct Question {
    about: About,
    words: Foreign<String>,
    reply: SyncSender<Option<Secret>>,
}

/// What a question is about. Its texts come from Git, SSH or a server, so from somebody else.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum About {
    /// The name for the sign-in at a server.
    UserName {
        /// The server, such as `https://github.com`.
        server: Foreign<String>,
    },
    /// The password or the token for a server. GitHub and GitLab take no password here, only a token.
    Password {
        /// The server, with the name of the person when it is known.
        server: Foreign<String>,
    },
    /// The words that protect an SSH key.
    Passphrase {
        /// The file of the key.
        key: Foreign<String>,
    },
    /// SSH does not know this server yet. Show all of the words, because they have its fingerprint.
    NewServer,
    /// Something to agree to, such as the use of a key.
    Agree,
    /// Something else. The answer counts as a secret.
    Other,
}

/// What the person typed. It reaches no log, and nothing keeps it after the command of Git.
#[derive(Clone, Eq, PartialEq)]
pub struct Secret(pub(super) String);

impl Secret {
    /// Takes what the person typed.
    #[must_use]
    pub const fn typed(text: String) -> Self {
        Self(text)
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

impl Question {
    pub(super) fn new(words: String, about: About, reply: SyncSender<Option<Secret>>) -> Self {
        Self {
            about,
            words: words.into(),
            reply,
        }
    }

    /// Returns what it is about.
    #[must_use]
    pub const fn about(&self) -> &About {
        &self.about
    }

    /// Returns the question in the words of Git or SSH.
    #[must_use]
    pub const fn words(&self) -> &Foreign<String> {
        &self.words
    }

    /// Says whether the answer has to be hidden while the person types it.
    #[must_use]
    pub const fn is_secret(&self) -> bool {
        self.about.is_secret()
    }

    /// Says whether this wants a yes or a no, so [`Question::agree`] or [`Question::refuse`].
    #[must_use]
    pub const fn is_yes_or_no(&self) -> bool {
        matches!(self.about, About::NewServer | About::Agree)
    }

    /// Gives the answer to Git. Nothing happens when Git does not wait any more.
    pub fn answer(self, text: Secret) {
        self.reply(Some(text));
    }

    /// Says yes.
    pub fn agree(self) {
        self.reply(Some(Secret("yes".to_owned())));
    }

    /// Gives no answer, and then the command of Git ends with a failure.
    pub fn refuse(self) {
        self.reply(None);
    }

    fn reply(self, answer: Option<Secret>) {
        // NOTE: our own design; the other side is gone when the command was stopped.
        drop(self.reply.try_send(answer));
    }
}

impl fmt::Debug for Question {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Question")
            .field("about", &self.about)
            .finish_non_exhaustive()
    }
}

/// What SSH says about its question, in the variable `SSH_ASKPASS_PROMPT`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Hint {
    /// It wants an answer.
    Answer,
    /// It wants a yes or a no.
    YesOrNo,
    /// It only tells something, such as to touch a security key.
    Nothing,
}

impl About {
    const fn is_secret(&self) -> bool {
        match self {
            Self::UserName { .. } | Self::NewServer | Self::Agree => false,
            Self::Password { .. } | Self::Passphrase { .. } | Self::Other => true,
        }
    }

    /// Finds out what a question is about.
    ///
    /// The words stand in `credential.c` of Git 2.98, and in `sshconnect.c` and `sshconnect2.c` of
    /// OpenSSH 10.2. Others lead to [`About::Other`], which works as well.
    pub(super) fn read(words: &str, hint: Hint) -> Self {
        let quoted = |start: &str| {
            let rest = words.trim().strip_prefix(start)?;
            let text = rest.trim_end_matches([':', ' ']);
            Some(Foreign::from(text.trim_matches(['\'', '"'])))
        };
        if words.contains("(yes/no") {
            Self::NewServer
        } else if hint == Hint::YesOrNo {
            Self::Agree
        } else if let Some(server) = quoted("Username for ") {
            Self::UserName { server }
        } else if let Some(server) = quoted("Password for ") {
            Self::Password { server }
        } else if let Some(key) = quoted("Enter passphrase for key ") {
            Self::Passphrase { key }
        } else if let Some(key) = quoted("Enter passphrase for ") {
            Self::Passphrase { key }
        } else if let Some((server, _)) = words.split_once("'s password:") {
            Self::Password {
                server: server.trim().into(),
            }
        } else {
            Self::Other
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_questions_of_git_and_ssh_are_known() {
        let server = || "https://example.org".into();
        for (words, about) in [
            (
                "Username for 'https://example.org': ",
                About::UserName { server: server() },
            ),
            (
                "Password for 'https://example.org': ",
                About::Password { server: server() },
            ),
            (
                "Enter passphrase for key '/home/ann/.ssh/id_ed25519': ",
                About::Passphrase {
                    key: "/home/ann/.ssh/id_ed25519".into(),
                },
            ),
            (
                "Enter passphrase for \"/home/ann/key\": ",
                About::Passphrase {
                    key: "/home/ann/key".into(),
                },
            ),
            (
                "git@example.org's password: ",
                About::Password {
                    server: "git@example.org".into(),
                },
            ),
            (
                "The authenticity of host 'example.org (10.0.0.1)' can't be established.\n\
                 ED25519 key fingerprint is SHA256:abc.\n\
                 Are you sure you want to continue connecting (yes/no/[fingerprint])? ",
                About::NewServer,
            ),
            ("Enter PIN for ED25519-SK key: ", About::Other),
            ("", About::Other),
        ] {
            assert_eq!(About::read(words, Hint::Answer), about, "{words}");
        }
        assert_eq!(
            About::read("Allow use of key x?", Hint::YesOrNo),
            About::Agree
        );
    }

    #[test]
    fn a_secret_shows_nowhere() {
        let secret = Secret::typed("hunter2".into());
        assert!(!format!("{secret:?}").contains("hunter2"));
    }
}
