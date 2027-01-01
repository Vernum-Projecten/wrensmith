// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;

/// Makes this process, and every program that it starts from now on, hear Ctrl+C again.
///
/// A script can start the app so that it ignores Ctrl+C, for example in a process group of its own.
/// Programs inherit that, and then nobody can stop one with the keyboard. A handler that the process
/// has stays, and programs that run already do not change.
/// <https://learn.microsoft.com/en-us/windows/console/setconsolectrlhandler>
///
/// # Errors
///
/// Returns the error of Windows when it refuses.
#[expect(unsafe_code, reason = "no library has a safe function for this call")]
pub fn hear_control_c() -> std::io::Result<()> {
    // SAFETY: Windows allows no handler here, and then only changes a mark of this process. No pointer
    // is passed, and any thread may call it at any time.
    let worked = unsafe { SetConsoleCtrlHandler(None, 0) };
    if worked == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    /// The tests of `wrensmith_process` show that a program really hears it.
    #[test]
    fn windows_allows_it_again_and_again() {
        for _ in 0..2 {
            super::hear_control_c().expect("Windows allows it");
        }
    }
}
