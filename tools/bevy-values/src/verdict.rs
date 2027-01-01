// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Says from one run of a small game whether the part in it works.
//!
//! There are three answers: it works, something is wrong, or nobody tried it, with the reason. It only works when
//! the game says so with its last word, ends well, and writes nothing that the same game without the part does
//! not write.

use std::collections::BTreeSet;

/// The last word of a game that drew all its pictures with the part still in it.
pub const LAST_WORD: &str = "prove: all pictures are drawn";

/// How a game with a part ends when something is wrong, beside 0 for a good end.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(u8)]
pub enum Said {
    NotThisCard = 70,
    NotRegistered,
    NoStartValue,
    BroughtNothing,
    NobodyKnowsIt,
    WantsToEnd,
    TakenAway,
    StillWaits,
    NobodyReadsIt,
}

impl Said {
    const ALL: [Self; 9] = [
        Self::NotThisCard,
        Self::NotRegistered,
        Self::NoStartValue,
        Self::BroughtNothing,
        Self::NobodyKnowsIt,
        Self::WantsToEnd,
        Self::TakenAway,
        Self::StillWaits,
        Self::NobodyReadsIt,
    ];

    fn of(code: i32) -> Option<Self> {
        Self::ALL.into_iter().find(|said| *said as i32 == code)
    }

    const fn words(self) -> &'static str {
        match self {
            Self::NotThisCard => "this graphics card cannot show it",
            Self::NotRegistered => "Bevy does not know a type with this name",
            Self::NoStartValue => {
                "Bevy has no start value for it, so prove.toml needs a `value` or a reason"
            }
            Self::BroughtNothing => "nothing puts it there, so its code is missing",
            Self::NobodyKnowsIt => "nothing in Bevy knows it, so its code is missing",
            Self::WantsToEnd => "it ends the game",
            Self::TakenAway => "it is not there any more after the last picture",
            Self::StillWaits => "it still waits for its shaders",
            Self::NobodyReadsIt => {
                "no system reads it on this thing, so it stands in a wrong place or needs `read_by`"
            }
        }
    }
}

/// What a game did.
#[derive(Clone, Debug, Default)]
pub struct Run {
    /// Its end, or nothing when it hung.
    pub code: Option<i32>,
    /// All that it wrote.
    pub text: String,
}

/// What became of a part.
#[derive(Clone, Debug, PartialEq)]
pub enum Became {
    Fine,
    Wrong(String),
    NotTried(String),
}

/// What our list and `prove.toml` say about a part.
#[derive(Clone, Copy, Debug, Default)]
pub struct Expected {
    pub alone: Option<&'static str>,
    pub says: Option<&'static str>,
}

/// Returns the warnings and errors, without the moment and the numbers in them.
pub fn complaints(text: &str) -> BTreeSet<String> {
    // The reason of a panic stands in the line below it.
    let mut lines = Vec::new();
    let mut all = text.lines().peekable();
    while let Some(line) = all.next() {
        if line.contains("panicked at") {
            lines.push(format!("{line} {}", all.next().unwrap_or_default()));
        } else if [" WARN ", " ERROR "].iter().any(|word| line.contains(word)) {
            // What the graphics card says against it stands below, with a space before each line.
            let mut line = line.to_owned();
            while let Some(below) = all
                .next_if(|it| it.is_empty() || it.starts_with("  ") || it.starts_with("Caused by:"))
            {
                line.push(' ');
                line.push_str(below.trim());
            }
            lines.push(line.trim_end().to_owned());
        }
    }
    let lines = lines.iter().map(|line| {
        let after_the_moment = match line.split_once(' ') {
            Some((moment, rest)) if moment.ends_with('Z') => rest,
            _ => line.as_str(),
        };
        after_the_moment
            .trim()
            .replace(|letter: char| letter.is_ascii_digit(), "#")
    });
    lines.collect()
}

/// Judges one run. `usual` is what the same game writes without the part.
pub fn judge(run: &Run, usual: &BTreeSet<String>, expected: Expected) -> Became {
    let known = run.code.and_then(Said::of);
    if known == Some(Said::NotThisCard) {
        return Became::NotTried(Said::NotThisCard.words().to_owned());
    }
    let says = |line: &&String| {
        expected
            .says
            .is_some_and(|it| line.contains(&numbers_out(it)))
    };
    let new = complaints(&run.text);
    let new: Vec<&String> = new.difference(usual).collect();
    let (told, untold): (Vec<&String>, Vec<&String>) = new.iter().partition(|line| says(line));
    let because = match (run.code, known) {
        (None, _) => Some("the game hangs"),
        (_, Some(Said::NobodyKnowsIt)) if expected.alone.is_some() => None,
        (_, Some(said)) => Some(said.words()),
        (Some(0), _) if expected.alone.is_some() => {
            Some("something in Bevy knows it by now, so `alone` is not true")
        }
        (Some(0), _) => None,
        (Some(_), _) => Some("the game ends"),
    };
    let because = because.or_else(|| {
        (!run.text.lines().any(|line| line.trim() == LAST_WORD))
            .then_some("the game ends before its last picture")
    });
    let because = because.or_else(|| (!untold.is_empty()).then_some("Bevy complains"));
    let because = because.or_else(|| {
        (expected.says.is_some() && told.is_empty())
            .then_some("Bevy does not say any more what `says` has")
    });
    match because {
        None => Became::Fine,
        Some(because) => {
            let mut all = vec![because.to_owned()];
            all.extend(untold.into_iter().cloned());
            Became::Wrong(all.join(". "))
        }
    }
}

/// Judges a part without what `before` asks. `without` is what has to go wrong then.
pub fn has_to_fail(became: Became, without: &str) -> Result<(), Became> {
    match became {
        Became::Wrong(why) if why.contains(&numbers_out(without)) => Ok(()),
        Became::Wrong(why) => Err(Became::Wrong(format!(
            "without what `before` asks, something else goes wrong than {without:?}. {why}"
        ))),
        Became::Fine => Err(Became::Wrong(
            "it works without what `before` asks".to_owned(),
        )),
        Became::NotTried(why) => Err(Became::NotTried(why)),
    }
}

fn numbers_out(text: &str) -> String {
    text.replace(|letter: char| letter.is_ascii_digit(), "#")
}

#[cfg(test)]
mod tests {
    use super::*;

    const WARNS: &str = "2027-01-01T00:00:00.1Z  WARN bevy_x: it needs 4 of them";

    fn became(code: Option<i32>, text: &str, expected: Expected) -> Became {
        let run = Run {
            code,
            text: text.to_owned(),
        };
        let usual = complaints("2027-01-01T09:00:00.7Z  WARN bevy_y: usual 7");
        judge(&run, &usual, expected)
    }

    fn is_wrong(became: &Became, why: &str) {
        assert!(
            matches!(became, Became::Wrong(text) if text.contains(why)),
            "{became:?}"
        );
    }

    #[test]
    fn only_the_last_word_and_a_clean_log_are_fine() {
        let usual = Expected::default();
        let good = format!("2027-01-01T00:00:00.1Z  WARN bevy_y: usual 8\n{LAST_WORD}\n");
        assert_eq!(became(Some(0), &good, usual), Became::Fine);
        is_wrong(&became(Some(0), "", usual), "before its last picture");
        is_wrong(&became(None, &good, usual), "hangs");
        is_wrong(&became(Some(1), &good, usual), "the game ends");
        is_wrong(
            &became(Some(0), &format!("{WARNS}\n{good}"), usual),
            "it needs # of them",
        );
        for said in Said::ALL {
            let became = became(Some(said as i32), &good, usual);
            assert_ne!(became, Became::Fine, "{said:?}");
            assert_eq!(
                matches!(became, Became::NotTried(_)),
                said == Said::NotThisCard
            );
        }
    }

    /// The graphics card says what is wrong a few lines below its error.
    #[test]
    fn a_cause_belongs_to_its_error() {
        let text = "x ERROR bevy: it stops\n\nCaused by:\n  In a call\n    it wants 6 sides\n\nusual words\n";
        let all = complaints(text);
        assert_eq!(all.len(), 1);
        let one = all.first().map(String::as_str);
        assert!(one.is_some_and(|it| it.contains("it wants # sides") && !it.contains("usual")));
    }

    /// An error that came before a missing start value stays in sight.
    #[test]
    fn an_error_shows_beside_every_other_reason() {
        let became = became(Some(Said::NoStartValue as i32), WARNS, Expected::default());
        is_wrong(&became, "it needs # of them");
        is_wrong(&became, "no start value");
    }

    #[test]
    fn what_we_say_about_a_part_has_to_stay_true() {
        let good = format!("{LAST_WORD}\n");
        let says = Expected {
            says: Some("needs 4"),
            ..Expected::default()
        };
        assert_eq!(
            became(Some(0), &format!("{WARNS}\n{good}"), says),
            Became::Fine
        );
        is_wrong(&became(Some(0), &good, says), "not say any more");
        let alone = Expected {
            alone: Some("a reason"),
            ..Expected::default()
        };
        assert_eq!(
            became(Some(Said::NobodyKnowsIt as i32), &good, alone),
            Became::Fine
        );
        is_wrong(&became(Some(0), &good, alone), "knows it by now");
    }

    #[test]
    fn what_goes_wrong_without_before_is_the_thing_that_we_name() {
        let wrong = || Became::Wrong("the game ends. panicked: it needs # of them".to_owned());
        assert_eq!(has_to_fail(wrong(), "needs 4 of"), Ok(()));
        assert!(has_to_fail(wrong(), "another").is_err());
        assert!(has_to_fail(Became::Fine, "needs").is_err());
    }
}
