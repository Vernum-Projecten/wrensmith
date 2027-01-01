// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::ptr;

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::JobObjects::{
    CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicAccountingInformation,
    JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
    TerminateJobObject,
};

/// Is a group of programs that Windows ends when this process is gone, however that happens.
///
/// What a program in it starts is in it too. This value has the only handle to the job, and no program
/// inherits it.
/// <https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects>
#[derive(Debug)]
pub struct Job(OwnedHandle);

impl Job {
    /// Makes a job without a program in it.
    ///
    /// # Errors
    ///
    /// Returns the error of Windows when it refuses.
    #[expect(
        unsafe_code,
        reason = "`win32job` cannot end a job and does not lend its handle"
    )]
    pub fn new() -> io::Result<Self> {
        // SAFETY: both pointers may be null: the job then has no name, and nobody inherits its handle.
        let handle = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: Windows just made this handle, and nobody else has it.
        let job = Self(unsafe { OwnedHandle::from_raw_handle(handle) });
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: the kind of question belongs to this struct, which is read during the call only. The size
        // is its own.
        let worked = unsafe {
            SetInformationJobObject(
                job.handle(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_u32(&limits),
            )
        };
        if worked == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(job)
    }

    /// Says whether every program in the job is gone.
    ///
    /// # Errors
    ///
    /// Returns the error of Windows when it does not tell.
    #[expect(
        unsafe_code,
        reason = "`win32job` cannot end a job and does not lend its handle"
    )]
    pub fn is_empty(&self) -> io::Result<bool> {
        let mut told = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        // SAFETY: the kind of question belongs to this struct, which lives until the call returns. The size is
        // its own, and the last pointer may be null.
        let worked = unsafe {
            QueryInformationJobObject(
                self.handle(),
                JobObjectBasicAccountingInformation,
                (&raw mut told).cast(),
                size_of_u32(&told),
                ptr::null_mut(),
            )
        };
        if worked == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(told.ActiveProcesses == 0)
    }

    /// Ends every program in the job. Each one ends with the number 1.
    ///
    /// # Errors
    ///
    /// Returns the error of Windows when it refuses.
    #[expect(unsafe_code, reason = "no library has a safe function for this call")]
    pub fn end(&self) -> io::Result<()> {
        // SAFETY: the handle is one of a job, and it is open as long as `self`.
        let worked = unsafe { TerminateJobObject(self.handle(), 1) };
        if worked == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub(crate) fn handle(&self) -> HANDLE {
        self.0.as_raw_handle()
    }
}

/// Returns the size of a value in the way that Windows wants it. A wrong size is refused by Windows.
pub(crate) fn size_of_u32<T>(value: &T) -> u32 {
    u32::try_from(size_of_val(value)).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_without_a_program_is_empty_and_can_be_ended() {
        let job = Job::new().expect("a job");
        assert!(job.is_empty().expect("an answer"));
        job.end().expect("an end");
        assert!(job.is_empty().expect("an answer"));
    }
}
