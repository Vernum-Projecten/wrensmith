// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

#[cfg(target_os = "linux")]
use std::{fs, io};

use super::table::{Mark, Row};

/// Reads every process that `/proc` shows.
///
/// <https://man7.org/linux/man-pages/man5/proc_pid_stat.5.html>
#[cfg(target_os = "linux")]
pub(crate) fn all() -> io::Result<Vec<Row>> {
    let mut rows = Vec::new();
    for entry in fs::read_dir("/proc")? {
        let name = entry?.file_name();
        if let Some(id) = name.to_str().and_then(|name| name.parse().ok()) {
            rows.extend(one(id));
        }
    }
    Ok(rows)
}

/// Reads one process, or `None` when it is gone.
#[cfg(target_os = "linux")]
pub(crate) fn one(id: u32) -> Option<Row> {
    // NOTE: a process can end between the list and this read, which is the normal way to be
    // gone. The name in the file does not have to be text, so it is read as bytes.
    let line = fs::read(format!("/proc/{id}/stat")).ok()?;
    row(&String::from_utf8_lossy(&line))
}

/// Returns a text that is another one after every start of the computer, or `None` when it
/// cannot be read.
#[cfg(target_os = "linux")]
pub(crate) fn boot() -> Option<String> {
    // NOTE: without it no process of an earlier run is recognized, and the caller reports that.
    fs::read_to_string("/proc/sys/kernel/random/boot_id")
        .ok()
        .map(|id| id.trim().to_owned())
}

/// Reads the line of one process. The name stands between brackets and can hold brackets.
fn row(line: &str) -> Option<Row> {
    let id = line.split_once(' ')?.0.parse().ok()?;
    let fields: Vec<&str> = line.rsplit_once(')')?.1.split_ascii_whitespace().collect();
    // The third field of the manual page is the first one here.
    let field = |number: usize| fields.get(number.checked_sub(3)?).copied();
    if matches!(field(3)?, "Z" | "X" | "x") {
        return None;
    }
    Some(Row {
        mark: Mark {
            id,
            started: field(22)?.parse().ok()?,
        },
        parent: field(4)?.parse().ok()?,
        session: field(6)?.parse().ok()?,
    })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const REST: &str = "4 5 6 0 -1 4194560 1 0 0 0 0 0 0 0 20 0 1 0 98765 1000 10 184 1 1";

    #[test]
    fn a_line_of_proc_is_read() {
        let expected = Some(Row {
            mark: Mark {
                id: 42,
                started: 98765,
            },
            parent: 4,
            session: 6,
        });
        assert_eq!(row(&format!("42 (cargo) S {REST}")), expected);
        assert_eq!(row(&format!("42 (a) Z 1 (b) R {REST}")), expected);
    }

    #[test]
    fn a_process_that_ended_is_not_there() {
        assert_eq!(row(&format!("42 (cargo) Z {REST}")), None);
        assert_eq!(row(""), None);
    }

    proptest! {
        #[test]
        fn any_line_can_be_read(line in ".{0,80}") {
            let _answer = row(&line);
        }
    }
}
