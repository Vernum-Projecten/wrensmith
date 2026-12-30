// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::io;

/// Returns the numbers of all programs on this computer that run and have such a name, also those that
/// the app did not start.
///
/// `is_wanted` gets the name of the program file, without `.exe`. On Linux only its first 15 signs are known.
/// Programs in a virtual machine or on another computer are not among them.
///
/// # Errors
///
/// Returns an error when the system gives no list.
pub fn running_programs(is_wanted: impl Fn(&str) -> bool) -> io::Result<BTreeSet<u32>> {
    let all = all()?;
    if all.is_empty() {
        return Err(io::Error::other("the system gave no list of programs"));
    }
    let wanted = all
        .into_iter()
        .filter(|(_, name)| is_wanted(name.strip_suffix(".exe").unwrap_or(name)));
    Ok(wanted.map(|(id, _)| id).collect())
}

/// <https://man7.org/linux/man-pages/man5/proc_pid_comm.5.html>
#[cfg(target_os = "linux")]
fn all() -> io::Result<Vec<(u32, String)>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir("/proc")? {
        let entry = entry?;
        let id = entry.file_name().to_str().and_then(|id| id.parse().ok());
        // NOTE: a program can end between the list and this read, and then it does not run.
        if let Some(id) = id
            && let Ok(name) = std::fs::read(entry.path().join("comm"))
        {
            found.push((id, String::from_utf8_lossy(&name).trim_end().to_owned()));
        }
    }
    Ok(found)
}

#[cfg(not(target_os = "linux"))]
fn all() -> io::Result<Vec<(u32, String)>> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let mut system = System::new().map_err(io::Error::other)?;
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let found = system.processes().values().map(|process| {
        let name = process.name().to_string_lossy().into_owned();
        (process.pid().as_u32(), name)
    });
    Ok(found.collect())
}

#[cfg(test)]
#[expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]
mod tests {
    use super::*;

    #[test]
    fn this_program_runs_and_another_one_does_not() -> io::Result<()> {
        let own = std::env::current_exe()?;
        let own = own.file_stem().unwrap_or_default().to_string_lossy();
        let short: String = own.chars().take(15).collect();
        let found = running_programs(|name| own.starts_with(name) && name.starts_with(&short))?;
        assert!(found.contains(&std::process::id()), "{own}");
        assert_eq!(running_programs(|name| name == "no such program")?.len(), 0);
        Ok(())
    }
}
