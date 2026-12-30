// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::os::windows::io::RawHandle;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use process_wrap::std::JobObjectHandle;
use win32job::{ExtendedLimitInfo, Job};

/// Is the job object that holds a program and everything that it starts.
///
/// The system ends the job when the app is gone, however that happens, because the app has the
/// only handle to it.
/// <https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects>
#[derive(Debug)]
pub(crate) struct Group {
    pub(crate) job: JobObjectHandle,
    /// The program of Windows that asks another one to close its windows.
    pub(crate) taskkill: PathBuf,
}

/// Is the job for a program that something else started, such as the terminal.
#[derive(Debug)]
pub(crate) struct AdoptingJob(Mutex<Option<Job>>);

impl AdoptingJob {
    /// Puts a running process into a new job.
    pub(crate) fn around(process: RawHandle) -> io::Result<Self> {
        let mut limits = ExtendedLimitInfo::new();
        limits.limit_kill_on_job_close();
        let job = Job::create_with_limit_info(&limits).map_err(io::Error::other)?;
        job.assign_process(process.expose_provenance().cast_signed())
            .map_err(io::Error::other)?;
        Ok(Self(Mutex::new(Some(job))))
    }

    /// Ends every process in the job. The last handle goes, and the system does the rest.
    pub(crate) fn end(&self) {
        drop(self.0.lock().unwrap_or_else(PoisonError::into_inner).take());
    }
}
