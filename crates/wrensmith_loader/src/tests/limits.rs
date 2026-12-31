// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Scenes from somebody else that ask for too much, or for what is not theirs.

use super::*;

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
    Ok(())
}
