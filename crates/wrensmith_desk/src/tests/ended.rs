// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The system can end the app at any moment, without a word to it.

use std::env;
use std::io::{BufRead, BufReader, Write, stdout};
use std::process::Stdio;
use std::time::{Duration, Instant};

use wrensmith_link::message::{LoadScene, SceneEdit, ThingHolder, ThingPlace};

use super::{App, LONG, Outcome, Place, folder_of, scene};
use crate::{Desk, Unsaved};

/// Names the folder for the program that the test starts, which is this test once more.
const FOLDER: &str = "WRENSMITH_TEST_ENDED";

/// How long it works before it is ended.
const WORKS: Duration = Duration::from_secs(12);

/// A few seconds, also on a busy computer. The desk itself waits for five at most.
const MAY_LOSE: Duration = Duration::from_secs(8);

#[expect(
    clippy::disallowed_types,
    reason = "the test starts itself a second time and ends it"
)]
#[test]
fn a_program_that_is_ended_loses_a_few_seconds_at_most() -> Outcome {
    if let Some(folder) = env::var_os(FOLDER) {
        return edit_for_ever(folder.as_ref());
    }
    let place = Place::with("#Door\n")?;
    let mut program = std::process::Command::new(env::current_exe()?)
        .args(["--exact", "--nocapture"])
        .arg("tests::ended::a_program_that_is_ended_loses_a_few_seconds_at_most")
        .env(FOLDER, place.folder.path())
        .stdout(Stdio::piped())
        .spawn()?;
    let said = BufReader::new(program.stdout.take().ok_or("no words")?);
    let (mut edits, mut safe) = (0_usize, 0);
    let mut begun = None;
    for line in said.lines() {
        if line?.trim() != "edited" {
            continue;
        }
        let begun = *begun.get_or_insert_with(Instant::now);
        edits += 1;
        if begun.elapsed() < WORKS.saturating_sub(MAY_LOSE) {
            safe = edits;
        }
        if begun.elapsed() > WORKS {
            break;
        }
    }
    // It ends here as by the system, in the middle of its work.
    program.kill()?;
    program.wait()?;
    assert!(safe > 0, "it did nothing");

    let app = place.start()?;
    assert!(app.state()?.is_unsaved);
    let kept = app.text().matches("#New").count();
    assert!(
        (safe..=edits + 1).contains(&kept),
        "{kept} of {edits} edits are there, and {safe} are older than {MAY_LOSE:?}"
    );
    assert_eq!(place.read()?, "#Door\n");
    Ok(())
}

fn edit_for_ever(folder: &std::path::Path) -> Outcome {
    let desk = Desk::open(Some(folder.join("recovery")))?;
    let project = wrensmith_project::ProjectRoot::open(folder.join("game"))?;
    let opened = desk.open_project(folder_of(&project)?, Unsaved::Keep);
    let (project, news) = opened.wait()?;
    let app = App {
        desk,
        project,
        news,
    };
    app.ask(LoadScene { scene: scene() })?;
    let begun = Instant::now();
    // It ends by itself too, so that nothing stays when the test breaks.
    while begun.elapsed() < LONG {
        app.edit(SceneEdit::Add {
            place: ThingPlace::LastIn(ThingHolder::Top),
            things: "#New".into(),
        })?;
        writeln!(stdout(), "edited")?;
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}
