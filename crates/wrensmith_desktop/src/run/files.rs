// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::path::{Path, PathBuf};

use super::RunId;

/// A log or crash report in the folder of the logs.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct RunFile {
    pub(crate) run: RunId,
    pub(crate) path: PathBuf,
    pub(crate) is_report: bool,
    pub(crate) size: u64,
}

/// Lists our files in the folder, the oldest first. Files of others are left out.
pub(crate) fn files_of_runs(folder: &Path) -> io::Result<Vec<RunFile>> {
    let mut files = Vec::new();
    for entry in folder.read_dir()? {
        let entry = entry?;
        let name = entry.file_name();
        let Some((run, is_report)) = name.to_str().and_then(parse) else {
            continue;
        };
        files.push(RunFile {
            run,
            path: entry.path(),
            is_report,
            // NOTE: our own design; a file that just went away takes no space.
            size: entry.metadata().map_or(0, |found| found.len()),
        });
    }
    files.sort_by(|one, other| one.path.cmp(&other.path));
    Ok(files)
}

/// Returns the name of a log of a run.
pub(crate) fn log_name(run: &RunId, number: u32) -> String {
    format!("{run}.{number:04}.log")
}

/// Returns the name of a crash report of a run.
pub(crate) fn report_name(run: &RunId, number: u32) -> String {
    format!("{run}.crash-{number}.txt")
}

fn parse(name: &str) -> Option<(RunId, bool)> {
    let (run, rest) = name.split_once('.')?;
    let run = RunId::parse(run)?;
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    if rest.strip_suffix(".log").is_some_and(is_number) {
        return Some((run, false));
    }
    let report = rest.strip_prefix("crash-")?.strip_suffix(".txt")?;
    is_number(report).then_some((run, true))
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use super::{RunId, log_name, parse, report_name};

    #[test]
    fn only_our_own_files_are_known() {
        let run = RunId::new(SystemTime::UNIX_EPOCH, 1);
        assert_eq!(parse(&log_name(&run, 1)), Some((run.clone(), false)));
        assert_eq!(parse(&report_name(&run, 2)), Some((run, true)));
        for name in [
            "19700101-000000-000-1.log",
            "19700101-000000-000-1.0001.log.gz",
            "19700101-000000-000-1.crash-1.dmp",
            "notes.txt",
        ] {
            assert_eq!(parse(name), None, "{name}");
        }
    }
}
