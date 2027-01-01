// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::{OsStr, c_void};
use std::io;
use std::os::windows::ffi::OsStrExt as _;
use std::os::windows::io::{AsRawHandle, FromRawHandle as _, OwnedHandle};
use std::os::windows::process::ExitStatusExt as _;
use std::process::ExitStatus;
use std::ptr;

use windows_sys::Win32::Foundation::{
    HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation, WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList,
    EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, INFINITE, InitializeProcThreadAttributeList,
    LPPROC_THREAD_ATTRIBUTE_LIST, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
    PROC_THREAD_ATTRIBUTE_JOB_LIST, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW,
    UpdateProcThreadAttribute, WaitForSingleObject,
};

use crate::Job;
use crate::job::size_of_u32;

/// Is what a program reads from and writes to. It gets these files and no other one.
#[derive(Debug)]
pub struct Files {
    /// Its input.
    pub input: OwnedHandle,
    /// Its output.
    pub output: OwnedHandle,
    /// Where it writes its errors.
    pub errors: OwnedHandle,
}

/// Says what Windows has to start. Nothing is looked for, and nothing is quoted.
#[derive(Debug)]
pub struct Request<'a> {
    /// The full path of the program.
    pub program: &'a OsStr,
    /// The whole command line, which begins with the name of the program.
    pub line: &'a [u16],
    /// Each variable as `name=value` with a zero after it. The order is the one that Windows wants.
    pub environment: &'a [u16],
    /// The full path of the folder where it starts.
    pub folder: &'a OsStr,
}

/// Is a program that was started. While this is here, no other process gets its number.
#[derive(Debug)]
pub struct Started {
    process: OwnedHandle,
    id: u32,
}

impl Started {
    /// Returns the number of the process.
    #[must_use]
    pub fn id(&self) -> u32 {
        self.id
    }

    /// Waits until the program has ended, and says how. What it started can still run then.
    ///
    /// # Errors
    ///
    /// Returns the error of Windows when it does not tell.
    #[expect(
        unsafe_code,
        reason = "`winsafe` does not take a handle of the standard library"
    )]
    pub fn wait(&self) -> io::Result<ExitStatus> {
        let process = self.process.as_raw_handle();
        // SAFETY: the handle is open as long as `self`, and it has the right to be waited for.
        if unsafe { WaitForSingleObject(process, INFINITE) } != WAIT_OBJECT_0 {
            return Err(io::Error::last_os_error());
        }
        let mut code = 0;
        // SAFETY: the handle is the same one, and `code` lives until the call returns.
        if unsafe { GetExitCodeProcess(process, &raw mut code) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(ExitStatus::from_raw(code))
    }
}

/// Starts a program without a window, which is in `job` before it runs at all.
///
/// The usual way is to start it stopped, put it into the job and let it go. An app that ends in between would
/// leave it stopped for good. The standard library can only do this in one step with
/// `spawn_with_attributes`, which is not stable.
/// <https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-updateprocthreadattribute>
///
/// # Errors
///
/// Returns the error of Windows, and [`io::ErrorKind::InvalidInput`] for a text with a zero in it.
#[expect(
    unsafe_code,
    reason = "no library that we trust starts a program in a job"
)]
pub fn start(request: &Request<'_>, files: &Files, job: &Job) -> io::Result<Started> {
    let program = ended_with_zero(request.program.encode_wide())?;
    let mut line = ended_with_zero(request.line.iter().copied())?;
    let folder = ended_with_zero(request.folder.encode_wide())?;
    let environment = ended_block(request.environment);

    let handles = [&files.input, &files.output, &files.errors].map(AsRawHandle::as_raw_handle);
    for handle in handles {
        // SAFETY: `files` has these handles open longer than this function runs. The call only sets a mark.
        if unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) } == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    let jobs = [job.handle()];
    let attributes = Attributes::new(&handles, &jobs)?;

    let mut about = STARTUPINFOEXW::default();
    about.StartupInfo.cb = size_of_u32(&about);
    about.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    [
        about.StartupInfo.hStdInput,
        about.StartupInfo.hStdOutput,
        about.StartupInfo.hStdError,
    ] = handles;
    about.lpAttributeList = attributes.list;
    let mut made = PROCESS_INFORMATION::default();
    // SAFETY: each text ends with a zero, the environment with two, and all of them live until the call returns.
    // The line can be written to, as Windows asks. `about` is the long form, which its size and the flag say, so
    // a pointer to it is one to its first field. Its list and all that this points to live as long.
    let worked = unsafe {
        CreateProcessW(
            program.as_ptr(),
            line.as_mut_ptr(),
            ptr::null(),
            ptr::null(),
            1,
            CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT,
            environment.as_ptr().cast::<c_void>(),
            folder.as_ptr(),
            (&raw const about).cast(),
            &raw mut made,
        )
    };
    if worked == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: Windows just made this handle for this caller, and nobody else has it.
    let process = unsafe { OwnedHandle::from_raw_handle(made.hProcess) };
    // SAFETY: the same is true for the handle of its first thread, which nobody needs.
    drop(unsafe { OwnedHandle::from_raw_handle(made.hThread) });
    Ok(Started {
        process,
        id: made.dwProcessId,
    })
}

/// Is the list with what goes beyond the usual start: the files that it gets and its job.
///
/// The list only points to both, so it cannot live longer than they do.
/// <https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-initializeprocthreadattributelist>
struct Attributes<'a> {
    list: LPPROC_THREAD_ATTRIBUTE_LIST,
    /// The room for the list. Numbers of this size stand where Windows can use them.
    _room: Vec<usize>,
    _points_to: [&'a [HANDLE]; 2],
}

impl<'a> Attributes<'a> {
    #[expect(
        unsafe_code,
        reason = "no library that we trust starts a program in a job"
    )]
    fn new(files: &'a [HANDLE], jobs: &'a [HANDLE]) -> io::Result<Self> {
        const COUNT: u32 = 2;
        let mut size = 0;
        // SAFETY: without a list this only says how much room one needs. It returns an error then, as its page
        // says, so the size tells whether it worked.
        unsafe { InitializeProcThreadAttributeList(ptr::null_mut(), COUNT, 0, &raw mut size) };
        if size == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut room = vec![0_usize; size.div_ceil(size_of::<usize>())];
        let list: LPPROC_THREAD_ATTRIBUTE_LIST = room.as_mut_ptr().cast();
        // SAFETY: the room is as large as Windows asked for, and moving the `Vec` does not move it.
        if unsafe { InitializeProcThreadAttributeList(list, COUNT, 0, &raw mut size) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // From here on `drop` gives the list back.
        let attributes = Self {
            list,
            _room: room,
            _points_to: [files, jobs],
        };
        for (which, handles) in [
            (PROC_THREAD_ATTRIBUTE_HANDLE_LIST, files),
            (PROC_THREAD_ATTRIBUTE_JOB_LIST, jobs),
        ] {
            let which = usize::try_from(which).map_err(io::Error::other)?;
            // SAFETY: the list is ready and has room for two. The handles live as long as `Self`, and the size is
            // the one of all of them. The last two pointers have to be null.
            let worked = unsafe {
                UpdateProcThreadAttribute(
                    attributes.list,
                    0,
                    which,
                    handles.as_ptr().cast(),
                    size_of_val(handles),
                    ptr::null_mut(),
                    ptr::null(),
                )
            };
            if worked == 0 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(attributes)
    }
}

impl Drop for Attributes<'_> {
    #[expect(
        unsafe_code,
        reason = "no library that we trust starts a program in a job"
    )]
    fn drop(&mut self) {
        // SAFETY: `new` made the list ready, and nobody uses it after this.
        unsafe { DeleteProcThreadAttributeList(self.list) };
    }
}

/// Puts a zero after a text, and refuses one that has a zero already.
fn ended_with_zero(text: impl Iterator<Item = u16>) -> io::Result<Vec<u16>> {
    let mut text: Vec<u16> = text.collect();
    if text.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    text.push(0);
    Ok(text)
}

/// Puts a second zero after the variables, where Windows stops reading. Without a variable there are two too.
fn ended_block(variables: &[u16]) -> Vec<u16> {
    let mut block = variables.to_vec();
    if block.last() != Some(&0) {
        block.push(0);
    }
    block.push(0);
    block
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::io::Read as _;
    use std::time::{Duration, Instant};

    use super::*;

    fn nothing(writes: bool) -> OwnedHandle {
        let nothing = File::options().read(!writes).write(writes).open(r"\\.\NUL");
        nothing.expect("the place that keeps nothing").into()
    }

    fn cmd(line: &str, output: OwnedHandle, job: &Job) -> io::Result<Started> {
        let line: Vec<u16> = line.encode_utf16().collect();
        let request = Request {
            program: OsStr::new(r"C:\Windows\System32\cmd.exe"),
            line: &line,
            environment: &"SystemRoot=C:\\Windows\0"
                .encode_utf16()
                .collect::<Vec<_>>(),
            folder: OsStr::new(r"C:\"),
        };
        let files = Files {
            input: nothing(false),
            output,
            errors: nothing(true),
        };
        start(&request, &files, job)
    }

    #[test]
    fn a_program_gets_its_files_its_variables_and_its_folder() {
        let job = Job::new().expect("a job");
        let (mut ours, theirs) = io::pipe().expect("a pipe");
        let line = "cmd /d /c echo %SystemRoot%+%CD%& exit 7";
        let started = cmd(line, theirs.into(), &job).expect("a program");
        assert_eq!(started.wait().expect("an end").code(), Some(7));
        let mut said = String::new();
        ours.read_to_string(&mut said).expect("text");
        assert_eq!(said.trim(), r"C:\Windows+C:\");
    }

    #[test]
    fn a_program_is_in_its_job_and_ends_with_it() {
        let job = Job::new().expect("a job");
        let line = r"cmd /d /c C:\Windows\System32\PING.EXE -n 120 127.0.0.1";
        let started = cmd(line, nothing(true), &job);
        job.end().expect("an end");
        let ended = started.expect("a program").wait();
        assert_eq!(ended.expect("an end").code(), Some(1));
        let begun = Instant::now();
        while !job.is_empty().expect("an answer") {
            assert!(begun.elapsed() < Duration::from_secs(60), "it went on");
            std::thread::yield_now();
        }
    }

    #[test]
    fn a_program_that_is_not_there_and_a_zero_are_errors() {
        let job = Job::new().expect("a job");
        let request = |program| Request {
            program,
            line: &[],
            environment: &[],
            folder: OsStr::new(r"C:\"),
        };
        let files = || Files {
            input: nothing(false),
            output: nothing(true),
            errors: nothing(true),
        };
        let missing = start(&request(OsStr::new(r"C:\no such.exe")), &files(), &job);
        assert_eq!(missing.expect_err("no").kind(), io::ErrorKind::NotFound);
        let zero = start(&request(OsStr::new("a\0b")), &files(), &job);
        assert_eq!(zero.expect_err("no").kind(), io::ErrorKind::InvalidInput);
        assert!(job.is_empty().expect("an answer"));
    }

    #[test]
    fn a_block_ends_with_two_zeros() {
        assert_eq!(ended_block(&[]), [0, 0]);
        assert_eq!(ended_block(&[65, 61, 0]), [65, 61, 0, 0]);
        assert_eq!(ended_block(&[65, 61]), [65, 61, 0, 0]);
    }
}
