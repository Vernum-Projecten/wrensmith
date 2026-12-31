// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What changed inside a file (GIT-1).

use std::fs;

use proptest::prelude::*;
use wrensmith_git::{
    Choice, ChosenLines, Content, FileChanges, LineEnd, LineOf, Problem, Repository,
};

use crate::support::{Answer, App, Game, file, new_commit, problem, quiet, time_is_over};

/// Looks at the changes of one file.
pub(crate) fn changes_of(
    repository: &Repository,
    name: &str,
) -> Result<FileChanges, Box<dyn std::error::Error>> {
    let state = repository.state(&quiet())?;
    let changes = repository.changes(&file(&state, name)?, &quiet());
    Ok(changes.map_err(|error| crate::support::told(&error))?)
}

/// Writes the lines of all parts, with their signs.
fn as_text(changes: &FileChanges) -> String {
    let Content::Text(parts) = &changes.content else {
        return format!("{:?}", changes.content);
    };
    let mut text = String::new();
    for line in parts.iter().flat_map(|part| &part.lines) {
        text.push(match line.of {
            LineOf::Both => ' ',
            LineOf::Old => '-',
            LineOf::New => '+',
        });
        text.push_str(line.text().raw());
        text.push('\n');
    }
    text
}

#[test]
fn each_kind_of_file_shows_its_changes() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    game.write("gone", "a\n")?;
    game.write("moved", "one\ntwo\nthree\nfour\n")?;
    game.write("windows", "a\r\nb\r\n")?;
    game.save("More")?;
    game.write("src/main.rs", "fn main() {\n    play();\n}\n")?;
    fs::remove_file(game.folder.join("gone"))?;
    fs::rename(game.folder.join("moved"), game.folder.join("there"))?;
    game.write("there", "one\ntwo\n3\nfour\n")?;
    game.write("windows", "a\r\nb\n")?;
    game.write("new", "first\nlast")?;
    game.write("empty", "")?;
    game.write("assets/rock.glb", b"glTF\0\x01\x02\x03\x04")?;
    game.write("assets/large.txt", "0123456789\n".repeat(1_000_000))?;
    let repository = game.open()?;
    let text = |name| changes_of(&repository, name).map(|changes| as_text(&changes));
    assert_eq!(
        text("src/main.rs")?,
        " fn main() {\n-    run();\n+    play();\n }\n"
    );
    assert_eq!(text("gone")?, "-a\n");
    assert_eq!(text("there")?, " one\n two\n-three\n+3\n four\n");
    assert_eq!(text("new")?, "+first\n+last\n");
    assert_eq!(text("empty")?, "");
    assert_eq!(changes_of(&repository, "gone")?.new, None);
    assert_eq!(changes_of(&repository, "new")?.old, None);

    // Two lines with the same text are different when they end in another way.
    assert_eq!(text("windows")?, " a\n-b\n+b\n");
    let Content::Text(parts) = changes_of(&repository, "windows")?.content else {
        return Err("no text".into());
    };
    let ends: Vec<LineEnd> = parts[0]
        .lines
        .iter()
        .map(wrensmith_git::Line::end)
        .collect();
    assert_eq!(ends, [LineEnd::CrLf, LineEnd::CrLf, LineEnd::Lf]);

    let Content::NoText(sizes) = changes_of(&repository, "assets/rock.glb")?.content else {
        return Err("a model is no text".into());
    };
    assert_eq!((sizes.old, sizes.new), (Some(7), Some(9)));
    let Content::TooLarge(sizes) = changes_of(&repository, "assets/large.txt")?.content else {
        return Err("this is too large".into());
    };
    assert_eq!((sizes.old, sizes.new), (None, Some(11_000_000)));
    Ok(())
}

#[cfg(unix)]
#[test]
fn rights_and_links_show_as_what_they_are() -> Answer {
    use std::os::unix::fs::{PermissionsExt as _, symlink};
    use wrensmith_git::FileKind;
    let app = App::new()?;
    let game = app.game()?;
    let main = game.folder.join("src/main.rs");
    fs::set_permissions(&main, fs::Permissions::from_mode(0o755))?;
    fs::remove_file(game.folder.join("wrensmith.toml"))?;
    symlink("src/main.rs", game.folder.join("wrensmith.toml"))?;
    symlink("/nowhere", game.folder.join("link"))?;
    let repository = game.open()?;
    let kinds = |name| {
        changes_of(&repository, name).map(|changes| {
            let kind =
                |version: Option<wrensmith_git::Version>| version.map(|version| version.kind);
            (kind(changes.old), kind(changes.new), changes.has_lines())
        })
    };
    let (file, program, link) = (FileKind::File, FileKind::Program, FileKind::Link);
    assert_eq!(kinds("src/main.rs")?, (Some(file), Some(program), false));
    assert_eq!(kinds("wrensmith.toml")?, (Some(file), Some(link), false));
    assert_eq!(kinds("link")?, (None, Some(link), false));
    Ok(())
}

/// Git LFS is only a filter to Git. This one writes the same notes.
#[test]
fn a_file_of_git_lfs_shows_its_size_and_no_note() -> Answer {
    let app = App::new()?;
    let note = |digit: &str, size: u32| {
        format!(
            "version https://git-lfs.github.com/spec/v1\\noid sha256:{}\\nsize {size}\\n",
            digit.repeat(64)
        )
    };
    let clean =
        |note: &str| format!("[filter \"lfs\"]\n\tclean = \"cat >/dev/null; printf '{note}'\"\n");
    let settings = fs::read_to_string(app.path("home/.gitconfig"))?;
    let with = |note: &str| {
        let filter = clean(note).replace("\\n", "\\\\n");
        fs::write(app.path("home/.gitconfig"), format!("{settings}{filter}"))
    };
    with(&note("a", 100))?;
    let game = app.game()?;
    game.write(
        ".gitattributes",
        "*.glb filter=lfs diff=lfs merge=lfs -text\n",
    )?;
    game.write("assets/rock.glb", "a rock")?;
    game.save("Use LFS")?;
    with(&note("b", 200))?;
    game.write("assets/rock.glb", "a larger rock")?;
    let repository = game.open()?;
    let changes = changes_of(&repository, "assets/rock.glb")?;
    assert!(!changes.has_lines());
    let Content::Lfs { old, new } = changes.content else {
        return Err(format!("{:?}", changes.content).into());
    };
    let sizes = [old, new].map(|note| note.map(|note| note.bytes));
    assert_eq!(sizes, [Some(100), Some(200)]);
    Ok(())
}

#[test]
fn a_file_that_does_not_differ_any_more_is_told() -> Answer {
    let app = App::new()?;
    let game = app.game()?;
    let before = game.read("src/main.rs")?;
    game.write("src/main.rs", "x")?;
    let repository = game.open()?;
    let changed = file(&repository.state(&quiet())?, "src/main.rs")?;
    game.write("src/main.rs", before)?;
    let looked = repository.changes(&changed, &quiet());
    assert!(matches!(problem(looked)?, Problem::ChangedMeanwhile(files) if files.len() == 1));
    Ok(())
}

/// Chooses lines of a file and commits them.
fn commit_lines(
    game: &Game<'_>,
    repository: &Repository,
    choose: impl Fn(&mut ChosenLines),
) -> Answer {
    let changes = changes_of(repository, "file")?;
    let mut lines = ChosenLines::none_of(changes).ok_or("no lines")?;
    choose(&mut lines);
    let new = new_commit("Some lines", vec![Choice::Lines(lines)]);
    let committed = repository.commit(&new, &quiet());
    let committed = committed.map_err(|error| crate::support::told(&error))?;
    assert!(committed.left.is_none(), "{committed:?}");
    game.git(&["fsck", "--strict", "--no-dangling"])?;
    Ok(())
}

fn some_text() -> impl Strategy<Value = String> {
    let line = prop_oneof![
        "[ab]{0,2}",
        Just("--- a/file".to_owned()),
        Just("@@ -1 +1 @@".to_owned())
    ];
    let end = prop_oneof![4 => Just("\n"), 1 => Just("\r\n")];
    (prop::collection::vec((line, end), 0..14), any::<bool>()).prop_map(|(lines, has_end)| {
        let text: String = lines
            .iter()
            .flat_map(|(line, end)| [line.as_str(), end])
            .collect();
        if has_end {
            text
        } else {
            text.trim_end().to_owned()
        }
    })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 5, max_shrink_iters: 40, ..ProptestConfig::default() })]

    /// The parts come from the real Git here. All lines together are the new file, and any choice leaves the
    /// rest to be chosen later.
    #[test]
    fn chosen_lines_of_the_real_git_are_committed(
        old in some_text(),
        new in some_text(),
        picks in prop::collection::vec(any::<bool>(), 64),
    ) {
        if time_is_over() {
            return Ok(());
        }
        prop_assume!(old != new);
        let run = || -> Answer {
            let app = App::new()?;
            let game = app.game()?;
            game.write("file", &old)?;
            game.save("Old")?;
            game.write("file", &new)?;
            let repository = game.open()?;
            let mut picks = picks.iter();
            let picks: Vec<(usize, usize)> = {
                let Content::Text(parts) = changes_of(&repository, "file")?.content else {
                    return Err("no text".into());
                };
                let places = parts.iter().enumerate();
                let places = places.flat_map(|(part, found)| (0..found.lines.len()).map(move |line| (part, line)));
                places.filter(|_| picks.next() == Some(&true)).collect()
            };
            let mut has_some = false;
            let changes = changes_of(&repository, "file")?;
            if let Some(mut lines) = ChosenLines::none_of(changes) {
                for (part, line) in &picks {
                    lines.choose_line(*part, *line, true);
                    has_some |= lines.has(*part, *line);
                }
            }
            if has_some {
                commit_lines(&game, &repository, |lines| {
                    for (part, line) in &picks {
                        lines.choose_line(*part, *line, true);
                    }
                })?;
            }
            assert_eq!(fs::read_to_string(game.folder.join("file"))?, new);
            if !repository.state(&quiet())?.files.is_empty() {
                commit_lines(&game, &repository, |lines| {
                    let Content::Text(parts) = &lines.changes().content else { return };
                    for part in 0..parts.len() {
                        lines.choose_part(part, true);
                    }
                })?;
            }
            let state = repository.state(&quiet())?;
            assert!(state.files.is_empty(), "{:?}", crate::support::listed(&state));
            Ok(())
        };
        run().map_err(|error| TestCaseError::fail(error.to_string()))?;
    }
}
