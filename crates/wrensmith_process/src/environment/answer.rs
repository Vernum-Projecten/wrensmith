// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt as _;

use super::Environment;

/// Stands in front of the environment in the output of the shell.
pub(super) const BEGIN: &str = "_wrensmith_environment_begins_";
/// Stands behind it.
pub(super) const END: &str = "_wrensmith_environment_ends_";

/// Finds the environment in what a shell printed, or `None` when it is not complete.
///
/// A greeting can stand in front of it, behind it and in the same line. The last complete part
/// counts, because a shell can also print the command that it runs.
pub(super) fn read(output: &[u8]) -> Option<Environment> {
    let end = last_position(output, END.as_bytes())?;
    let before = output.get(..end)?;
    let mut begin = BEGIN.as_bytes().to_vec();
    begin.push(b'\n');
    let start = last_position(before, &begin)?.checked_add(begin.len())?;
    let block = before.get(start..)?;
    let environment: Environment = block
        .split(|byte| *byte == 0)
        .filter_map(|line| {
            let equals = line.iter().position(|byte| *byte == b'=')?;
            let (name, value) = line.split_at_checked(equals)?;
            Some((text(name), text(value.get(1..)?)))
        })
        .collect();
    environment.get("PATH").is_some().then_some(environment)
}

fn last_position(text: &[u8], part: &[u8]) -> Option<usize> {
    text.windows(part.len()).rposition(|window| window == part)
}

fn text(bytes: &[u8]) -> OsString {
    OsString::from_vec(bytes.to_vec())
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use proptest::prelude::*;

    use super::*;

    #[test]
    fn a_greeting_around_the_answer_is_ignored() {
        let output = format!(
            "Welcome back!\nPATH=/wrong\n{BEGIN}\nPATH=/usr/bin\0TWO=a\nb=c\0{END}\nBye PATH=/no\n"
        );
        let environment = read(output.as_bytes()).expect("a complete answer");
        assert_eq!(environment.get("PATH"), Some(OsStr::new("/usr/bin")));
        assert_eq!(environment.get("TWO"), Some(OsStr::new("a\nb=c")));
        assert_eq!(environment.iter().count(), 2);
    }

    #[test]
    fn a_shell_that_prints_its_command_first_does_not_confuse_it() {
        let output = format!("+ echo {BEGIN}; env; echo {END}\n{BEGIN}\nPATH=/bin\0{END}\n");
        let environment = read(output.as_bytes()).expect("a complete answer");
        assert_eq!(environment.get("PATH"), Some(OsStr::new("/bin")));
    }

    #[test]
    fn half_an_answer_is_none() {
        for output in [
            String::new(),
            "Welcome".to_owned(),
            format!("{BEGIN}\nPATH=/usr/bin\0"),
            format!("PATH=/usr/bin\0{END}\n"),
            format!("{BEGIN}\n{END}\n"),
            format!("{BEGIN}\nenv: command not found\n{END}\n"),
        ] {
            assert!(read(output.as_bytes()).is_none(), "{output}");
        }
    }

    proptest! {
        #[test]
        fn any_output_can_be_read(output in prop::collection::vec(any::<u8>(), 0..200)) {
            prop_assert!(read(&output).is_none());
        }

        #[test]
        fn values_come_back_as_they_were(
            before in "[^\0]{0,40}",
            values in prop::collection::btree_map("[A-Z]{1,6}_", "[^\0]{0,20}", 0..6),
        ) {
            let lines: Vec<String> = values.iter().map(|(name, value)| format!("{name}={value}\0")).collect();
            let block = lines.concat();
            let output = format!("{before}{BEGIN}\nPATH=/bin\0{block}{END}\n");
            let environment = read(output.as_bytes()).expect("a complete answer");
            for (name, value) in &values {
                prop_assert_eq!(environment.get(name), Some(OsStr::new(value)));
            }
        }
    }
}
