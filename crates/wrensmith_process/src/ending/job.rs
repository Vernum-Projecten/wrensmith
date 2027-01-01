// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;
use std::io;
use std::os::windows::io::RawHandle;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use win32job::{ExtendedLimitInfo, Job};
use winsafe::guard::CloseHandleGuard;
use winsafe::{HPROCESS, HPROCESSLIST, SysResult, co};

/// Is the job object that holds a program and everything that it starts.
///
/// The system ends the job when the app is gone, however that happens, because the app has the
/// only handle to it.
/// <https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects>
#[derive(Debug)]
pub(crate) struct Group {
    pub(crate) job: wrensmith_windows::Job,
    /// The first program in the job.
    pub(crate) program: wrensmith_windows::Started,
    /// The program of Windows that asks another one to close its windows.
    pub(crate) taskkill: PathBuf,
}

/// Is the job for a program that something else started, such as the terminal.
#[derive(Debug)]
pub(crate) struct AdoptingJob(Mutex<Option<Job>>);

impl AdoptingJob {
    /// Puts a running process into a new job, with all that it already started.
    ///
    /// `alacritty_terminal` cannot start it stopped, so it runs for a moment before it is in the job.
    /// What it starts afterwards is in the job by itself.
    pub(crate) fn around(process: RawHandle, id: u32) -> io::Result<Self> {
        let mut limits = ExtendedLimitInfo::new();
        limits.limit_kill_on_job_close();
        let job = Job::create_with_limit_info(&limits).map_err(io::Error::other)?;
        job.assign_process(process.expose_provenance().cast_signed())
            .map_err(io::Error::other)?;
        if let Err(error) = adopt_children(&job, id) {
            tracing::warn!(%error, "what a program started in its first moment may stay behind");
        }
        Ok(Self(Mutex::new(Some(job))))
    }

    /// Ends every process in the job. The last handle goes, and the system does the rest.
    pub(crate) fn end(&self) {
        drop(self.0.lock().unwrap_or_else(PoisonError::into_inner).take());
    }
}

/// Puts what a process already started into its job.
///
/// A list of processes is only a picture of one moment. Each one that is found can have started
/// another one just before it came into the job, so this goes on until a list has nothing new.
fn adopt_children(job: &Job, id: u32) -> SysResult<()> {
    let mut family = BTreeMap::from([(id, created(&*open(id)?)?)]);
    loop {
        let mut snapshot = HPROCESSLIST::CreateToolhelp32Snapshot(co::TH32CS::SNAPPROCESS, None)?;
        let mut has_new = false;
        for process in snapshot.iter_processes() {
            let process = process?;
            let id = process.th32ProcessID;
            let Some(parent) = family.get(&process.th32ParentProcessID).copied() else {
                continue;
            };
            if family.contains_key(&id) {
                continue;
            }
            // One that is gone by now needs no job.
            let Ok(child) = open(id) else { continue };
            let Ok(begun) = created(&child) else { continue };
            // An older one had a parent whose number went to this program later.
            if begun < parent {
                continue;
            }
            // Windows refuses one that is in the job already.
            if let Err(error) = job.assign_process(child.ptr().expose_provenance().cast_signed()) {
                tracing::debug!(%error, "a child was not put into the job of its program");
            }
            family.insert(id, begun);
            has_new = true;
        }
        if !has_new {
            return Ok(());
        }
    }
}

fn open(id: u32) -> SysResult<CloseHandleGuard<HPROCESS>> {
    let rights =
        co::PROCESS::SET_QUOTA | co::PROCESS::TERMINATE | co::PROCESS::QUERY_LIMITED_INFORMATION;
    HPROCESS::OpenProcess(rights, false, id)
}

/// Returns when a process began, as a number that only grows.
fn created(process: &HPROCESS) -> SysResult<u64> {
    let (created, ..) = process.GetProcessTimes()?;
    Ok(u64::from(created.dwHighDateTime) << 32 | u64::from(created.dwLowDateTime))
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead as _, BufReader, Read as _};
    use std::os::windows::io::AsRawHandle as _;
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    use super::*;

    /// The child writes into the same pipe, so the pipe only ends with the child.
    #[expect(
        clippy::disallowed_types,
        reason = "a program that is not in a job yet"
    )]
    #[test]
    fn a_child_from_before_the_job_ends_with_it() -> io::Result<()> {
        let mut program = std::process::Command::new("cmd.exe")
            .args(["/d", "/c", "ping -n 120 127.0.0.1"])
            .stdout(Stdio::piped())
            .spawn()?;
        let mut output = BufReader::new(program.stdout.take().ok_or(io::ErrorKind::NotFound)?);
        // The child writes an empty line and says what it does.
        for _ in 0..2 {
            output.read_line(&mut String::new())?;
        }

        let job = AdoptingJob::around(program.as_raw_handle(), program.id())?;
        job.end();
        let begun = Instant::now();
        output.read_to_end(&mut Vec::new())?;
        program.wait()?;
        if begun.elapsed() > Duration::from_secs(30) {
            return Err(io::Error::other("the child went on"));
        }
        Ok(())
    }
}
