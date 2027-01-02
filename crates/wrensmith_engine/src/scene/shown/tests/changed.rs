// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A scene in a scene whose file changes while the outer one is in the view.

use std::thread;
use std::time::{Duration, Instant};

use wrensmith_link::message::{Event, ReasonCode, SelectHow};

use super::bases::{Both, Node};
use super::*;
use crate::desk::{LONG, Outcome};
use crate::scene::problems::Problems;
use crate::select::Selected;

const OUTER: &str =
    "#Wood CHILDREN [ #Hut :\"house.bsn\" Transform { translation: glam::Vec3 { x: 1.0 } } ]";
const HOUSE: &str = "#House CHILDREN [ #Shed :\"shed.bsn\" ]";

fn open() -> Outcome<Both> {
    Both::new(&[
        ("a.bsn", OUTER),
        ("house.bsn", HOUSE),
        ("shed.bsn", "#One CHILDREN [ #Rake ]"),
    ])
}

/// Goes on until something is so.
fn until(both: &mut Both, what: &str, is_so: impl Fn(&Both) -> bool) -> Outcome {
    let begun = Instant::now();
    while !is_so(both) {
        if begun.elapsed() > LONG {
            return Err(format!("never so: {what}").into());
        }
        both.view.update();
        thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

/// Returns what is in the shed in the house.
fn in_the_shed(both: &Both) -> Vec<String> {
    fn find<'a>(nodes: &'a [Node], name: &str) -> Option<&'a Node> {
        nodes.iter().find_map(|node| {
            let is_it = node.name.contains(name);
            is_it.then_some(node).or_else(|| find(&node.children, name))
        })
    }
    let view = both.view();
    let shed = find(&view, "Shed").map_or(&[][..], |shed| &shed.children);
    shed.iter().map(|it| it.name.clone()).collect()
}

fn has(both: &Both, name: &str) -> bool {
    in_the_shed(both).iter().any(|it| it.contains(name))
}

fn count(both: &Both, name: &str) -> usize {
    let mut waiting = both.view();
    let mut found = 0;
    while let Some(node) = waiting.pop() {
        found += usize::from(node.name.contains(name));
        waiting.extend(node.children);
    }
    found
}

/// Returns the kinds of problems that the app shows now.
fn problems(both: &Both) -> Vec<ReasonCode> {
    let mut codes = Vec::new();
    for event in both.view.world().resource::<Problems>().waiting() {
        match event {
            Event::Problem {
                file,
                reason: Some(reason),
                ..
            } if !file
                .as_ref()
                .is_some_and(|file| file.as_str().contains(".model")) =>
            {
                if !codes.contains(&reason.code) {
                    codes.push(reason.code);
                }
            }
            Event::ProblemGone { reason, .. } => codes.retain(|code| code != reason),
            _ => {}
        }
    }
    codes
}

#[test]
fn a_change_of_a_scene_shows_in_every_scene_around_it() -> Outcome {
    let mut both = open()?;
    assert!(has(&both, "Rake"));
    let hut = named(&both.view, "Hut");
    both.run(Edit::SetValue {
        things: vec![hut],
        part: TRANSFORM.to_owned(),
        field: "translation.x".parse()?,
        value: "7.0".to_owned(),
    })?;
    let before = scene(&both.view).document().write();
    crate::select::select(both.view.world_mut(), &path(), vec![hut], SelectHow::Only);

    both.write("shed.bsn", "#One CHILDREN [ #Spade -- #Barrow ]")?;
    until(&mut both, "the new things", |both| has(both, "Spade"))?;
    assert!(has(&both, "Barrow") && !has(&both, "Rake"));
    both.check()?;
    let asks = Event::OtherScenesRead { scene: path() };
    let problems = both.view.world().resource::<Problems>();
    assert!(problems.waiting().any(|event| *event == asks));

    both.write("house.bsn", "#House CHILDREN [ #Door ]")?;
    until(&mut both, "no shed", |both| in_the_shed(both).is_empty())?;
    both.check()?;
    assert_eq!(scene(&both.view).document().write(), before);
    assert_eq!(both.view.world().resource::<Selected>().of(&path()), [hut]);
    Ok(())
}

#[test]
fn a_scene_that_cannot_be_read_any_more_says_so_until_it_can() -> Outcome {
    let mut both = open()?;
    assert_eq!(problems(&both), []);
    for (wrong, code) in [
        ("#House ((", ReasonCode::FileBroken),
        ("#House [[[", ReasonCode::FileBroken),
        // It would hold itself.
        ("#House CHILDREN [ :\"a.bsn\" ]", ReasonCode::ScenesInCircle),
    ] {
        both.write("house.bsn", wrong)?;
        until(&mut both, wrong, |both| problems(both) == [code])?;
        assert!(has(&both, "Rake"), "what was there stays: {wrong}");
        both.write("house.bsn", HOUSE)?;
        until(&mut both, "nothing wrong", |both| problems(both).is_empty())?;
    }

    both.write("shed.bsn", "#One ((")?;
    until(&mut both, "a shed that is left out", |both| {
        problems(both) == [ReasonCode::OtherScenes]
    })?;
    assert!(!has(&both, "Rake"));
    both.write("shed.bsn", "#One CHILDREN [ #Hoe ]")?;
    until(&mut both, "the shed again", |both| {
        has(both, "Hoe") && problems(both).is_empty()
    })?;
    both.check()
}

/// An agent changes several files one after the other, and one of them is read while another one changes.
#[test]
fn a_scene_inside_two_others_changes_in_both() -> Outcome {
    let holds_it = "#It CHILDREN [ #Shed :\"shed.bsn\" ]";
    let mut both = Both::new(&[
        (
            "a.bsn",
            "#Farm CHILDREN [ #House :\"house.bsn\" -- #Barn :\"barn.bsn\" ]",
        ),
        ("house.bsn", holds_it),
        ("barn.bsn", holds_it),
        ("shed.bsn", "#One CHILDREN [ #Rake ]"),
    ])?;
    both.write("barn.bsn", "#It CHILDREN [ #Shed :\"shed.bsn\" -- #Hay ]")?;
    thread::sleep(Duration::from_millis(490));
    both.write("shed.bsn", "#One CHILDREN [ #Spade ]")?;
    until(&mut both, "a spade in both", |both| {
        count(both, "Spade") == 2
    })?;
    assert_eq!((count(&both, "Hay"), count(&both, "Rake")), (1, 0));
    both.check()
}

#[test]
fn what_is_wrong_in_the_outer_scene_stays_told() -> Outcome {
    let mut both = Both::new(&[
        (
            "a.bsn",
            "#Wood village::Gone village::Riders [ #Crow ] CHILDREN [ #Hut :\"house.bsn\" ]",
        ),
        (
            "house.bsn",
            "#House village::Old CHILDREN [ #Shed CHILDREN [ #Rake ] ]",
        ),
    ])?;
    let all = [ReasonCode::UnknownComponents, ReasonCode::OwnRelationships];
    assert_eq!(problems(&both), all);
    both.write("house.bsn", "#House CHILDREN [ #Shed CHILDREN [ #Spade ] ]")?;
    until(&mut both, "the spade", |both| has(both, "Spade"))?;
    until(&mut both, "what is still wrong", |both| {
        let words = format!(
            "{:?}",
            both.view
                .world()
                .resource::<Problems>()
                .waiting()
                .collect::<Vec<_>>()
        );
        problems(both) == all && !words.contains("village::Old")
    })
}

#[test]
fn a_save_of_the_inner_scene_leaves_unsaved_work_in_the_outer_one() -> Outcome {
    let mut both = open()?;
    let hut = named(&both.view, "Hut");
    let moved = Edit::SetValue {
        things: vec![hut],
        part: TRANSFORM.to_owned(),
        field: "translation.x".parse()?,
        value: "7.0".to_owned(),
    };
    assert!(super::run(&mut both.view, moved));
    let unsaved = scene(&both.view).document().write();

    let files = both.view.world().resource::<crate::scene::Files>().clone();
    let file = files
        .project()
        .ok_or("a project")?
        .resolve("assets/house.bsn")?;
    let mut inner = OpenScene::from_file(&wrensmith_scene::file::read(&file)?)?;
    let shed = inner.document().all_things()[1];
    inner.run(&Command::new(
        Author::Person,
        vec![Edit::Rename {
            thing: shed,
            name: Some("Shed and barn".to_owned()),
        }],
    ))?;
    inner.to_save().save(&file)?;
    until(&mut both, "the new name", |both| {
        format!("{:?}", both.view()).contains("Shed and barn")
    })?;
    assert_eq!(scene(&both.view).document().write(), unsaved);
    let place = both.view.world().get::<Transform>(entity(&both.view, hut));
    assert_eq!(place.ok_or("a place")?.translation.x, 7.0);
    Ok(())
}
