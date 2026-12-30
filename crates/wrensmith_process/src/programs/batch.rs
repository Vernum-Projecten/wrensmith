// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsString;
use std::path::Path;

use super::StartError;

/// Refuses what a batch file cannot get in a safe way.
///
/// `cmd.exe` reads the arguments again, and a `&` could start another program
/// (CVE-2024-24576). The standard library quotes them when it starts a batch file, and refuses
/// a new line. It does not quote a percent sign in the path of the file itself.
/// <https://doc.rust-lang.org/std/process/index.html#batch-file-special-handling>
pub(super) fn check(file: &Path, arguments: &[OsString]) -> Result<(), StartError> {
    let has = |text: &[u8], signs: &[u8]| text.iter().any(|byte| signs.contains(byte));
    let bad_path = has(file.as_os_str().as_encoded_bytes(), b"%\"\r\n\0");
    let bad_argument = arguments
        .iter()
        .any(|argument| has(argument.as_encoded_bytes(), b"\r\n\0"));
    if bad_path || bad_argument {
        return Err(StartError::Batch(file.into()));
    }
    Ok(())
}

/// Writes the command that `cmd.exe` gets after `/c`, for the terminal.
///
/// The terminal starts programs without the standard library, so nothing quotes for it. Every
/// argument stands between quotes, where only a quote and a percent sign mean something to
/// `cmd.exe`. Those two are refused.
/// <https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/cmd>
#[cfg(any(windows, test))]
pub(crate) fn batch_line(file: &str, arguments: &[String]) -> Result<String, StartError> {
    use std::fmt::Write as _;
    let refused = || StartError::Batch(file.into());
    let mut line = format!("\"\"{file}\"");
    for text in std::iter::once(file).chain(arguments.iter().map(String::as_str)) {
        if text.contains(['"', '%', '\r', '\n', '\0']) {
            return Err(refused());
        }
    }
    for argument in arguments {
        // The program behind the batch file reads a backslash before a quote as an escape.
        let slashes = argument.len() - argument.trim_end_matches('\\').len();
        write!(line, " \"{argument}{}\"", "\\".repeat(slashes))
            .map_err(|_never_fails| refused())?;
    }
    line.push('"');
    Ok(line)
}

#[cfg(test)]
#[expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn strings(arguments: &[&str]) -> Vec<String> {
        arguments.iter().map(|text| (*text).to_owned()).collect()
    }

    #[test]
    fn a_new_line_never_reaches_a_batch_file() {
        let file = Path::new(r"C:\npm\claude.cmd");
        for bad in ["a\nb", "a\rb"] {
            assert!(check(file, &[bad.into()]).is_err());
        }
        for good in ["a & calc", "%PATH%", "a\"b", "é 日本", ""] {
            assert!(check(file, &[good.into()]).is_ok(), "{good}");
        }
        assert!(check(Path::new(r"C:\%x%\a.cmd"), &[]).is_err());
    }

    #[test]
    fn every_argument_stands_between_quotes_in_the_terminal() -> Result<(), StartError> {
        assert_eq!(
            batch_line(
                r"C:\Program Files\claude.cmd",
                &strings(&["a & calc", "", r"C:\my game\", "^|<>"])
            )?,
            r#"""C:\Program Files\claude.cmd" "a & calc" "" "C:\my game\\" "^|<>"""#
        );
        Ok(())
    }

    proptest! {
        #[test]
        fn nothing_can_leave_its_quotes(argument in ".{0,30}") {
            if let Ok(line) = batch_line("a.cmd", std::slice::from_ref(&argument)) {
                prop_assert_eq!(line.matches('"').count(), 6);
                prop_assert!(!line.contains(['%', '\n', '\r']));
            } else {
                prop_assert!(argument.contains(['"', '%', '\r', '\n', '\0']));
            }
        }
    }
}
