// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A path of a project never leads out of it (threat T-10).

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use proptest::prelude::{ProptestConfig, any, prop, prop_assert, proptest};
use tempfile::TempDir;
use wrensmith_project::{PathError, ProjectRoot};

type Outcome = Result<(), Box<dyn Error>>;

/// A project folder with a secret file beside it.
fn project() -> Result<(TempDir, ProjectRoot), Box<dyn Error>> {
    let around = tempfile::tempdir()?;
    fs::create_dir_all(around.path().join("game/src"))?;
    fs::write(around.path().join("game/src/main.rs"), "fn main() {}")?;
    fs::write(around.path().join("secret.txt"), "not yours")?;
    let root = ProjectRoot::open(around.path().join("game"))?;
    Ok((around, root))
}

#[cfg(unix)]
fn link(to: &Path, at: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(to, at)
}

#[cfg(windows)]
fn link(to: &Path, at: &Path) -> std::io::Result<()> {
    if to.is_dir() {
        std::os::windows::fs::symlink_dir(to, at)
    } else {
        std::os::windows::fs::symlink_file(to, at)
    }
}

#[test]
fn finds_a_file_that_exists() -> Outcome {
    let (_around, root) = project()?;
    let path = root.resolve("src/main.rs")?;
    assert_eq!(path.relative(), Path::new("src").join("main.rs"));
    assert_eq!(fs::read_to_string(path.absolute())?, "fn main() {}");
    Ok(())
}

#[test]
fn accepts_a_file_that_does_not_exist_yet() -> Outcome {
    let (_around, root) = project()?;
    let path = root.resolve("assets/new/tree.glb")?;
    assert!(path.absolute().starts_with(root.folder()));
    Ok(())
}

#[test]
fn accepts_an_absolute_path_inside_the_project() -> Outcome {
    let (_around, root) = project()?;
    let path = root.resolve(root.folder().join("src"))?;
    assert_eq!(path.relative(), Path::new("src"));
    Ok(())
}

#[test]
fn refuses_to_go_up() -> Outcome {
    let (_around, root) = project()?;
    for path in [
        "../secret.txt",
        "src/../../secret.txt",
        "src/../src/main.rs",
    ] {
        assert!(
            matches!(root.resolve(path), Err(PathError::Outside(_))),
            "{path}"
        );
    }
    Ok(())
}

#[test]
fn refuses_an_absolute_path_elsewhere() -> Outcome {
    let (around, root) = project()?;
    let secret = around.path().join("secret.txt");
    assert!(matches!(root.resolve(secret), Err(PathError::Outside(_))));
    Ok(())
}

#[test]
fn refuses_a_neighbour_whose_name_starts_the_same() -> Outcome {
    let (around, root) = project()?;
    fs::create_dir_all(around.path().join("game-old"))?;
    let neighbour = around.path().join("game-old");
    assert!(matches!(
        root.resolve(neighbour),
        Err(PathError::Outside(_))
    ));
    Ok(())
}

#[test]
fn refuses_a_link_that_leads_out() -> Outcome {
    let (around, root) = project()?;
    link(
        &around.path().join("secret.txt"),
        &root.folder().join("notes.txt"),
    )?;
    link(around.path(), &root.folder().join("up"))?;
    for path in ["notes.txt", "up/secret.txt", "up/new.txt"] {
        assert!(
            matches!(root.resolve(path), Err(PathError::Outside(_))),
            "{path}"
        );
    }
    Ok(())
}

#[test]
fn refuses_a_link_to_nothing() -> Outcome {
    let (around, root) = project()?;
    link(
        &around.path().join("later.txt"),
        &root.folder().join("later"),
    )?;
    for path in ["later", "later/", "later/.", "./later//", "later/new.txt"] {
        assert!(
            matches!(root.resolve(path), Err(PathError::Outside(_))),
            "{path}"
        );
    }
    Ok(())
}

#[test]
fn follows_a_link_inside_the_project() -> Outcome {
    let (_around, root) = project()?;
    link(&root.folder().join("src"), &root.folder().join("code"))?;
    let path = root.resolve("code/main.rs")?;
    assert_eq!(path.relative(), Path::new("src").join("main.rs"));
    Ok(())
}

/// The folder is often opened through a link, such as `/tmp` on macOS.
#[test]
fn accepts_the_folder_as_it_was_opened() -> Outcome {
    let (around, _root) = project()?;
    let alias = around.path().join("alias");
    link(&around.path().join("game"), &alias)?;
    let root = ProjectRoot::open(&alias)?;
    let path = root.resolve(alias.join("src/main.rs"))?;
    assert_eq!(path.relative(), Path::new("src").join("main.rs"));
    Ok(())
}

#[cfg(windows)]
#[test]
fn refuses_what_only_windows_understands() -> Outcome {
    let (_around, root) = project()?;
    let hidden = format!(r"{}\missing\a/../../up/new.txt", root.folder().display());
    for path in [
        hidden.as_str(),
        r"\\host.invalid\share\x",
        "//host.invalid/share/x",
        r"\\.\pipe\x",
        r"\\?\UNC\host.invalid\share\x",
        "C:x",
        "D:",
        "src/main.rs:hidden",
    ] {
        assert!(
            matches!(root.resolve(path), Err(PathError::Outside(_))),
            "{path}"
        );
    }
    Ok(())
}

#[test]
fn says_what_is_wrong_with_a_project_folder() -> Outcome {
    let (around, _root) = project()?;
    let missing = ProjectRoot::open(around.path().join("gone"));
    assert!(matches!(missing, Err(PathError::Root { .. })));
    let file = ProjectRoot::open(around.path().join("secret.txt"));
    assert!(matches!(file, Err(PathError::NotAFolder(_))));
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::default() })]

    /// Whatever the text is, the answer is a refusal or a place inside the project.
    #[test]
    fn no_text_leads_out(parts in prop::collection::vec(prop::sample::select(vec!["..", ".", "src", "up", "later", "a b", "", "/", "\\", "é", "C:"]), 0..8), tail in any::<String>()) {
        let (around, root) = project().expect("a temporary folder");
        link(around.path(), &root.folder().join("up")).expect("a link out");
        link(&around.path().join("gone"), &root.folder().join("later")).expect("a link to nothing");
        let mut path = PathBuf::from(parts.join("/"));
        path.push(tail);
        if let Ok(found) = root.resolve(&path) {
            prop_assert!(found.absolute().starts_with(root.folder()));
            prop_assert!(found.relative().is_relative());
            prop_assert!(found.absolute() != root.folder().join("later"));
        }
    }
}
