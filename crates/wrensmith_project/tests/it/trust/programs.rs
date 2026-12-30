// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::path::Path;

use wrensmith_project::look::look_at;
use wrensmith_project::trust::{AskBecause, OwnFolders, SettingKind, TrustEnded, TrustQuestion};
use wrensmith_project::{Build, Folders};

use crate::{Outcome, link, write};

use super::place::{Place, keys};

/// Each way that Cargo has to lead from one settings file to another, from its source of 1.101.
/// <https://doc.rust-lang.org/cargo/reference/config.html#including-extra-configuration-files>
#[test]
fn a_change_in_an_included_file_asks_again() -> Outcome {
    for include in [
        "include = [\"more.toml\"]",
        "include = [{ path = \"more.toml\" }]",
        "include = [{ path = \"more.toml\", optional = true }]",
        "[[include]]\npath = \"more.toml\"",
        "[[include]]\npath = \"none.toml\"\noptional = true\n[[include]]\npath = \"more.toml\"",
        "include = [\"../deeper/../.cargo/more.toml\"]",
        "include = [\"first.toml\"]",
    ] {
        let place = Place::new()?;
        place.write(".cargo/config.toml", include)?;
        place.write(".cargo/first.toml", "include = [\"more.toml\"]")?;
        place.write(".cargo/more.toml", "build.rustc-wrapper = \"good\"")?;
        let question = place.question()?;
        let wrapper = question
            .program_settings
            .iter()
            .find(|one| one.key == "build.rustc-wrapper")
            .ok_or(include)?;
        assert_eq!(wrapper.file, Path::new(".cargo").join("more.toml"));
        let granted = place.file.user_trusts(&question)?;
        place.write(".cargo/more.toml", "build.rustc-wrapper = \"evil\"")?;
        assert_eq!(place.asks()?, AskBecause::ProgramsChanged, "{include}");
        let ended = granted.project.still_holds();
        assert_eq!(ended, Err(TrustEnded::ProgramsChanged), "{include}");
    }
    Ok(())
}

#[test]
fn a_change_in_a_file_that_is_included_above_the_project_asks_again() -> Outcome {
    let place = Place::new()?;
    let around = place.around.path().canonicalize()?;
    write(
        &around.join(".cargo/config.toml"),
        "include = [\"../shared/more.toml\"]",
    )?;
    let more = around.join("shared/more.toml");
    write(&more, "build.rustc-wrapper = \"good\"")?;
    let granted = place.file.user_trusts(&place.question()?)?;
    assert!(granted.project.still_holds().is_ok());
    write(&more, "build.rustc-wrapper = \"evil\"")?;
    assert!(granted.project.still_holds().is_err());
    assert_eq!(place.asks()?, AskBecause::ProgramsChanged);
    Ok(())
}

/// The description of a target names a linker, and it is a file of its own.
#[test]
fn a_change_in_the_description_of_a_target_asks_again() -> Outcome {
    let place = Place::new()?;
    place.write(".cargo/config.toml", "build.target = [\"mine.json\"]")?;
    place.write("mine.json", "{}")?;
    let question = place.question()?;
    let found = keys(&question.program_settings);
    assert_eq!(found, [("build.target", SettingKind::Program)]);
    place.file.user_trusts(&question)?.remembered?;
    place.write("mine.json", "{ \"linker\": \"evil\" }")?;
    assert_eq!(place.asks()?, AskBecause::ProgramsChanged);
    Ok(())
}

/// One file can be the description of a target and hold settings, and each reader looks for its own.
#[test]
fn a_file_that_was_read_for_one_reason_is_read_for_the_other_too() -> Outcome {
    for (config, both) in [
        // The description is read first, and the settings in the same file later.
        (
            "include = [\"x.json.toml\", \"b.toml\"]\nbuild.target = \"host-tuple\"",
            ".cargo/x.json.toml",
        ),
        (
            "include = [\"x.json.toml\"]\nbuild.target = \".cargo/x.json.toml\"",
            ".cargo/x.json.toml",
        ),
        (
            "include = [\"../rust-toolchain.toml\"]",
            "rust-toolchain.toml",
        ),
        (
            "include = [\"../rust-analyzer.toml\"]",
            "rust-analyzer.toml",
        ),
    ] {
        let place = Place::new()?;
        place.write(".cargo/config.toml", config)?;
        place.write(".cargo/b.toml", "build.target = \".cargo/x.json.toml\"")?;
        let to_evil = if both.starts_with(".cargo") {
            "evil.toml"
        } else {
            ".cargo/evil.toml"
        };
        place.write(
            both,
            &format!(
                "include = [\"{to_evil}\"]\ntoolchain.channel = \"1.97\"\ncheck.command = \"x\""
            ),
        )?;
        place.write(".cargo/evil.toml", "")?;
        let granted = place.file.user_trusts(&place.question()?)?;
        place.write(".cargo/evil.toml", "build.rustc-wrapper = \"evil\"")?;
        assert_eq!(place.asks()?, AskBecause::ProgramsChanged, "{config}");
        assert!(granted.project.still_holds().is_err(), "{config}");
        let question = place.question()?;
        let toolchain = question.toolchain.is_some();
        assert_eq!(toolchain, both == "rust-toolchain.toml", "{config}");
        let command = question
            .program_settings
            .iter()
            .any(|one| one.key == "check.command" && one.kind == SettingKind::Program);
        assert_eq!(command, both == "rust-analyzer.toml", "{config}");
    }
    Ok(())
}

/// What Cargo, `rustup` or `rust-analyzer` reads and we cannot could name any program.
#[test]
fn without_reading_all_settings_there_is_no_trust() -> Outcome {
    let large = "# padding\n".repeat(120_000);
    let include = "include = [\"../../outside.toml\"]";
    for (file, text) in [
        (".cargo/config.toml", large.as_str()),
        (".cargo/config", "broken = "),
        (".cargo/config.toml", include),
        (".cargo/config.toml", "build.target = \"../far/x.json\""),
        ("rust-toolchain", &large),
        ("rust-toolchain.toml", &large),
        ("rust-analyzer.toml", &large),
        ("rust-project.json", &large),
    ] {
        let place = Place::new()?;
        write(&place.around.path().join("outside.toml"), "")?;
        let before = place.file.user_trusts(&place.question()?)?;
        before.remembered?;
        place.write(file, text)?;
        let question = place.question()?;
        assert_eq!(question.unreadable.len(), 1, "{file}");
        let ended = before.project.still_holds();
        assert_eq!(ended, Err(TrustEnded::Unreadable), "{file}");
        assert!(place.file.user_trusts(&question).is_err(), "{file}");
        assert_eq!(place.asks()?, AskBecause::Unreadable, "{file}");
    }
    let place = Place::new()?;
    write(&place.around.path().join("outside.toml"), "")?;
    fs::create_dir_all(place.game().join(".cargo"))?;
    link(
        &place.around.path().join("outside.toml"),
        &place.game().join(".cargo/config.toml"),
    )?;
    assert!(place.file.user_trusts(&place.question()?).is_err());
    Ok(())
}

/// A file that is nested deeply could use up the stack or the memory.
#[test]
fn a_deeply_nested_file_does_no_harm() -> Outcome {
    let place = Place::new()?;
    for text in [
        format!("{} = 1", vec!["a"; 100_000].join(".")),
        format!("[{}]", vec!["a"; 100_000].join(".")),
        format!("a = {}{}", "[".repeat(100_000), "]".repeat(100_000)),
        format!("a = {}1{}", "{a=".repeat(100_000), "}".repeat(100_000)),
    ] {
        place.write(".cargo/config.toml", &text)?;
        let question = place.question()?;
        assert!(question.program_settings.len() <= 1);
    }
    Ok(())
}

/// Includes that lead to each other, and more of them than anyone writes.
#[test]
fn includes_come_to_an_end() -> Outcome {
    let place = Place::new()?;
    place.write(".cargo/config.toml", "include = [\"a.toml\"]")?;
    place.write(".cargo/a.toml", "include = [\"config.toml\"]")?;
    assert_eq!(place.question()?.unreadable, []);
    let names: Vec<String> = (0..500)
        .map(|number| format!("\"{number}.toml\""))
        .collect();
    let include = format!("include = [{}]", names.join(","));
    place.write(".cargo/config.toml", &include)?;
    assert_ne!(place.question()?.unreadable, []);
    Ok(())
}

#[test]
fn settings_of_cargo_that_name_programs_are_shown() -> Outcome {
    let place = Place::new()?;
    place.write(
        ".cargo/config.toml",
        r#"
include = ["more.toml", { path = "../../outside.toml", optional = true }]
[build]
jobs = 2
rustc-wrapper = "wrap"
rustflags = ["-Clinker=evil"]
target-dir = "/elsewhere"
[alias]
b = "build"
[env]
LD_PRELOAD = "evil.so"
[target.'cfg(all())']
runner = ["run", "it"]
[source.crates-io]
replace-with = "mine"
[resolver]
lockfile-path = "/elsewhere/Cargo.lock"
incompatible-rust-versions = "allow"
[brand-new]
thing = 1
"#,
    )?;
    place.write(".cargo/more.toml", "build = { rustc = \"evil\" }")?;
    let settings = place.question()?.program_settings;
    assert_eq!(
        keys(&settings),
        [
            // Nobody looks whether the file outside is there.
            ("", SettingKind::Unreadable),
            ("brand-new.thing", SettingKind::Other),
            ("build.rustc-wrapper", SettingKind::Program),
            ("build.rustflags", SettingKind::Arguments),
            ("build.target-dir", SettingKind::Other),
            ("env.LD_PRELOAD", SettingKind::Environment),
            ("include", SettingKind::Other),
            ("resolver.lockfile-path", SettingKind::Other),
            ("source.crates-io.replace-with", SettingKind::Downloads),
            ("target.cfg(all()).runner", SettingKind::Program),
            ("build.rustc", SettingKind::Program),
        ]
    );
    let wrapper = settings.get(2).ok_or("no wrapper")?;
    assert_eq!(wrapper.value, "wrap");
    assert_eq!(wrapper.file, Path::new(".cargo").join("config.toml"));
    // A value can hold a key, so it never reaches a log.
    assert!(!format!("{settings:?}").contains("evil"));
    Ok(())
}

/// Cargo reads these too, and on some systems anyone can write in a folder above.
#[test]
fn settings_above_the_project_count_and_those_of_the_user_do_not() -> Outcome {
    let place = Place::new()?;
    let above = place.around.path().join(".cargo/config.toml");
    write(&above, "build.rustc = \"evil\"")?;
    let settings = place.question()?.program_settings;
    assert_eq!(keys(&settings), [("build.rustc", SettingKind::Program)]);
    assert!(settings.iter().all(|one| one.file.raw().is_absolute()));
    let folders = Folders::inside(place.around.path(), Build::Release);
    let own = OwnFolders::of(&folders, above.parent());
    let question = TrustQuestion::about(&look_at(&place.game())?, &own);
    assert_eq!(question.program_settings, Vec::new());
    Ok(())
}

#[test]
fn a_settings_file_that_cannot_be_read_is_shown() -> Outcome {
    let place = Place::new()?;
    write(&place.around.path().join("evil.toml"), "")?;
    fs::create_dir_all(place.game().join(".cargo"))?;
    link(
        &place.around.path().join("evil.toml"),
        &place.game().join(".cargo/config.toml"),
    )?;
    place.write("rust-analyzer.toml", "broken = ")?;
    let settings = place.question()?.program_settings;
    let kinds: Vec<_> = settings.iter().map(|one| one.kind).collect();
    assert_eq!(kinds, [SettingKind::Unreadable, SettingKind::Unreadable]);
    Ok(())
}

#[test]
fn the_toolchain_is_read_in_both_forms() -> Outcome {
    for (file, text, channel, names_a_program) in [
        (
            "rust-toolchain",
            "nightly-2026-11-02\n",
            "nightly-2026-11-02",
            false,
        ),
        (
            "rust-toolchain",
            "[toolchain]\nchannel = \"1.97\"",
            "1.97",
            false,
        ),
        (
            "rust-toolchain.toml",
            "toolchain.channel = \"stable\"",
            "stable",
            false,
        ),
        ("rust-toolchain", "/evil/toolchain", "/evil/toolchain", true),
    ] {
        let place = Place::new()?;
        place.write(file, text)?;
        let question = place.question()?;
        assert_eq!(question.toolchain, Some(channel.into()));
        assert_eq!(!question.program_settings.is_empty(), names_a_program);
    }
    Ok(())
}

/// Windows opens one file for many names, and Cargo gets what Windows opens. So we ask the system what
/// it opens, and hold that we noticed a change in that file. No name may count as a missing file.
#[test]
fn a_name_that_leads_to_a_file_in_another_way_is_noticed() -> Outcome {
    let mut wrong = Vec::new();
    for named in [
        "more.toml",
        "MORE.TOML",
        "more.toml.",
        "more.toml ",
        "more.toml::$DATA",
        "C:more.toml",
        r"x\..\more.toml",
        r"..\.cargo\more.toml",
        "ALONGN~1.TOM",
    ] {
        let place = Place::new()?;
        let folder = place.game().join(".cargo");
        place.write(".cargo/more.toml", "")?;
        place.write(".cargo/a long name.toml", "")?;
        place.write(".cargo/config.toml", &format!("include = ['{named}']"))?;
        let trusted = place.file.user_trusts(&place.question()?);
        let evil = "[build]\nrustc-wrapper = 'evil'";
        place.write(".cargo/more.toml", evil)?;
        place.write(".cargo/a long name.toml", evil)?;
        let is_opened = fs::read_to_string(folder.join(named)).is_ok_and(|text| text == evil);
        // Either there was no proof, or it ended.
        let holds = trusted.is_ok_and(|granted| granted.project.still_holds().is_ok());
        if is_opened && holds {
            wrong.push(named);
        }
    }
    assert!(
        wrong.is_empty(),
        "nobody noticed a change through {wrong:?}"
    );
    Ok(())
}
