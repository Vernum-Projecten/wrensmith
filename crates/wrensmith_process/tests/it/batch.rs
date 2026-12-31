// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Batch files of Windows, where `cmd.exe` reads the arguments a second time (CVE-2024-24576).

use wrensmith_process::{StartError, Word};

use crate::arguments::HARD;
use crate::support::{Answer, App, HELPER, all_said};

/// Writes a batch file such as the ones that npm makes for a tool.
fn shim(app: &App, name: &str) -> std::io::Result<std::path::PathBuf> {
    let file = app.path(name);
    std::fs::write(&file, format!("@\"{HELPER}\" arguments %*\r\n"))?;
    Ok(file)
}

#[test]
fn hard_arguments_arrive_through_a_batch_file() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    for name in ["tool.cmd", "my tool & more.BAT"] {
        let file = shim(&app, name)?;
        for hard in HARD {
            let start = app.start(&file)?.argument(Word::fixed(hard));
            let arrived = all_said(&programs.start(start)?);
            assert_eq!(arrived, format!("{hard}\0"), "{name}");
        }
    }
    Ok(())
}

#[test]
fn a_new_line_is_refused() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let start = app
        .start(shim(&app, "tool.cmd")?)?
        .argument(Word::fixed("a\r\ncalc"));
    assert!(matches!(programs.start(start), Err(StartError::Batch(_))));
    Ok(())
}

#[test]
fn a_batch_file_does_not_find_programs_in_the_current_folder() -> Answer {
    let app = App::new()?;
    std::fs::copy(HELPER, app.path("planted.exe"))?;
    let file = app.path("tool.cmd");
    std::fs::write(&file, "@planted arguments found 2>nul || echo safe\r\n")?;
    let programs = app.open()?;
    let arrived = all_said(&programs.start(app.start(&file)?)?);
    assert_eq!(arrived.trim(), "safe");
    Ok(())
}

#[test]
fn a_name_finds_a_batch_file_in_the_path() -> Answer {
    let mut app = App::new()?;
    let tools = app.path("tools");
    std::fs::create_dir_all(&tools)?;
    shim(&app, "tools\\wrensmith-test-tool.cmd")?;
    // As the script for other shells that npm puts beside it.
    std::fs::write(tools.join("wrensmith-test-tool"), "#!/bin/sh\n")?;
    app.set("PATH", tools.as_os_str());
    let programs = app.open()?;
    let start = app
        .start("wrensmith-test-tool")?
        .argument(Word::fixed("hello"));
    assert_eq!(all_said(&programs.start(start)?), "hello\0");
    Ok(())
}

/// A person can have any name, and it stands in the path of the file.
#[test]
#[expect(clippy::disallowed_types, reason = "the test itself starts the app")]
fn a_file_runs_after_the_app_has_ended_in_a_safe_folder() -> Answer {
    let app = App::new()?;
    let place = app.path("J\u{fc}rgen & 100% Try");
    std::fs::create_dir_all(&place)?;
    let script = place.join("last.cmd");
    std::fs::write(&script, "@cd > \"%~dp0ran.txt\"\r\n")?;
    let ran = place.join("ran.txt");
    let status = std::process::Command::new(HELPER)
        .arg("after")
        .arg(&script)
        .current_dir(&place)
        .spawn()
        .and_then(|mut helper| {
            std::thread::sleep(std::time::Duration::from_secs(1));
            assert!(!ran.exists(), "it did not wait");
            helper.wait()
        })?;
    assert!(status.success());
    let begin = std::time::Instant::now();
    while std::fs::read_to_string(&ran).unwrap_or_default().is_empty() {
        assert!(begin.elapsed().as_secs() < 30, "it never ran");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let folder = std::fs::read_to_string(&ran)?;
    let windows = std::env::var("SystemRoot")?;
    assert!(folder.trim().eq_ignore_ascii_case(&windows), "{folder}");
    Ok(())
}
