// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::cell::Cell;
use std::io;
use std::os::windows::ffi::OsStrExt as _;
use std::path::Path;
use std::rc::Rc;

#[expect(
    unsafe_code,
    clippy::inline_always,
    clippy::ref_as_ptr,
    reason = "the macro of Microsoft for an object that Windows calls back writes it so"
)]
mod sink;

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::UI::Shell::{
    FOF_NO_UI, FOFX_ADDUNDORECORD, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FileOperation,
    IFileOperation, IFileOperationProgressSink, IShellItem, SHCreateItemFromParsingName,
};
use windows::core::{HSTRING, Result};

use sink::{OnlyToTheTrash, Seen};

/// Where a file went.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Went {
    /// It is in the Recycle Bin.
    ToTheTrash,
    /// Windows said before that it goes to the Recycle Bin, and deleted it all the same.
    ForGood,
}

/// Moves a file to the Recycle Bin. Where there is none, the file stays and this returns an error. Windows asks the
/// person nothing.
///
/// The path is a full one without `\\\\?\\` before it. Call it on a thread that waits for nothing else.
///
/// <https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nn-shobjidl_core-ifileoperation>
///
/// # Errors
///
/// Returns an error when Windows did not do it.
#[expect(
    unsafe_code,
    reason = "no library that is maintained has a safe function for this"
)]
pub fn move_to_trash(file: &Path) -> io::Result<Went> {
    if !file.is_absolute() || file.as_os_str().encode_wide().any(|sign| sign == 0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let seen = Rc::new(Cell::new(Seen::Nothing));
    // It goes last, after everything that Windows made here.
    let _com = Com::begin()?;
    let sink: IFileOperationProgressSink = OnlyToTheTrash::new(Rc::clone(&seen)).into();
    let name = HSTRING::from(file.as_os_str());
    // SAFETY: COM is ready on this thread until `_com` goes, and the object stays on it.
    let operation: IFileOperation =
        unsafe { CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER) }?;
    let flags = FOF_NO_UI | FOFX_EARLYFAILURE | FOFX_ADDUNDORECORD | FOFX_RECYCLEONDELETE;
    // SAFETY: it takes a number.
    unsafe { operation.SetOperationFlags(flags) }?;
    // SAFETY: `name` ends in a zero and lives longer than the call.
    let item: IShellItem = unsafe { SHCreateItemFromParsingName(&name, None) }?;
    // SAFETY: Windows counts who holds both objects.
    unsafe { operation.DeleteItem(&item, &sink) }?;
    // SAFETY: it takes nothing, and calls `sink` on this thread.
    let done = unsafe { operation.PerformOperations() };
    match seen.get() {
        Seen::Nothing => {}
        Seen::NoTrash => {
            return Err(io::Error::other("there is no Recycle Bin for this file"));
        }
        Seen::GoneForGood => return Ok(Went::ForGood),
    }
    done?;
    // SAFETY: it takes nothing.
    if unsafe { operation.GetAnyOperationsAborted() }?.as_bool() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    Ok(Went::ToTheTrash)
}

/// Holds COM ready on this thread.
struct Com;

impl Com {
    #[expect(unsafe_code, reason = "see `move_to_trash`")]
    fn begin() -> Result<Self> {
        // SAFETY: it takes no pointer, and each success has its end in `drop`.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok()?;
        Ok(Self)
    }
}

impl Drop for Com {
    #[expect(unsafe_code, reason = "see `move_to_trash`")]
    fn drop(&mut self) {
        // SAFETY: it stands for one success of `CoInitializeEx` on this thread, and everything made since then is gone.
        unsafe { CoUninitialize() };
    }
}
