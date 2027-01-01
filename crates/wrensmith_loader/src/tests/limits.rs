// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Scenes from somebody else that ask for too much, or for what is not theirs.

use super::*;
use crate::BsnLoaderError;

/// What a scene has that only wants to be large.
fn refused(files: &[(String, String)], first: &str) -> Result<String, Box<dyn std::error::Error>> {
    let files: Vec<(&str, &str)> = files.iter().map(|(a, b)| (&**a, &**b)).collect();
    Ok(Game::new(&files)?.refused(first)?)
}

#[test]
fn scenes_in_a_circle_are_refused() -> Answer {
    let files = [
        ("a.bsn", ":\"b.bsn\""),
        ("b.bsn", ":\"c.bsn\""),
        ("c.bsn", ":\"a.bsn\""),
    ];
    let mut game = Game::new(&files)?;
    let scene = game.load("a.bsn");
    game.until(|world| {
        let server = world.resource::<AssetServer>();
        matches!(server.load_state(&scene), LoadState::Failed(_))
    })?;
    let state = game
        .app
        .world()
        .resource::<AssetServer>()
        .load_state(&scene);
    assert!(format!("{state:?}").contains("Circle"), "{state:?}");
    // A person sees the path in the project, without the source that an editor has for it.
    let circle = BsnLoaderError::Circle("project-1://levels/b.bsn".into());
    assert_eq!(
        circle.to_string(),
        "the scene levels/b.bsn is inside itself"
    );
    Ok(())
}

#[test]
fn scenes_that_double_each_other_end_at_the_limit() -> Answer {
    let twice = |name: &str| scene(&format!("CHILDREN [ :\"{name}.bsn\" -- :\"{name}.bsn\" ]"));
    let mut files = vec![("0.bsn".to_owned(), "#Leaf".to_owned())];
    for at in 1..40 {
        files.push((format!("{at}.bsn"), twice(&(at - 1).to_string())));
    }
    let files: Vec<(&str, &str)> = files.iter().map(|(a, b)| (&**a, &**b)).collect();
    let mut game = Game::new(&files)?;
    let scene = game.load("39.bsn");
    game.until(|world| {
        let server = world.resource::<AssetServer>();
        matches!(server.load_state(&scene), LoadState::Failed(_))
    })?;
    Ok(())
}

#[test]
fn a_scene_in_a_scene_is_a_file_of_the_game() -> Answer {
    let outside = [
        "../outside.bsn",
        "a/../../outside.bsn",
        "/outside.bsn",
        "/dev/zero",
        "other://outside.bsn",
        "https://example.invalid/outside.bsn",
    ];
    for path in outside {
        let top = scene(&format!("#Top LAMP CHILDREN [ :\"{path}\" ]"));
        // The files in memory have it, so only our own check keeps it away.
        let mut game = Game::new(&[("a.bsn", &top), ("outside.bsn", "#Outside")])?;
        let entity = game.spawn("a.bsn")?;
        assert_eq!(game.get::<Lamp>(entity), Some(Lamp));
        assert_eq!(game.left_out("a.bsn"), [Why::Outside], "{path}");
        assert_eq!(named(game.app.world_mut(), "Outside"), None);
    }
    let top = ":\"tree.bsn#Label\"";
    let mut game = Game::new(&[("a.bsn", top), ("tree.bsn", "#Tree")])?;
    let _: Entity = game.spawn("a.bsn")?;
    assert_eq!(game.left_out("a.bsn"), [Why::PartOfAFile]);
    assert_eq!(named(game.app.world_mut(), "Tree"), None);
    Ok(())
}

#[test]
fn a_way_around_a_folder_leads_to_the_same_file() -> Answer {
    let top = "a/../tree.bsn";
    let mut game = Game::new(&[("a.bsn", &format!(":\"{top}\"")), ("tree.bsn", "#Tree")])?;
    let _: Entity = game.spawn("a.bsn")?;
    assert_eq!(game.left_out("a.bsn"), []);
    assert!(named(game.app.world_mut(), "Tree").is_some());
    Ok(())
}

/// Each file is small and has few brackets. Bevy calls itself for each thing in a thing, and ends the
/// program when that goes too deep.
#[test]
fn things_stand_only_so_deep_inside_each_other_over_all_files() -> Answer {
    let deep = |inside: &str| {
        let text = (0..100).fold(inside.to_owned(), |text, _| format!("CHILDREN [ {text} ]"));
        scene(&text)
    };
    let mut files = vec![("0.bsn".to_owned(), deep("#Leaf"))];
    for at in 1..3 {
        files.push((format!("{at}.bsn"), deep(&format!(":\"{}.bsn\"", at - 1))));
    }
    let why = refused(&files, "2.bsn")?;
    assert!(why.contains("Depth(256)"), "{why}");
    let files: Vec<(&str, &str)> = files.iter().map(|(a, b)| (&**a, &**b)).collect();
    let _: Entity = Game::new(&files)?.spawn("1.bsn")?;
    Ok(())
}

#[test]
fn a_long_row_of_scenes_is_no_circle() -> Answer {
    let mut files = vec![("0.bsn".to_owned(), "#Leaf".to_owned())];
    for at in 1..70 {
        files.push((format!("{at}.bsn"), format!(":\"{}.bsn\"", at - 1)));
    }
    let why = refused(&files, "69.bsn")?;
    assert!(why.contains("TooDeep(64)"), "{why}");
    let files: Vec<(&str, &str)> = files.iter().map(|(a, b)| (&**a, &**b)).collect();
    let _: Entity = Game::new(&files)?.spawn("63.bsn")?;
    Ok(())
}

/// Each use of a scene makes its own values, so a long text counts each time.
#[test]
fn a_long_text_counts_for_each_use() -> Answer {
    let long = "x".repeat(100_000);
    let text = scene(&format!("wrensmith_loader::tests::Sign(\"{long}\")"));
    let many = vec![":\"sign.bsn\""; 1000].join(" -- ");
    let files = [("a.bsn".to_owned(), many), ("sign.bsn".to_owned(), text)];
    let why = refused(&files, "a.bsn")?;
    assert!(why.contains("Bytes("), "{why}");
    // Every thing gets a copy of its name.
    for name in [
        format!("#{long}"),
        format!("bevy_ecs::name::Name(\"{long}\")"),
    ] {
        let many = vec![":\"sign.bsn\""; 1000].join(" -- ");
        let files = [("a.bsn".to_owned(), many), ("sign.bsn".to_owned(), name)];
        let why = refused(&files, "a.bsn")?;
        assert!(why.contains("Bytes("), "{why}");
    }
    Ok(())
}

/// Every use remembers each name that something can point to.
#[test]
fn many_names_of_one_thing_count_for_each_use() -> Answer {
    let many = vec![":\"names.bsn\""; 1001].join(" -- ");
    let names = "#A ".repeat(1000);
    let files = [("a.bsn".to_owned(), many), ("names.bsn".to_owned(), names)];
    let why = refused(&files, "a.bsn")?;
    assert!(why.contains("Parts("), "{why}");
    Ok(())
}

/// A short file that is used often can say the same wrong thing millions of times.
#[test]
fn a_fault_is_told_once_with_how_often_it_is_there() -> Answer {
    let sign = |fields: &str| scene(&format!("HOUSE {{ {fields} }}"));
    let many = vec![":\"b.bsn\""; 20].join(" -- ");
    let same = "a: 1, ".repeat(500);
    let mut game = Game::new(&[("a.bsn", &many), ("b.bsn", &sign(&same))])?;
    let _: Entity = game.spawn("a.bsn")?;
    let notes = game.notes("a.bsn");
    let [note] = &notes[..] else {
        return Err(format!("{} notes", notes.len()).into());
    };
    assert_eq!(note.times, 10_000);
    assert!(note.to_string().ends_with("(10000 times)"), "{note}");
    // Nobody reads thousands of different ones.
    let others: Vec<String> = (0..5000).map(|at| format!("a{at}: 1")).collect();
    let mut game = Game::new(&[("a.bsn", &many), ("b.bsn", &sign(&others.join(", ")))])?;
    let _: Entity = game.spawn("a.bsn")?;
    assert_eq!(game.notes("a.bsn").len(), 1000);
    Ok(())
}

/// The thing that a game makes around several ones stands in no file.
#[test]
fn several_things_at_the_top_may_be_as_deep_as_one() -> Answer {
    let deep = |count: usize| {
        let text = (0..count).fold("#Leaf".to_owned(), |text, _| format!("CHILDREN [ {text} ]"));
        scene(&text)
    };
    for (start, count, is_loaded) in [
        ("", 255, true),
        ("#A -- ", 255, true),
        ("", 256, false),
        ("#A -- ", 256, false),
    ] {
        let files = [("a.bsn".to_owned(), format!("{start}{}", deep(count)))];
        if is_loaded {
            let _: Entity = Game::new(&[("a.bsn", &files[0].1)])?.spawn("a.bsn")?;
        } else {
            let why = refused(&files, "a.bsn")?;
            assert!(why.contains("Depth(256)"), "{why}");
        }
    }
    Ok(())
}
