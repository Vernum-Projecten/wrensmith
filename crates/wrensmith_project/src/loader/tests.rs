// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

#![expect(
    clippy::panic_in_result_fn,
    reason = "a failed assertion ends the test"
)]

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use semver::Version;
use tempfile::TempDir;

use super::{
    ByHand, CRATE, Library, LineKind, LoaderSource, PLUGIN, Proposal, REPOSITORY, TextChange, Wish,
    WriteProblem, library, propose,
};
use crate::look::{Found, Game, look_at};
use wrensmith_place::ProjectRoot;

type Outcome<T = ()> = Result<T, Box<dyn Error>>;

const MANIFEST: &str = "[package]
name = \"island\"
version = \"0.1.0\"

[dependencies]
bevy = \"0.20.1\" # the engine

[profile.dev]
opt-level = 1
";

const MAIN: &str = "use bevy::prelude::*;

fn main() {
    App::new()
        // The plugins of Bevy.
        .add_plugins(DefaultPlugins.set(WindowPlugin::default()))
        .add_systems(Startup, setup)
        .run();
}
";

struct Room {
    around: TempDir,
    root: ProjectRoot,
}

impl Room {
    fn with(manifest: &str, code: &[(&str, &str)]) -> Outcome<Self> {
        let around = tempfile::tempdir()?;
        fs::create_dir_all(around.path().join("src/bin"))?;
        fs::write(around.path().join("Cargo.toml"), manifest)?;
        for (file, text) in code {
            fs::write(around.path().join("src").join(file), text)?;
        }
        let root = ProjectRoot::open(around.path())?;
        Ok(Self { around, root })
    }

    fn game(&self) -> Outcome<Game> {
        match look_at(self.around.path())?.found {
            Found::Game(game) => Ok(*game),
            other => Err(format!("{other:?}").into()),
        }
    }

    fn propose(&self, wish: Wish) -> Outcome<Proposal> {
        Ok(propose(&self.root, &self.game()?, wish, &release())?)
    }

    fn read(&self, file: &str) -> Outcome<String> {
        Ok(fs::read_to_string(self.around.path().join(file))?)
    }
}

fn release() -> LoaderSource {
    LoaderSource::Release(Version::new(0, 3, 0))
}

#[test]
fn two_lines_come_and_go_and_leave_the_files_as_they_were() -> Outcome {
    for windows in [false, true] {
        let ending = |text: &str| {
            if windows {
                text.replace('\n', "\r\n")
            } else {
                text.to_owned()
            }
        };
        let (manifest, main) = (ending(MANIFEST), ending(MAIN));
        let room = Room::with(&manifest, &[("main.rs", &main)])?;
        let proposal = room.propose(Wish::Add)?;
        assert_eq!(room.read("Cargo.toml")?, manifest, "nothing is written yet");
        assert_eq!(proposal.by_hand, []);
        proposal.write(&room.root)?;
        let line = "wrensmith_loader = { git = \
                    \"https://github.com/Vernum-Projecten/wrensmith\", tag = \"v0.3.0\" }\n";
        let expected = MANIFEST.replace(
            "# the engine\n",
            &format!(
                "# the engine\n# Reads the scenes in `assets/`, until Bevy can do that itself.\n{line}"
            ),
        );
        assert_eq!(room.read("Cargo.toml")?, ending(&expected));
        let expected = MAIN.replace(
            "::default()))\n",
            &format!("::default()))\n        {PLUGIN}\n"),
        );
        assert_eq!(room.read("src/main.rs")?, ending(&expected));
        assert_eq!(room.propose(Wish::Add)?, Proposal::default());
        let proposal = room.propose(Wish::Remove)?;
        let files: Vec<&Path> = proposal
            .changes
            .iter()
            .map(|change| &*change.file)
            .collect();
        assert_eq!(files, [Path::new("src/main.rs"), Path::new("Cargo.toml")]);
        proposal.write(&room.root)?;
        assert_eq!(room.read("Cargo.toml")?, manifest);
        assert_eq!(room.read("src/main.rs")?, main);
        assert_eq!(room.propose(Wish::Remove)?, Proposal::default());
    }
    Ok(())
}

#[test]
fn a_call_within_a_line_gets_the_plugin_behind_it() -> Outcome {
    let main = "fn main() { let mut app = App::new(); app.add_plugins((Mine, DefaultPlugins)); }";
    let room = Room::with(MANIFEST, &[("main.rs", main)])?;
    room.propose(Wish::Add)?.write(&room.root)?;
    let expected = main.replace("Plugins));", &format!("Plugins)){PLUGIN};"));
    assert_eq!(room.read("src/main.rs")?, expected);
    room.propose(Wish::Remove)?.write(&room.root)?;
    assert_eq!(room.read("src/main.rs")?, main);
    Ok(())
}

#[test]
fn code_that_is_not_clear_is_left_to_the_person() -> Outcome {
    let twice = "fn a() { App::new().add_plugins(DefaultPlugins); }
                 fn main() { App::new().add_plugins(DefaultPlugins); }";
    let hidden = "// .add_plugins(DefaultPlugins)
                  const A: &str = \".add_plugins(DefaultPlugins)\"; fn main() { start::run() }";
    let deep = format!(
        "fn main() {{ {}{} }}",
        "(".repeat(200_000),
        ")".repeat(200_000)
    );
    // The places behind this mark are counted without it.
    let marked = format!("\u{feff}{MAIN}");
    for main in [twice, hidden, "fn main( {", &deep, &marked] {
        let room = Room::with(MANIFEST, &[("main.rs", main)])?;
        let proposal = room.propose(Wish::Add)?;
        assert_eq!(proposal.by_hand, [ByHand::AddPlugin]);
        assert_eq!(proposal.changes.len(), 1, "only the `Cargo.toml`");
    }
    // The start of the game can also stand in its library.
    let room = Room::with(
        MANIFEST,
        &[
            ("main.rs", "fn main() { island::run() }"),
            (
                "lib.rs",
                "pub fn run() { App::new().add_plugins(DefaultPlugins).run(); }",
            ),
            ("other.rs", twice),
        ],
    )?;
    let proposal = room.propose(Wish::Add)?;
    assert_eq!(proposal.changes[1].file, PathBuf::from("src/lib.rs"));
    Ok(())
}

#[test]
fn the_library_stays_while_other_code_names_it() -> Outcome {
    let own = "use wrensmith_loader::BsnPlugin; fn plugins() -> impl PluginGroup { BsnPlugin }";
    let manifest = MANIFEST.replace("# the engine\n", "\nwrensmith_loader = \"0.20\"\n");
    let main = MAIN.replace(
        "        .add_systems",
        &format!("        {PLUGIN}\n        .add_systems"),
    );
    let room = Room::with(&manifest, &[("main.rs", &main), ("own.rs", own)])?;
    let proposal = room.propose(Wish::Remove)?;
    let left = ByHand::RemovePlugin(vec![PathBuf::from("src/own.rs")]);
    assert_eq!(proposal.by_hand, [left]);
    assert_eq!(proposal.changes.len(), 1);
    assert_eq!(proposal.changes[0].after, MAIN);
    Ok(())
}

#[test]
fn only_a_library_from_us_gets_another_version() -> Outcome {
    let with = |line: &str| MANIFEST.replace("[profile", &format!("{line}\n\n[profile"));
    let old = with(
        "wrensmith_loader = { git = \"https://github.com/Vernum-Projecten/wrensmith\", tag = \"v0.2.0\" }",
    );
    let code = [("main.rs", "fn main() { wrensmith_loader::BsnPlugin; }")];
    let room = Room::with(&old, &code)?;
    let proposal = room.propose(Wish::Add)?;
    assert_eq!(proposal.changes[0].after, old.replace("v0.2.0", "v0.3.0"));
    for own in [
        "wrensmith_loader = { path = \"../loader\" }",
        "wrensmith_loader.workspace = true",
        "wrensmith_loader = { git = \"https://example.com/fork\" }",
    ] {
        let room = Room::with(&with(own), &code)?;
        assert_eq!(room.propose(Wish::Add)?, Proposal::default(), "{own}");
    }
    Ok(())
}

#[test]
fn every_way_to_write_the_dependencies_gets_the_line() -> Outcome {
    for dependencies in [
        "[dependencies.bevy]\nversion = \"0.20.1\"\n",
        "[dependencies]\nbevy.version = \"0.20.1\"",
        "[target.'cfg(unix)'.dependencies]\nbevy = \"0.20.1\"\n",
    ] {
        let manifest = format!("[package]\nname = \"island\"\n\n{dependencies}");
        let room = Room::with(&manifest, &[("main.rs", MAIN)])?;
        room.propose(Wish::Add)?.write(&room.root)?;
        let new = room.read("Cargo.toml")?;
        let read: toml_edit::DocumentMut = new.parse()?;
        assert!(
            read["dependencies"]["wrensmith_loader"]["git"].is_str(),
            "{new}"
        );
        assert_eq!(room.game()?.name, "island");
    }
    let inline = "dependencies = { bevy = \"0.20.1\" }\n[package]\nname = \"island\"\n";
    let room = Room::with(inline, &[("main.rs", MAIN)])?;
    room.propose(Wish::Add)?.write(&room.root)?;
    let read: toml_edit::DocumentMut = room.read("Cargo.toml")?.parse()?;
    assert!(read["dependencies"]["wrensmith_loader"]["tag"].is_str());
    Ok(())
}

#[test]
fn a_file_that_changed_in_the_meantime_stays() -> Outcome {
    let room = Room::with(MANIFEST, &[("main.rs", MAIN)])?;
    let proposal = room.propose(Wish::Add)?;
    fs::write(room.around.path().join("src/main.rs"), "fn main() {}")?;
    let Err(error) = proposal.write(&room.root) else {
        return Err("it was written".into());
    };
    assert!(matches!(error.reason, WriteProblem::Changed));
    assert_eq!(error.file, PathBuf::from("src/main.rs"));
    assert_eq!(error.written, Vec::<PathBuf>::new());
    assert_eq!(room.read("Cargo.toml")?, MANIFEST, "nothing was written");
    Ok(())
}

#[test]
fn the_bevy_of_a_game_says_what_it_needs() -> Outcome {
    for (version, wish) in [
        ("0.19.0", None),
        ("0.20.1", Some(Wish::Add)),
        ("0.21.0", Some(Wish::Remove)),
        ("1.0.0", Some(Wish::Remove)),
        ("*", None),
    ] {
        let room = Room::with(&MANIFEST.replace("0.20.1", version), &[("main.rs", MAIN)])?;
        assert_eq!(Wish::of(&room.game()?), wish, "{version}");
    }
    Ok(())
}

/// What a person writes who adds the line by hand, and what is left of it.
#[test]
fn the_whole_statement_goes_or_it_is_left_to_the_person() -> Outcome {
    let around = |body: &str| {
        format!(
            "use bevy::prelude::*;\n\nfn main() {{\n    let mut app = App::new();\n{body}    app.run();\n}}\n"
        )
    };
    let line = "    app.add_plugins(wrensmith_loader::BsnPlugin);\n";
    for (body, left) in [
        (line.to_owned(), Some(String::new())),
        (
            format!("    // Reads the scenes.\n{line}"),
            Some("    // Reads the scenes.\n".to_owned()),
        ),
        (
            "    app.add_plugins(DefaultPlugins); app.add_plugins(wrensmith_loader::BsnPlugin);\n".to_owned(),
            Some("    app.add_plugins(DefaultPlugins); \n".to_owned()),
        ),
        (
            "    app\n        .add_plugins(DefaultPlugins)\n        // Reads the scenes.\n        .add_plugins(wrensmith_loader::BsnPlugin)\n        .add_systems(Startup, setup);\n".to_owned(),
            Some("    app\n        .add_plugins(DefaultPlugins)\n        // Reads the scenes.\n        .add_systems(Startup, setup);\n".to_owned()),
        ),
        // The `;` would become a part of the comment.
        (
            "    app\n        .add_plugins(DefaultPlugins)\n        // Reads the scenes.\n        .add_plugins(wrensmith_loader::BsnPlugin);\n".to_owned(),
            None,
        ),
        (format!("    #[cfg(feature = \"scenes\")]\n{line}"), None),
        (
            "    let app = app.add_plugins(wrensmith_loader::BsnPlugin);\n".to_owned(),
            None,
        ),
    ] {
        let room = Room::with(MANIFEST, &[("main.rs", &around(&body))])?;
        room.propose(Wish::Add)?.write(&room.root)?;
        let proposal = room.propose(Wish::Remove)?;
        proposal.write(&room.root)?;
        let by_hand = ByHand::RemovePlugin(vec![Path::new("src").join("main.rs")]);
        if let Some(left) = left {
            assert_eq!(proposal.by_hand, [], "{body}");
            assert_eq!(room.read("src/main.rs")?, around(&left));
            assert_eq!(room.read("Cargo.toml")?, MANIFEST);
        } else {
            assert_eq!(proposal.by_hand, [by_hand], "{body}");
            assert_eq!(room.read("src/main.rs")?, around(&body));
            // Without it the code would not build.
            assert!(room.read("Cargo.toml")?.contains("wrensmith_loader"));
        }
    }
    Ok(())
}

/// The first place that looks right is in a tool or in a test, and the game starts elsewhere.
#[test]
fn the_plugin_goes_into_no_other_program() -> Outcome {
    let game = "fn main() {\n    App::new().add_plugins(plugins::all()).run();\n}\n";
    let tool = "fn main() {\n    App::new().add_plugins(DefaultPlugins).run();\n}\n";
    let test = "#[cfg(test)]\nmod tests {\n    #[test]\n    fn a() {\n        App::new().add_plugins(DefaultPlugins);\n    }\n}\n";
    let own_test = "#[test]\nfn a() {\n    App::new().add_plugins(DefaultPlugins);\n}\n";
    let whole = format!("#![cfg(test)]\n{tool}");
    for code in [
        &[("main.rs", game), ("bin/tool.rs", tool)][..],
        &[("main.rs", game), ("plugins.rs", tool)],
        &[("main.rs", &format!("{game}{test}"))],
        &[("main.rs", &format!("{game}{own_test}"))],
        &[("main.rs", &whole)],
    ] {
        let room = Room::with(MANIFEST, code)?;
        let proposal = room.propose(Wish::Add)?;
        assert_eq!(proposal.by_hand, [ByHand::AddPlugin], "{code:?}");
        assert_eq!(proposal.changes.len(), 1, "only the manifest: {code:?}");
    }
    // A test before the game does not hide it.
    let code = format!("{test}{tool}");
    let room = Room::with(MANIFEST, &[("main.rs", &code)])?;
    let proposal = room.propose(Wish::Add)?;
    assert_eq!(proposal.by_hand, []);
    let after = &proposal.changes.last().ok_or("a change")?.after;
    assert!(after.starts_with(test) && after.contains(PLUGIN), "{after}");
    Ok(())
}

#[test]
fn a_manifest_is_the_same_after_both_ways() -> Outcome {
    let package = "[package]\nname = \"island\"\nversion = \"0.1.0\"\n";
    for manifest in [
        format!("{package}\n[dependencies.bevy]\nversion = \"0.20.1\"\n"),
        format!("{package}\n[dependencies]\nbevy = \"0.20.1\""),
        format!("{package}\n[dependencies]\nbevy = \"0.20.1\"").replace('\n', "\r\n"),
    ] {
        let room = Room::with(&manifest, &[("main.rs", MAIN)])?;
        room.propose(Wish::Add)?.write(&room.root)?;
        assert_ne!(room.read("Cargo.toml")?, manifest);
        room.propose(Wish::Remove)?.write(&room.root)?;
        assert_eq!(room.read("Cargo.toml")?, manifest);
        assert_eq!(room.read("src/main.rs")?, MAIN);
    }
    Ok(())
}

#[test]
fn a_library_with_another_name_is_found() -> Outcome {
    // The version of the person stays, also when the library comes from us.
    let ours = format!("git = \"{REPOSITORY}\"\ntag = \"v0.0.1\"");
    for from in ["version = \"1\"", &*ours] {
        let own = format!(
            "{MANIFEST}\n[dependencies.my-scenes]\npackage = \"wrensmith_loader\"\n{from}\n"
        );
        let room = Room::with(&own, &[("main.rs", MAIN)])?;
        let proposal = room.propose(Wish::Add)?;
        assert_eq!(proposal.changes.len(), 1, "the manifest has it already");
        proposal.write(&room.root)?;
        assert!(
            room.read("src/main.rs")?
                .contains(".add_plugins(my_scenes::BsnPlugin)")
        );
        assert_eq!(room.propose(Wish::Add)?, Proposal::default());
        room.propose(Wish::Remove)?.write(&room.root)?;
        assert_eq!(room.read("src/main.rs")?, MAIN);
        assert!(!room.read("Cargo.toml")?.contains("wrensmith_loader"));
    }
    Ok(())
}

fn with_library(line: &str) -> String {
    MANIFEST.replace("\n[profile", &format!("{line}\n\n[profile"))
}

#[test]
fn only_the_version_changes_and_the_rest_of_the_line_stays() -> Outcome {
    for line in [
        format!(
            "wrensmith_loader = {{ git = \"{REPOSITORY}\", tag = \"v0.1.0\", features = [\"models\"] }} # ours"
        ),
        format!("wrensmith_loader = {{ tag = 'v0.1.0' , git = \"{REPOSITORY}\" }}"),
        format!(
            "\n[dependencies.wrensmith_loader]\ngit = \"{REPOSITORY}\"\ntag = \"v0.1.0\" # since May\ndefault-features = false"
        ),
    ] {
        for ending in ["\n", "\r\n"] {
            let manifest = with_library(&line).replace('\n', ending);
            let room = Room::with(&manifest, &[("main.rs", MAIN)])?;
            let found = library(&room.root, &room.game()?, &release())?;
            let Library::Older { from, to, change } = found else {
                return Err(format!("{found:?}").into());
            };
            assert_eq!((from, to), (Version::new(0, 1, 0), Version::new(0, 3, 0)));
            assert_eq!(room.read("Cargo.toml")?, manifest, "nothing is written yet");
            let expected = manifest
                .replace("\"v0.1.0\"", "\"v0.3.0\"")
                .replace("'v0.1.0'", "\"v0.3.0\"");
            assert_eq!(change.after, expected);
            change.write(&room.root)?;
            let fits = library(&room.root, &room.game()?, &release())?;
            assert_eq!(fits, Library::Fits);
            change.back().write(&room.root)?;
            assert_eq!(room.read("Cargo.toml")?, manifest);
        }
    }
    Ok(())
}

#[test]
fn a_line_that_the_person_wrote_in_another_way_stays() -> Outcome {
    let ours = format!("git = \"{REPOSITORY}\"");
    for line in [
        "rand = \"0.9\"".to_owned(),
        "wrensmith_loader = \"0.1\"".to_owned(),
        "wrensmith_loader.workspace = true".to_owned(),
        "wrensmith_loader = { path = \"../loader\" }".to_owned(),
        "wrensmith_loader = { git = \"https://example.com/fork\", tag = \"v0.1.0\" }".to_owned(),
        format!("wrensmith_loader = {{ {ours} }}"),
        format!("wrensmith_loader = {{ {ours}, branch = \"main\" }}"),
        format!("wrensmith_loader = {{ {ours}, rev = \"6eaf41d\" }}"),
        format!("wrensmith_loader = {{ {ours}, tag = \"nightly\" }}"),
        format!("wrensmith_loader = {{ {ours}, tag = \"v0.3.0\" }}"),
        format!("scenes = {{ package = \"wrensmith_loader\", {ours}, tag = \"v0.1.0\" }}"),
    ] {
        let room = Room::with(&with_library(&line), &[("main.rs", MAIN)])?;
        let found = library(&room.root, &room.game()?, &release())?;
        let fits = line.contains("v0.3.0");
        let expected = if fits {
            Library::Fits
        } else {
            Library::Unknown
        };
        assert_eq!(found, expected, "{line}");
        if line.contains(CRATE) {
            let changes = room.propose(Wish::Add)?.changes;
            let mut files = changes.iter().map(|change| &*change.file);
            assert!(files.all(|file| file != Path::new("Cargo.toml")), "{line}");
        }
    }
    Ok(())
}

#[test]
fn a_library_from_a_newer_wrensmith_is_named_and_stays() -> Outcome {
    let line = format!("wrensmith_loader = {{ git = \"{REPOSITORY}\", tag = \"v0.4.0\" }}");
    let room = Room::with(&with_library(&line), &[("main.rs", MAIN)])?;
    let newer = Library::Newer {
        from: Version::new(0, 4, 0),
    };
    assert_eq!(library(&room.root, &room.game()?, &release())?, newer);
    // A Wrensmith that is no release has no version to compare.
    let found = library(&room.root, &room.game()?, &LoaderSource::Newest)?;
    assert_eq!(found, Library::Unknown);
    Ok(())
}

#[test]
fn a_change_is_shown_with_the_lines_around_it() {
    for (before, after, shown) in [
        (
            "a\nb\nc\nd\ne\nf\n",
            "a\nb\nc\nD\ne\nf\n",
            &[" 2 b", " 3 c", "-4 d", "+4 D", " 5 e", " 6 f"][..],
        ),
        ("a", "a\nb\n", &[" 1 a", "+2 b"]),
        ("a\na\n", "a\na\na\n", &[" 1 a", " 2 a", "+3 a"]),
        ("a\r\nb\r\n", "b\r\n", &["-1 a", " 1 b"]),
    ] {
        let change = TextChange {
            file: PathBuf::from("Cargo.toml"),
            before: before.to_owned(),
            after: after.to_owned(),
        };
        let lines = change.lines().into_iter().map(|line| {
            let sign = match line.kind {
                LineKind::Stays => ' ',
                LineKind::Goes => '-',
                LineKind::New => '+',
            };
            format!("{sign}{} {}", line.number, line.text)
        });
        assert_eq!(lines.collect::<Vec<_>>(), shown);
    }
}

/// Cargo takes only a version that the line asks for, also from a tag.
#[test]
fn a_version_beside_the_tag_changes_with_it() -> Outcome {
    let with = |tag: &str, version: &str| {
        let git = format!("git = \"{REPOSITORY}\"");
        with_library(&format!(
            "wrensmith_loader = {{ {git}, tag = \"{tag}\", version = \"{version}\" }}"
        ))
    };
    for (old, new) in [
        ("0.1.0", "0.3.0"),
        ("=0.1.0", "0.3.0"),
        ("0.1", "0.3.0"),
        // These take the new one too.
        ("*", "*"),
        (">=0.1", ">=0.1"),
    ] {
        let manifest = with("v0.1.0", old);
        let room = Room::with(&manifest, &[("main.rs", MAIN)])?;
        let found = library(&room.root, &room.game()?, &release())?;
        let Library::Older { change, .. } = found else {
            return Err(format!("{found:?}").into());
        };
        assert_eq!(change.after, with("v0.3.0", new));
        change.write(&room.root)?;
        change.back().write(&room.root)?;
        assert_eq!(room.read("Cargo.toml")?, manifest);
    }
    Ok(())
}
