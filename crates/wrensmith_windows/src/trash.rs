// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::os::windows::ffi::OsStrExt as _;
use std::path::Path;

use windows_sys::Win32::UI::Shell::{
    FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING,
    SHFILEOPSTRUCTW, SHFileOperationW,
};

/// Moves a file to the Recycle Bin. Where there is none, Windows asks the person before it deletes the file for good.
///
/// The path is a full one without `\\?\` before it. It can take as long as the person thinks.
///
/// <https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-shfileoperationw>
///
/// # Errors
///
/// Returns an error when the file is still there, also because the person said no.
#[expect(
    unsafe_code,
    reason = "no library that is maintained has a safe function for this call"
)]
pub fn move_to_trash(file: &Path) -> io::Result<()> {
    if !file.is_absolute() || file.as_os_str().encode_wide().any(|sign| sign == 0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    // It reads names until two zeros follow each other.
    let from: Vec<u16> = file.as_os_str().encode_wide().chain([0, 0]).collect();
    let flags =
        FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING | FOF_NOERRORUI | FOF_SILENT;
    let mut operation = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: from.as_ptr(),
        fFlags: u16::try_from(flags).map_err(io::Error::other)?,
        ..SHFILEOPSTRUCTW::default()
    };
    // SAFETY: `operation` lives until the call returns, and so does `from`, which ends in two zeros. Everything else
    // in it is zero, which stands for "nothing".
    let code = unsafe { SHFileOperationW(&raw mut operation) };
    // NOTE: its numbers are not those of `GetLastError`.
    if code != 0 {
        return Err(io::Error::other(format!("Windows answered {code:#x}")));
    }
    if operation.fAnyOperationsAborted != 0 {
        return Err(io::ErrorKind::Interrupted.into());
    }
    Ok(())
}
