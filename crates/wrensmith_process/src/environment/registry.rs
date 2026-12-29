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
