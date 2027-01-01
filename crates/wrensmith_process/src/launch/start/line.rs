// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The command line of a program on Windows, which gets its arguments as one text.
//!
//! The rules and the words for `cmd.exe` come from the standard library of Rust 1.101.0,
//! `library/std/src/sys/args/windows.rs`, under MIT or Apache-2.0. Its own code cannot be used for a program
//! that has to be in a job from its first moment, because that is not stable.
//! <https://github.com/rust-lang/rust/blob/1.101.0/library/std/src/sys/args/windows.rs>

use std::io;
use std::path::Path;

const QUOTE: u16 = 0x22;
const BACKSLASH: u16 = 0x5C;
const SPACE: u16 = 0x20;
const PERCENT: u16 = 0x25;

/// Says whether Windows hands this file to `cmd.exe`.
///
/// Windows drops dots and spaces at the end of a name, so `a.bat.` is one too (CVE-2024-43402).
pub(super) fn is_batch(program: &[u16]) -> bool {
    let program = String::from_utf16_lossy(program);
    let name = Path::new(program.trim_end_matches(['.', ' ']));
    name.extension().is_some_and(|ending| {
        ["bat", "cmd"]
            .iter()
            .any(|batch| ending.eq_ignore_ascii_case(batch))
    })
}

/// Writes the line for a program that reads it by the usual rules.
/// <https://learn.microsoft.com/en-us/cpp/c-language/parsing-c-command-line-arguments>
pub(super) fn of_program(program: &[u16], arguments: &[Vec<u16>]) -> io::Result<Vec<u16>> {
    refuse(program, &[QUOTE])?;
    let mut line = vec![QUOTE];
    line.extend(program);
    line.push(QUOTE);
    for argument in arguments {
        refuse(argument, &[])?;
        line.push(SPACE);
        let has_space = argument
            .iter()
            .any(|sign| [SPACE, b'\t'.into()].contains(sign));
        let quoted = argument.is_empty() || has_space;
        if quoted {
            line.push(QUOTE);
        }
        let mut backslashes = 0;
        for &sign in argument {
            if sign == BACKSLASH {
                backslashes += 1;
            } else {
                if sign == QUOTE {
                    // Each one before a quote counts double, and one more keeps the quote.
                    line.extend(std::iter::repeat_n(BACKSLASH, backslashes + 1));
                }
                backslashes = 0;
            }
            line.push(sign);
        }
        if quoted {
            line.extend(std::iter::repeat_n(BACKSLASH, backslashes));
            line.push(QUOTE);
        }
    }
    Ok(line)
}

/// Writes the line with which `cmd.exe` runs a batch file.
///
/// `cmd.exe` reads the arguments again, and a sign such as `&` could start another program
/// (CVE-2024-24576).
pub(super) fn of_batch(file: &[u16], arguments: &[Vec<u16>]) -> io::Result<Vec<u16>> {
    refuse(
        file,
        &[QUOTE, b'^'.into(), PERCENT, b'\r'.into(), b'\n'.into()],
    )?;
    if file.last() == Some(&BACKSLASH) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    // The outer pair of quotes is for `cmd.exe`, which takes it away. `/e:ON` is needed for the percent sign.
    let mut line: Vec<u16> = "cmd.exe /e:ON /v:OFF /d /c \"\"".encode_utf16().collect();
    line.extend(file);
    line.push(QUOTE);
    for argument in arguments {
        refuse(argument, &[b'\r'.into(), b'\n'.into()])?;
        line.push(SPACE);
        let quoted = argument.last().is_none_or(|last| *last == BACKSLASH)
            || char::decode_utf16(argument.iter().copied()).any(needs_quotes);
        if quoted {
            line.push(QUOTE);
        }
        let mut backslashes = 0;
        for &sign in argument {
            if sign == BACKSLASH {
                backslashes += 1;
            } else {
                if sign == QUOTE {
                    line.extend(std::iter::repeat_n(BACKSLASH, backslashes));
                    line.push(QUOTE);
                } else if sign == PERCENT {
                    // This stands for nothing, and keeps `cmd.exe` from reading a name of a variable.
                    line.extend("%%cd:~,".encode_utf16());
                }
                backslashes = 0;
            }
            line.push(sign);
        }
        if quoted {
            line.extend(std::iter::repeat_n(BACKSLASH, backslashes));
            line.push(QUOTE);
        }
    }
    line.push(QUOTE);
    Ok(line)
}

/// Says whether `cmd.exe` can read something else in this sign. Only the ones that are known to be good do not.
fn needs_quotes(sign: Result<char, std::char::DecodeUtf16Error>) -> bool {
    sign.is_ok_and(|sign| {
        let is_good = sign.is_ascii_alphanumeric() || r"#$*+-./:?@\_".contains(sign);
        sign.is_control() || sign.is_ascii() && !is_good
    })
}

/// Refuses a zero, where Windows would stop reading, and these signs.
fn refuse(text: &[u16], signs: &[u16]) -> io::Result<()> {
    if text.iter().any(|sign| *sign == 0 || signs.contains(sign)) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn all(arguments: &[&str]) -> Vec<Vec<u16>> {
        arguments.iter().map(|text| wide(text)).collect()
    }

    fn text(line: io::Result<Vec<u16>>) -> String {
        String::from_utf16(&line.expect("a line")).expect("text")
    }

    /// Reads a line as a program in C does, by the rules on the page above.
    fn read(line: &str) -> Vec<String> {
        let mut signs = line.chars().peekable();
        let mut found = Vec::new();
        // The name of the program has simpler rules: it goes to the second quote.
        assert_eq!(signs.next(), Some('"'));
        found.push(signs.by_ref().take_while(|sign| *sign != '"').collect());
        loop {
            while signs.next_if(|sign| [' ', '\t'].contains(sign)).is_some() {}
            if signs.peek().is_none() {
                return found;
            }
            let (mut word, mut inside) = (String::new(), false);
            loop {
                let mut slashes = 0;
                while signs.next_if_eq(&'\\').is_some() {
                    slashes += 1;
                }
                if signs.peek() == Some(&'"') {
                    word.push_str(&"\\".repeat(slashes >> 1));
                    signs.next();
                    if slashes % 2 == 1 || inside && signs.next_if_eq(&'"').is_some() {
                        word.push('"');
                    } else {
                        inside = !inside;
                    }
                    continue;
                }
                word.push_str(&"\\".repeat(slashes));
                match signs.next_if(|sign| inside || ![' ', '\t'].contains(sign)) {
                    Some(sign) => word.push(sign),
                    None => break,
                }
            }
            found.push(word);
        }
    }

    /// The expected texts are those of the tests of the standard library.
    #[test]
    fn a_line_is_the_one_of_the_standard_library() {
        let line = |arguments: &[&str]| text(of_program(&wide("prog"), &all(arguments)));
        assert_eq!(line(&["aaa", "bbb", "ccc"]), r#""prog" aaa bbb ccc"#);
        assert_eq!(line(&[r"C:\"]), r#""prog" C:\"#);
        assert_eq!(line(&[r"2slashes\\"]), r#""prog" 2slashes\\"#);
        assert_eq!(line(&[r" C:\"]), r#""prog" " C:\\""#);
        assert_eq!(line(&["aa", "", "b b"]), r#""prog" aa "" "b b""#);
        assert_eq!(line(&[r#"a"b"#, r#"a\"b"#]), r#""prog" a\"b a\\\"b"#);
    }

    #[test]
    fn a_batch_file_is_known_in_every_spelling() {
        for name in [r"C:\a.bat", "a.CMD", "a.bat.", "a.cmd . "] {
            assert!(is_batch(&wide(name)), "{name}");
        }
        for name in [r"C:\a.exe", "bat", "a.bat.exe", ""] {
            assert!(!is_batch(&wide(name)), "{name}");
        }
    }

    #[test]
    fn an_argument_of_a_batch_file_says_nothing_to_cmd() {
        let line = |arguments: &[&str]| text(of_batch(&wide(r"C:\a b.cmd"), &all(arguments)));
        let begin = r#"cmd.exe /e:ON /v:OFF /d /c ""C:\a b.cmd""#;
        assert_eq!(line(&["a-1", r"C:\x"]), format!(r#"{begin} a-1 C:\x""#));
        assert_eq!(
            line(&["a & calc", ""]),
            format!(r#"{begin} "a & calc" """"#)
        );
        assert_eq!(line(&[r#"a"&calc"#]), format!(r#"{begin} "a""&calc"""#));
        assert_eq!(line(&[r"C:\my\"]), format!(r#"{begin} "C:\my\\"""#));
        assert_eq!(
            line(&["%PATH%"]),
            format!(r#"{begin} "%%cd:~,%PATH%%cd:~,%"""#)
        );
    }

    #[test]
    fn what_cannot_be_said_safely_is_refused() {
        let program = |name, argument| of_program(&wide(name), &all(&[argument])).is_err();
        assert!(program("a\"b", "") && program("a", "b\0c") && program("a\0", ""));
        let batch = |name, argument| of_batch(&wide(name), &all(&[argument])).is_err();
        for name in ["a%b.cmd", "a^b.cmd", "a\"b.cmd", "a\nb.cmd", "a\\"] {
            assert!(batch(name, ""), "{name}");
        }
        for argument in ["a\nb", "a\rb", "a\0b"] {
            assert!(batch("a.cmd", argument), "{argument:?}");
        }
    }

    proptest! {
        #[test]
        fn a_program_reads_what_was_written(
            arguments in proptest::collection::vec(r#"[a \\"\t%&é]{0,12}"#, 0..5),
        ) {
            let wide: Vec<Vec<u16>> = arguments.iter().map(|text| wide(text)).collect();
            let line = text(of_program(&"p q".encode_utf16().collect::<Vec<_>>(), &wide));
            let read = read(&line);
            prop_assert_eq!(&read[0], "p q");
            prop_assert_eq!(&read[1..], &arguments);
        }

        /// Outside of quotes only good signs stand, so nothing there means something to `cmd.exe`.
        #[test]
        fn nothing_leaves_its_quotes(argument in r#"[a \\"%&|<>^é()!]{0,12}"#) {
            let line = text(of_batch(&wide("a.cmd"), &[wide(&argument)]));
            let rest = line.strip_prefix(r#"cmd.exe /e:ON /v:OFF /d /c ""a.cmd" "#);
            let rest = rest.and_then(|rest| rest.strip_suffix('"')).expect("both ends");
            let mut inside = false;
            for sign in rest.chars() {
                if sign == '"' {
                    inside = !inside;
                } else if !inside {
                    prop_assert!(!needs_quotes(Ok(sign)), "{}", line);
                }
            }
            prop_assert!(!inside);
        }
    }
}
