// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The files that remember where the panels were (DSK-7).

use std::fs;
use std::path::Path;

use wrensmith_project::layout::{Layout, LayoutError, LayoutFiles, LayoutOwner, NamedLayout};
use wrensmith_project::{Build, ChangeError, Folders, ProjectRoot};

use crate::{Outcome, waits_for_another_process};

/// The format of version 1, as people have it on their computers. Never change this text.
const FIRST_VERSION: &str = r#"version = 1
name = "My layout"
panels = '{"center":"island"}'
"#;

/// The same for the layouts with a name.
const FIRST_NAMED: &str = r#"version = 1

[[layout]]
name = "Écran 2"
panels = "b"

[[layout]]
name = "Code"
panels = "a"
"#;

fn files(around: &Path) -> LayoutFiles {
    LayoutFiles::new(&Folders::inside(around, Build::Release))
}

fn layout(panels: &str) -> Layout {
    Layout {
        name: None,
        panels: panels.to_owned(),
    }
}

fn named(name: &str, panels: &str) -> NamedLayout {
    NamedLayout {
        name: name.to_owned(),
        panels: panels.to_owned(),
    }
}

#[test]
fn the_first_version_of_the_files_is_read_and_written() -> Outcome {
    let around = tempfile::tempdir()?;
    let files = files(around.path());
    let layout = Layout {
        name: Some("My layout".to_owned()),
        panels: r#"{"center":"island"}"#.to_owned(),
    };
    files.save(&LayoutOwner::App, &layout)?;
    let path = around.path().join("data/layouts/app.toml");
    assert_eq!(fs::read_to_string(&path)?, FIRST_VERSION);
    assert_eq!(files.read(&LayoutOwner::App)?, Some(layout));

    files.save_named(&named("Écran 2", "b"))?;
    files.save_named(&named("Code", "a"))?;
    let path = around.path().join("data/layouts.toml");
    assert_eq!(fs::read_to_string(&path)?, FIRST_NAMED);
    assert_eq!(
        files.read_named()?,
        [named("Code", "a"), named("Écran 2", "b")]
    );
    Ok(())
}

#[test]
fn each_project_has_its_own_layout_and_a_damaged_one_costs_only_itself() -> Outcome {
    let around = tempfile::tempdir()?;
    let files = files(around.path());
    let mut owners = vec![LayoutOwner::App];
    for name in ["one", "two"] {
        let folder = around.path().join(name);
        fs::create_dir_all(&folder)?;
        owners.push(LayoutOwner::Project(ProjectRoot::open(folder)?));
    }
    for (index, owner) in owners.iter().enumerate() {
        assert_eq!(files.read(owner)?, None);
        files.save(owner, &layout(&index.to_string()))?;
    }
    for (index, owner) in owners.iter().enumerate() {
        assert_eq!(files.read(owner)?, Some(layout(&index.to_string())));
    }
    let folder = around.path().join("data/layouts");
    let mut names = Vec::new();
    for file in fs::read_dir(&folder)? {
        names.push(file?.file_name().into_string().unwrap_or_default());
    }
    names.sort();
    assert_eq!(names.len(), 3);
    assert!(names[1].starts_with("one-") && names[2].starts_with("two-"));
    // The file says which project it belongs to, so that a person can find it.
    let text = fs::read_to_string(folder.join(&names[1]))?;
    assert!(text.contains("project = "), "{text}");

    fs::write(folder.join(&names[1]), "[[[")?;
    assert!(matches!(
        files.read(&owners[1]),
        Err(LayoutError::Broken { .. })
    ));
    assert_eq!(files.read(&owners[2])?, Some(layout("2")));
    let changed = files.save(&owners[1], &layout("again"))?;
    let kept = changed.set_aside.ok_or("the broken file is gone")?;
    assert_eq!(fs::read_to_string(kept)?, "[[[");
    assert_eq!(files.read(&owners[1])?, Some(layout("again")));
    Ok(())
}

#[test]
fn a_file_without_panels_is_broken_and_is_copied_first() -> Outcome {
    let around = tempfile::tempdir()?;
    let files = files(around.path());
    let folder = around.path().join("data/layouts");
    fs::create_dir_all(&folder)?;
    for (number, text) in ["", "version = 1\n", "panels = 3\n", "panels = { a = 1 }\n"]
        .into_iter()
        .enumerate()
    {
        fs::write(folder.join("app.toml"), text)?;
        let read = files.read(&LayoutOwner::App);
        assert!(matches!(read, Err(LayoutError::Broken { .. })), "{text}");
        let changed = files.save(&LayoutOwner::App, &layout("new"))?;
        let kept = changed.set_aside.ok_or("nothing was copied")?;
        assert!(kept.ends_with(format!("app.broken-{}.toml", number + 1)));
        assert_eq!(fs::read_to_string(kept)?, text);
    }
    Ok(())
}

/// Only the interface knows whether it can use the panels.
#[test]
fn what_the_interface_cannot_use_is_copied_when_it_says_so() -> Outcome {
    let around = tempfile::tempdir()?;
    let files = files(around.path());
    assert_eq!(
        files.replace(&LayoutOwner::App, &layout("{"))?.set_aside,
        None
    );
    let kept = files.replace(&LayoutOwner::App, &layout("new"))?.set_aside;
    assert!(fs::read_to_string(kept.ok_or("no copy")?)?.contains('{'));
    assert_eq!(files.read(&LayoutOwner::App)?, Some(layout("new")));
    files.save_named(&named("Code", "a"))?;
    files.save_named(&named("Mine", "{"))?;
    let kept = files.replace_named(&named("Mine", "b"))?.set_aside;
    assert!(fs::read_to_string(kept.ok_or("no copy")?)?.contains('{'));
    assert_eq!(
        files.read_named()?,
        [named("Code", "a"), named("Mine", "b")]
    );
    Ok(())
}

#[test]
fn a_file_of_a_newer_version_is_not_used_and_not_changed() -> Outcome {
    let around = tempfile::tempdir()?;
    let files = files(around.path());
    files.save(&LayoutOwner::App, &layout("old"))?;
    files.save_named(&named("Code", "a"))?;
    let newer = "version = 2\npanels = \"new\"\n";
    for name in ["layouts/app.toml", "layouts.toml"] {
        fs::write(around.path().join("data").join(name), newer)?;
    }
    let read = files.read(&LayoutOwner::App);
    assert!(matches!(read, Err(LayoutError::Newer { version: 2, .. })));
    let read = files.read_named();
    assert!(matches!(read, Err(LayoutError::Newer { version: 2, .. })));
    let saved = [
        files.save(&LayoutOwner::App, &layout("mine")),
        files.save_named(&named("Code", "mine")),
        files.remove_named("Code"),
    ];
    for saved in saved {
        assert!(matches!(saved, Err(ChangeError::Newer { found: 2, .. })));
    }
    for name in ["layouts/app.toml", "layouts.toml"] {
        assert_eq!(
            fs::read_to_string(around.path().join("data").join(name))?,
            newer
        );
    }
    Ok(())
}

#[test]
fn a_named_layout_is_replaced_and_removed_and_the_others_stay() -> Outcome {
    let around = tempfile::tempdir()?;
    let files = files(around.path());
    assert_eq!(files.read_named()?, []);
    files.remove_named("Code")?;
    for (name, panels) in [("Code", "a"), ("Small", "b"), ("Code", "c")] {
        files.save_named(&named(name, panels))?;
    }
    assert_eq!(
        files.read_named()?,
        [named("Code", "c"), named("Small", "b")]
    );
    files.remove_named("Code")?;
    assert_eq!(files.read_named()?, [named("Small", "b")]);
    Ok(())
}

#[test]
fn what_makes_no_sense_is_skipped_and_what_is_not_known_stays() -> Outcome {
    let around = tempfile::tempdir()?;
    let files = files(around.path());
    fs::create_dir_all(around.path().join("data/layouts"))?;
    let path = around.path().join("data/layouts.toml");
    let text = "version = 1\n[[layout]]\nname = 5\npanels = \"x\"\n[[layout]]\nname = \"Code\"\n\
                panels = \"a\"\ncolour = \"red\"\n[[layout]]\nname = \"Code\"\npanels = \"b\"\n";
    fs::write(&path, text)?;
    assert_eq!(files.read_named()?, [named("Code", "a")]);
    files.save_named(&named("Code", "c"))?;
    let text = fs::read_to_string(&path)?;
    assert!(text.contains("colour = \"red\"") && text.contains("name = 5"));

    let path = around.path().join("data/layouts/app.toml");
    fs::write(&path, "colour = \"red\"\nname = \"Code\"\npanels = \"a\"\n")?;
    files.save(&LayoutOwner::App, &layout("b"))?;
    let text = fs::read_to_string(&path)?;
    assert!(
        text.contains("colour = \"red\"") && !text.contains("Code"),
        "{text}"
    );
    Ok(())
}

#[test]
fn a_change_waits_for_another_process() -> Outcome {
    let around = tempfile::tempdir()?;
    let files = files(around.path());
    waits_for_another_process(around.path(), || {
        let saved = files.save(&LayoutOwner::App, &layout("mine"));
        assert!(saved.is_ok(), "{saved:?}");
    })
}
