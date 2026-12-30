// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use wrensmith_project::Foreign;

use crate::problem::{GitError, Problem};
use crate::repository::Repository;
use crate::run::{Order, Watch};

/// Who makes the commits here, from the settings of Git and its variables.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Person {
    /// The name.
    pub name: Foreign<String>,
    /// The address for e-mail. Everybody who gets the project can see it.
    pub address: Foreign<String>,
}

impl Repository {
    /// Says who would make a commit now.
    ///
    /// Git can make up an address from the name of the computer. The app never lets it do that, because
    /// the commit would belong to nobody.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::NoIdentity`] when the name or the address is missing.
    pub fn person(&self, watch: &Watch<'_>) -> Result<Person, GitError> {
        // Git also needs somebody who puts the commit in, and that can be missing alone.
        self.line(Order::look(&["var", "GIT_COMMITTER_IDENT"]), watch)?;
        let line = self.line(Order::look(&["var", "GIT_AUTHOR_IDENT"]), watch)?;
        let person = line.rsplit_once('>').and_then(|(person, _when)| {
            let (name, address) = person.rsplit_once('<')?;
            Some(Person {
                name: name.trim().into(),
                address: address.into(),
            })
        });
        Ok(person.ok_or(Problem::StrangeAnswer)?)
    }
}
