// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Programs that the user chose a file for.

use std::path::PathBuf;

use wrensmith_process::{FindError, Folder, Program, RequestError, Start, StartError, UserChoice};

use crate::support::{Answer, App};
#[cfg(unix)]
use crate::support::{LONG, said};

fn mine(place: PathBuf) -> UserChoice<PathBuf> {
    UserChoice::made_by_the_user(place)
}

/// Writes a file that looks like a program to the system. Nobody starts it.
fn program(app: &App, name: &str) -> std::io::Result<PathBuf> {
    let path = app.path(&format!("{name}{}", std::env::consts::EXE_SUFFIX));
    std::fs::create_dir_all(path.parent().unwrap_or(&path))?;
    std::fs::write(&path, "")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(path)
}

#[test]
fn a_chosen_program_counts_from_the_next_start_on() -> Answer {
    let mut app = App::new()?;
    let usual = program(&app, "usual/git")?;
    let other = program(&app, "other place/my-git")?;
    app.set("PATH", app.path("usual").as_os_str());
    let programs = app.open()?;
    let git = Program::named("git");
    assert_eq!(programs.find(&git, None)?.path(), usual);
    programs.choose("git", Some(mine(other.clone())))?;
    assert_eq!(programs.find(&git, None)?.path(), other);
    assert_eq!(programs.chosen_place(&git), Some(other.clone()));
    let refused = programs.choose("git", Some(mine("my-git".into())));
    assert_eq!(refused, Err(RequestError::NotAbsolute("my-git".into())));
    assert_eq!(programs.find(&git, None)?.path(), other);
    programs.choose("git", None)?;
    assert_eq!(programs.find(&git, None)?.path(), usual);
    Ok(())
}

/// The usual one is there, and starting it would hide that the choice does not work.
#[test]
fn nothing_else_starts_when_a_chosen_program_is_gone() -> Answer {
    let mut app = App::new()?;
    program(&app, "usual/git")?;
    app.set("PATH", app.path("usual").as_os_str());
    let programs = app.open()?;
    std::fs::write(app.path("no program"), "")?;
    // Windows takes every file for a program until it starts it.
    let places: &[&str] = if cfg!(windows) {
        &["gone", ""]
    } else {
        &["gone", "", "no program"]
    };
    for name in places {
        let place = app.path(name);
        programs.choose("git", Some(mine(place.clone())))?;
        let start = Start::new(Program::named("git"), Folder::elsewhere(&app.path(""))?);
        let Err(StartError::Find(error)) = programs.start(start) else {
            return Err(format!("{name} started").into());
        };
        assert_eq!(error, FindError::ChosenIsNoProgram(place));
    }
    Ok(())
}

/// Cargo starts the compiler by its name, and both have to be of one version.
#[cfg(unix)]
#[test]
fn a_chosen_cargo_finds_the_compiler_beside_it() -> Answer {
    use wrensmith_process::Output;
    let mut app = App::new()?;
    app.program("usual/rustc", "echo usual")?;
    app.program("usual/tool", "rustc")?;
    let beside = app.program("mine/rustc", "echo mine")?;
    let cargo = app.program("mine/cargo", "rustc")?;
    let usual = app.path("usual").display().to_string();
    app.set("PATH", format!("{usual}:/usr/bin:/bin"));
    let programs = app.open()?;
    programs.choose("cargo", Some(mine(cargo)))?;
    assert_eq!(
        programs.find(&Program::named("rustc"), None)?.path(),
        beside
    );
    for (name, expected) in [("cargo", "mine"), ("tool", "usual")] {
        let start = Start::new(Program::named(name), Folder::elsewhere(&app.path(""))?);
        let running = programs.start(start.output(Output::Keep { bytes: 100 }))?;
        assert!(running.wait(LONG).is_some());
        assert_eq!(said(running.output()).trim(), expected);
    }
    Ok(())
}
