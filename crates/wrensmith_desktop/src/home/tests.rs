// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

#![expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::{MAIN_SEPARATOR, Path, PathBuf};

use proptest::prelude::{ProptestConfig, any, prop_assert, proptest};
use wrensmith_project::{Build, Folders, Surroundings, System};

use super::HomeHider;

fn hider(homes: &[&str]) -> HomeHider {
    let homes: Vec<_> = homes.iter().map(PathBuf::from).collect();
    HomeHider::with_names(&homes)
}

#[test]
fn the_home_folder_becomes_a_tilde() {
    let hider = hider(&["/home/ann/"]);
    for (text, hidden) in [
        ("open /home/ann/game", "open ~/game"),
        ("/home/ann", "~"),
        ("in /home/ann. And /home/ann/x", "in ~. And ~/x"),
        ("/home/anna/game", "/home/anna/game"),
        ("/home/ann-old /home/ann_2", "/home/ann-old /home/ann_2"),
        ("//home//ann/x", "~/x"),
        ("nothing", "nothing"),
    ] {
        assert_eq!(hider.hide(text), hidden);
    }
}

#[test]
fn a_home_of_windows_is_found_in_each_spelling() {
    for home in [r"C:\Users\Ann", r"\\?\C:\Users\Ann", "C:/Users/Ann/"] {
        let hider = hider(&[home]);
        for (text, hidden) in [
            (r"C:\Users\Ann\game", r"~\game"),
            (r"c:\users\ANN\game", r"~\game"),
            (r#""C:\\Users\\ann\\game""#, r#""~\\game""#),
            ("C:/Users/ann/game", "~/game"),
            (r"\\?\C:\Users\Ann\game", r"~\game"),
            (r"C:\Users\Anna", r"C:\Users\Anna"),
        ] {
            // A home such as `C:` is one name on other systems, which is enough here.
            assert_eq!(hider.hide(text), hidden, "{home}");
        }
    }
    let share = hider(&[r"\\?\UNC\server\people\ann"]);
    assert_eq!(share.hide(r"\\server\people\ann\x"), r"~\x");
}

#[test]
fn capitals_of_other_letters_do_not_matter() {
    assert_eq!(hider(&["/Users/Zoë"]).hide("/users/ZOË/x"), "~/x");
}

#[test]
fn a_home_without_a_name_hides_nothing() {
    assert_eq!(hider(&["/", ""]).hide("/usr/lib"), "/usr/lib");
    assert_eq!(HomeHider::default().hide("/usr/lib"), "/usr/lib");
}

#[cfg(unix)]
fn link(to: &Path, at: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(to, at)
}

#[cfg(windows)]
fn link(to: &Path, at: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_dir(to, at)
}

#[test]
fn a_home_that_is_a_link_is_hidden_under_all_its_names() -> Result<(), Box<dyn Error>> {
    let around = tempfile::tempdir()?;
    let real = around.path().canonicalize()?.join("disk/someone");
    fs::create_dir_all(real.join("temporary"))?;
    let home = around.path().join("home-someone");
    link(&real, &home)?;
    // As a short name of Windows: another way to the same home, seen in one folder only.
    let short = around.path().join("SOMEON~1");
    link(&real, &short)?;
    let folders = Folders::find(
        Build::Release,
        &Surroundings {
            system: System::current(),
            home: Some(home.clone()),
            temporary: short.join("temporary"),
            variables: BTreeMap::new(),
        },
    )?;
    let hider = HomeHider::new(&folders);
    for name in [&home, &real, &short] {
        let hidden = hider.hide(&name.join("game").display().to_string());
        assert!(
            hidden.ends_with(&format!("~{MAIN_SEPARATOR}game")),
            "{hidden}"
        );
        assert!(!hidden.to_lowercase().contains("someon"), "{hidden}");
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn no_text_keeps_the_home(before in any::<String>(), after in "[ /.,:;\n]?") {
        let hider = hider(&["/home/ann", "/disk/ann"]);
        for home in ["/home/ann", "/HOME/Ann", "\\\\disk\\ann"] {
            let hidden = hider.hide(&format!("{before}{home}{after}")).to_lowercase();
            prop_assert!(!hidden.contains("ann") || before.to_lowercase().contains("ann"));
        }
        prop_assert!(hider.hide(&before).len() <= before.len());
    }
}

#[test]
fn what_windows_writes_before_a_resolved_path_goes_too() {
    let local = HomeHider::with_names(&[PathBuf::from(r"C:\Users\Ann")]);
    assert_eq!(local.hide(r"in \\?\C:\Users\Ann\game"), r"in ~\game");
    assert_eq!(local.hide(r"in \\?\D:\game"), r"in \\?\D:\game");
    let shared = HomeHider::with_names(&[PathBuf::from(r"\\?\UNC\server\homes\Ann")]);
    assert_eq!(shared.hide(r"\\?\UNC\server\homes\Ann\game"), r"~\game");
}

#[cfg(unix)]
#[test]
fn a_link_to_another_depth_of_the_home_hides_nothing_else() -> Result<(), Box<dyn Error>> {
    let around = tempfile::tempdir()?;
    let around = around.path().canonicalize()?;
    let home = around.join("people/ann");
    fs::create_dir_all(home.join("dotfiles/config"))?;
    std::os::unix::fs::symlink("dotfiles/config", home.join(".config"))?;
    let real = home.canonicalize()?;
    // Two steps up from the link would be the folder of all people.
    let found = super::other_name(&home.join(".config"), &real);
    assert_eq!(found, Some(home));
    Ok(())
}
