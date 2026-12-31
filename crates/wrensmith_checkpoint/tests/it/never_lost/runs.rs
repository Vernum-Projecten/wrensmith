// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Runs that the random test found once, so that they come every time.

use wrensmith_checkpoint::{Step, Way};

use super::{Around, Back, Do, Lies, Phase, Since, run};
use crate::support::Answer;

/// The folder of a disk got another name after the app stopped, and nobody finished in between. Our folder
/// with the held text lies in it.
#[test]
fn a_folder_with_another_name_after_a_crash_loses_nothing() -> Answer {
    // `e` is a file. Only Windows lets a folder take its place.
    for name in ["e", "g", "A"] {
        for way in [Way::On, Way::Back] {
            let stopped = Around {
                during: Vec::new(),
                stops_after: Some(0),
                is_fresh: false,
            };
            let crash = Phase::CrashWithHeld {
                name: "b/c",
                at: 2,
                since: Since::Nothing,
                disk: Some(None),
                place: (Lies::Usual, false),
                way,
                around: stopped,
            };
            // Only a disk that keeps upper and lower case apart has a place for `A` beside `a`.
            run(&[crash, Phase::Act(vec![Do::Rename("b", name)])])?;
        }
    }
    Ok(())
}

/// The first try to go back is refused, because the store is damaged. It gives a text back before that, and
/// the second one takes the text away again, because the state before the restore had none there.
#[test]
fn a_text_from_an_end_that_was_refused_is_in_a_checkpoint() -> Answer {
    let crash = Phase::CrashWithHeld {
        name: "a",
        at: 2,
        since: Since::Nothing,
        disk: None,
        place: (Lies::Usual, false),
        way: Way::On,
        around: Around {
            during: Vec::new(),
            stops_after: Some(0),
            is_fresh: true,
        },
    };
    let write = Do::Write {
        name: "b/c",
        is_large: false,
        is_hidden: false,
    };
    run(&[crash, Phase::Damage("b/c"), Phase::Act(vec![write])])
}

/// Somebody put a file in the place of the folder, so no disk can begin there.
#[test]
fn a_file_in_the_place_of_a_folder_is_no_disk() -> Answer {
    for way in [Way::On, Way::Back] {
        let crash = Phase::CrashWithHeld {
            name: "b/c",
            at: 0,
            since: Since::Nothing,
            disk: Some(None),
            place: (Lies::Usual, false),
            way,
            around: Around {
                during: Vec::new(),
                stops_after: None,
                is_fresh: false,
            },
        };
        let file = Do::Write {
            name: "b",
            is_large: false,
            is_hidden: false,
        };
        run(&[Phase::Act(vec![Do::Remove("b"), file]), crash])?;
    }
    Ok(())
}

/// The system connects a disk whatever the rights of the folder in its place are.
#[test]
fn a_disk_comes_back_to_a_closed_folder() -> Answer {
    for mode in [0o000, 0o444, 0o555] {
        for back in [None, Some((Step::Changing, 0))] {
            let during = vec![
                (Step::Looking, 0, Do::Save("b/a")),
                (Step::Looking, 1, Do::Rights("b", mode)),
            ];
            let crash = Phase::CrashWithHeld {
                name: "b/c",
                at: 2,
                since: Since::Nothing,
                disk: Some(back),
                place: (Lies::Usual, false),
                way: Way::On,
                around: Around {
                    during,
                    stops_after: None,
                    is_fresh: true,
                },
            };
            run(&[crash]).map_err(|error| format!("{mode:o} {back:?}: {error}"))?;
        }
    }
    Ok(())
}

/// Somebody took the rights of the folder with the held text, before the restore was finished or in the
/// middle of it, or before a second crash there.
#[test]
fn a_folder_that_was_closed_after_a_crash_loses_nothing() -> Answer {
    let crash = |at, disk: Option<Back>, stops_after, during| Phase::CrashWithHeld {
        name: "b/c",
        at,
        since: Since::Nothing,
        disk,
        place: (Lies::Usual, false),
        way: Way::On,
        around: Around {
            during,
            stops_after,
            is_fresh: false,
        },
    };
    let close = |mode| Do::Rights("b", mode);
    let write = Do::Write {
        name: "a",
        is_large: false,
        is_hidden: false,
    };
    for mode in [0o000, 0o444, 0o555] {
        let finish = Phase::Finish {
            way: Way::On,
            around: Around {
                during: Vec::new(),
                stops_after: None,
                is_fresh: false,
            },
        };
        let before = vec![
            Phase::Act(vec![Do::Rename("a", "b/a"), Do::Ignore(false)]),
            crash(4, Some(None), Some(0), Vec::new()),
            Phase::Act(vec![close(mode)]),
            finish,
        ];
        let meanwhile = vec![
            crash(
                2,
                Some(Some((Step::Looking, 0))),
                None,
                vec![(Step::Changing, 1, close(mode))],
            ),
            Phase::Act(vec![write]),
        ];
        let twice = vec![
            crash(0, None, None, Vec::new()),
            Phase::Act(vec![close(mode), Do::Save("f/x.log")]),
            crash(0, Some(None), None, Vec::new()),
        ];
        for (case, phases) in [
            ("before", before),
            ("meanwhile", meanwhile),
            ("twice", twice),
        ] {
            run(&phases).map_err(|error| format!("{case} {mode:o}: {error}"))?;
        }
    }
    Ok(())
}

const fn held(name: &'static str, at: u64, stops_after: Option<u64>) -> Phase {
    Phase::CrashWithHeld {
        name,
        at,
        since: Since::Nothing,
        disk: None,
        place: (Lies::Usual, false),
        way: Way::On,
        around: quietly(stops_after),
    }
}

const fn quietly(stops_after: Option<u64>) -> Around {
    Around {
        during: Vec::new(),
        stops_after,
        is_fresh: false,
    }
}

const fn write(name: &'static str) -> Do {
    Do::Write {
        name,
        is_large: false,
        is_hidden: false,
    }
}

/// The text had its place back when the restore stopped again. Then somebody deletes its folder, or makes a
/// repository around it, and no checkpoint ever has it.
#[test]
fn a_text_that_no_checkpoint_has_is_told_as_it_is() -> Answer {
    // The restore gets further with each number.
    for stops_after in [0, 5, 8, 11, 14] {
        // The last one does nothing to the text.
        for then in [
            Do::Remove("b"),
            Do::Repository("b"),
            Do::Save("b/c"),
            Do::Save("e"),
        ] {
            let phases = [
                held("b/c", 2, Some(stops_after)),
                Phase::Damage("a"),
                Phase::Act(vec![write("a"), then]),
            ];
            run(&phases).map_err(|error| format!("{stops_after} {then:?}: {error}"))?;
        }
    }
    Ok(())
}

/// A person makes a checkpoint while the restore is unfinished, and then deletes the text. The disk can have
/// damaged it in the store by then.
#[test]
fn a_checkpoint_of_a_person_with_the_text_is_named() -> Answer {
    for stops_after in [0, 4, 8, 11] {
        let mut crash = held("f/x.log", 2, Some(stops_after));
        if let Phase::CrashWithHeld { place, .. } = &mut crash {
            *place = (Lies::Usual, true);
        }
        for damaged in ["a", "f/x.log"] {
            let phases = [
                crash.clone(),
                Phase::LosePack,
                Phase::Record { is_fresh: false },
                Phase::Damage(damaged),
                Phase::Act(vec![Do::Remove("f/x.log")]),
            ];
            run(&phases).map_err(|error| format!("{stops_after} {damaged}: {error}"))?;
        }
    }
    Ok(())
}

/// The text gets a free name that a rule ignores, so no checkpoint has it there. An earlier one has the same text
/// under its own name.
#[test]
fn a_text_with_an_ignored_name_is_told_as_it_is() -> Answer {
    let below = |at, since, is_renamed, way, around| Phase::CrashWithHeld {
        name: "b/c",
        at,
        since,
        disk: None,
        place: (Lies::BelowAClosedFolder, is_renamed),
        way,
        around,
    };
    let around = |during, stops_after, is_fresh| Around {
        during,
        stops_after,
        is_fresh,
    };
    let first = around(vec![(Step::Changing, 0, write("B/a"))], Some(19), false);
    let second = vec![
        (Step::Checking, 5, Do::Hold("b/c/d")),
        (Step::Changing, 4, write("f/x.log")),
        (Step::Checking, 1, Do::Rename("b/a", ".env")),
        (Step::Reading, 0, write(".env")),
    ];
    let third = vec![
        (Step::Preparing, 3, Do::Save("b/a")),
        (Step::Changing, 2, Do::Save("b/a")),
        (Step::Checking, 4, Do::Rights("b/c", 0o600)),
    ];
    let hidden = Do::Write {
        name: "b/c/d",
        is_large: false,
        is_hidden: true,
    };
    run(&[
        Phase::Act(vec![write("f/x.log")]),
        below(1, Since::Nothing, false, Way::On, first),
        Phase::CleanUp(3),
        Phase::Damage(".gitignore"),
        Phase::Act(vec![
            write("f/x.log"),
            hidden,
            write("b/a"),
            Do::Ignore(true),
        ]),
        below(
            2,
            Since::Closed,
            true,
            Way::Back,
            around(second, None, true),
        ),
        Phase::Restore {
            to: 783,
            around: around(third, None, false),
        },
        Phase::LosePack,
    ])
}

/// The disk damages a checkpoint after the restore noted that it has the text.
#[test]
fn a_checkpoint_that_lost_the_text_is_not_named() -> Answer {
    let hidden = |name| Do::Write {
        name,
        is_large: false,
        is_hidden: true,
    };
    let mut crash = held("b/c", 2, None);
    if let Phase::CrashWithHeld { around, .. } = &mut crash {
        around.during = vec![(Step::Reading, 0, Do::Remove("b"))];
    }
    let restore = Phase::Restore {
        to: 914,
        around: Around {
            during: vec![
                (Step::Changing, 0, hidden("f/g")),
                (Step::Changing, 1, Do::Remove(".env")),
                (Step::Checking, 4, hidden("a")),
                (Step::Changing, 4, Do::Rename("b/c", "b")),
            ],
            stops_after: None,
            is_fresh: true,
        },
    };
    run(&[
        crash,
        Phase::CleanUp(3),
        Phase::LosePack,
        restore,
        Phase::LosePack,
    ])
}

/// The note is damaged, and nobody may look into the folder that the text lies in.
#[test]
fn a_text_in_a_closed_folder_without_a_note_is_not_lost() -> Answer {
    for mode in [0o000, 0o444, 0o555] {
        let mut crash = held("b/c", 2, None);
        if let Phase::CrashWithHeld { disk, place, .. } = &mut crash {
            *disk = Some(Some((Step::Reading, 0)));
            *place = (Lies::Usual, true);
        }
        let after = vec![write("a"), write("g"), Do::Save("b/c")];
        let close = vec![Do::Rights("g", mode), Do::Rights("b", mode)];
        for stops in [None, Some(4)] {
            let phases = [
                crash.clone(),
                Phase::Act(after.clone()),
                held("b/c", 2, stops),
                Phase::Act(close.clone()),
                Phase::LoseNote,
            ];
            run(&phases).map_err(|error| format!("{mode:o} {stops:?}: {error}"))?;
        }
    }
    Ok(())
}

/// The folder of a disk is closed in the checkpoint, and ours lies in it. The last look at what an earlier try
/// took away comes before that.
#[test]
fn a_folder_that_gets_closed_stops_no_restore() -> Answer {
    for mode in [0o444, 0o555] {
        for way in [Way::On, Way::Back] {
            let crash = Phase::CrashWithHeld {
                name: "b/c",
                at: 1,
                since: Since::Nothing,
                disk: Some(Some((Step::Looking, 0))),
                place: (Lies::Usual, false),
                way,
                around: Around {
                    during: Vec::new(),
                    stops_after: None,
                    is_fresh: false,
                },
            };
            let phases = [
                Phase::Act(vec![Do::Rights("b", mode)]),
                crash,
                Phase::Act(vec![write("a")]),
            ];
            run(&phases).map_err(|error| format!("{mode:o} {way:?}: {error}"))?;
        }
    }
    Ok(())
}
