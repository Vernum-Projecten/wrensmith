// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use windows_registry::{CURRENT_USER, Key, LOCAL_MACHINE, Type};

use super::present::Stored;

// https://learn.microsoft.com/en-us/windows/win32/procthread/environment-variables
const COMPUTER: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment";
const USER: &str = "Environment";

/// Reads the variables of the computer and of the user as they are now.
///
/// # Errors
///
/// Returns the error of Windows when one of the two cannot be read.
pub(super) fn read() -> std::io::Result<(Vec<Stored>, Vec<Stored>)> {
    Ok((list(LOCAL_MACHINE, COMPUTER)?, list(CURRENT_USER, USER)?))
}

fn list(root: &Key, path: &str) -> std::io::Result<Vec<Stored>> {
    let key = root.open(path)?;
    let mut found = Vec::new();
    for (name, value) in key.values()? {
        let expands = match value.ty() {
            Type::String => false,
            Type::ExpandString => true,
            _ => continue,
        };
        found.push(Stored {
            name,
            value: String::try_from(value)?,
            expands,
        });
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Is a key of this test alone, which is gone after it.
    struct OwnKey(String);

    impl Drop for OwnKey {
        fn drop(&mut self) {
            drop(CURRENT_USER.remove_tree(&self.0));
        }
    }

    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "a test uses `?` for its setup and an assertion for its answer"
    )]
    fn texts_are_read_and_other_values_are_left_out() -> std::io::Result<()> {
        let own = OwnKey(format!(r"Software\Wrensmith test {}", std::process::id()));
        let key = CURRENT_USER.create(&own.0)?;
        key.set_string("PLAIN", "100%")?;
        key.set_expand_string("Path", r"%USERPROFILE%\bin")?;
        key.set_string("EMPTY", "")?;
        key.set_u32("NUMBER", 7)?;
        let mut found: Vec<_> = list(CURRENT_USER, &own.0)?
            .into_iter()
            .map(|stored| (stored.name, stored.value, stored.expands))
            .collect();
        found.sort();
        let expected = [
            ("EMPTY", "", false),
            ("PLAIN", "100%", false),
            ("Path", r"%USERPROFILE%\bin", true),
        ]
        .map(|(name, value, expands)| (name.to_owned(), value.to_owned(), expands));
        assert_eq!(found, expected);
        Ok(())
    }

    #[test]
    fn a_key_that_does_not_exist_is_an_error() {
        assert!(list(CURRENT_USER, r"Software\Wrensmith never makes this").is_err());
    }
}
