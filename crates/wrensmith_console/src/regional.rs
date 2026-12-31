// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::ptr;

use windows_sys::Win32::Globalization::{
    GetLocaleInfoEx, LOCALE_ICALENDARTYPE, LOCALE_SNAME, LOCALE_SSHORTTIME,
};

/// The longest answer has 85 characters with its end.
/// <https://learn.microsoft.com/en-us/windows/win32/intl/locale-name-constants>
const ROOM: usize = 128;

/// Names one part of the regional format, which the person chooses in the settings of Windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Regional {
    /// Its name, such as `en-NL`.
    Name,
    /// The pattern of a short time, such as `HH:mm`.
    ShortTime,
    /// The number of the calendar, such as `1`.
    /// <https://learn.microsoft.com/en-us/windows/win32/intl/calendar-identifiers>
    Calendar,
}

/// Asks Windows for a part of the regional format, with what the person changed in it.
///
/// <https://learn.microsoft.com/en-us/windows/win32/api/winnls/nf-winnls-getlocaleinfoex>
///
/// # Errors
///
/// Returns the error of Windows, or one for an answer that is no text.
#[expect(unsafe_code, reason = "no library has a safe function for this call")]
pub fn regional(part: Regional) -> io::Result<String> {
    let asked = match part {
        Regional::Name => LOCALE_SNAME,
        Regional::ShortTime => LOCALE_SSHORTTIME,
        Regional::Calendar => LOCALE_ICALENDARTYPE,
    };
    let mut answer = [0_u16; ROOM];
    let room = i32::try_from(ROOM).map_err(io::Error::other)?;
    // SAFETY: A null name stands for the person who runs the app. `answer` has room for `room`
    // characters, Windows writes no more than that, and it keeps no pointer.
    let length = unsafe { GetLocaleInfoEx(ptr::null(), asked, answer.as_mut_ptr(), room) };
    if length == 0 {
        return Err(io::Error::last_os_error());
    }
    let text = answer.split(|sign| *sign == 0).next().unwrap_or_default();
    String::from_utf16(text).map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_answers_each_question() {
        let name = regional(Regional::Name).expect("a name");
        assert!(!name.is_empty() && name.is_ascii(), "{name}");
        let time = regional(Regional::ShortTime).expect("a pattern");
        assert!(time.contains(['H', 'h']), "{time}");
        let calendar = regional(Regional::Calendar).expect("a number");
        assert!(
            calendar.parse::<u32>().is_ok_and(|number| number > 0),
            "{calendar}"
        );
    }
}
