// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What each command makes of the text (ADR 0020, SCN-7, SCN-8). Undo has to bring back the first
//! text every time.

use wrensmith_scene::{
    Author, Command, CommandName, Edit, EditError, Holder, MistakeKind, OpenScene, Place,
};

use crate::{children_of, named, paste, run, set};

const SCENE: &str = "\
// Copyright: nobody

#Town
Children [
    // the inn
    #Inn Size(1)
    --
    #Mill
    Link(#Inn)
    Children [
        #Wheel // it turns
        Turning {
            speed: 1.5, // slow
        }
    ]
]
";

/// Runs an edit, compares the text, and takes the edit back and does it again.
fn check(before: &str, edit: impl FnOnce(&OpenScene) -> Edit, after: &str) {
    let mut scene = OpenScene::from_file(before).unwrap();
    let edit = edit(&scene);
    let done = run(&mut scene, edit).unwrap();
    assert!(done.step.is_some());
    assert_eq!(scene.document().write(), after);
    scene.undo().unwrap();
    assert_eq!(scene.document().write(), before);
    assert!(!scene.has_unsaved_edits());
    scene.redo().unwrap();
    assert_eq!(scene.document().write(), after);
}

fn refused(before: &str, edit: impl FnOnce(&OpenScene) -> Edit) -> EditError {
    let mut scene = OpenScene::from_file(before).unwrap();
    let edit = edit(&scene);
    let error = run(&mut scene, edit).unwrap_err();
    assert_eq!(scene.document().write(), before);
    assert_eq!(scene.steps().count(), 0);
    error.reason
}

#[test]
fn a_value_deep_in_a_component_changes_alone() {
    check(
        SCENE,
        |scene| set(named(scene, "Wheel"), "Turning", "speed", "-2"),
        &SCENE.replace("speed: 1.5", "speed: -2"),
    );
    check(
        SCENE,
        |scene| set(named(scene, "Wheel"), "Turning", "axis", "Vec3 {\n    x: 1.0,\n}"),
        &SCENE.replace(
            "speed: 1.5, // slow\n",
            "speed: 1.5, // slow\n            axis: Vec3 {\n                x: 1.0,\n            },\n",
        ),
    );
}

/// Bevy puts the patches of one type over each other.
#[test]
fn the_part_that_has_the_value_is_changed() {
    let text = "#A Size { x: 1, y: 1 } Size { x: 2 }\n";
    check(
        text,
        |scene| set(named(scene, "A"), "Size", "x", "3"),
        "#A Size { x: 1, y: 1 } Size { x: 3 }\n",
    );
    check(
        text,
        |scene| set(named(scene, "A"), "Size", "y", "3"),
        "#A Size { x: 1, y: 3 } Size { x: 2 }\n",
    );
    check(
        text,
        |scene| set(named(scene, "A"), "Size", "z", "3"),
        "#A Size { x: 1, y: 1 } Size { x: 2, z: 3 }\n",
    );
}

#[test]
fn a_value_is_left_out() {
    let reset = |scene: &OpenScene| Edit::ResetValue {
        things: vec![named(scene, "Inn")],
        part: "Size".to_owned(),
        field: "0".parse().unwrap(),
    };
    check(SCENE, reset, &SCENE.replace("Size(1)", "Size()"));
}

#[test]
fn a_thing_goes_with_its_comment_and_everything_in_it() {
    check(
        SCENE,
        |scene| Edit::Remove {
            things: vec![named(scene, "Inn"), named(scene, "Wheel")],
        },
        "\
// Copyright: nobody

#Town
Children [
    #Mill
    Link(#Inn)
    Children [
    ]
]
",
    );
    // The words at the start of the file belong to nobody.
    check(
        SCENE,
        |scene| Edit::Remove {
            things: vec![named(scene, "Town"), named(scene, "Wheel")],
        },
        "// Copyright: nobody\n",
    );
}

#[test]
fn a_new_thing_stands_like_the_others() {
    let door = "#Door\nSize(2)";
    check(
        SCENE,
        |scene| paste(Place::LastIn(children_of(named(scene, "Town"))), door),
        &SCENE.replace(
            "        }\n    ]\n",
            "        }\n    ]\n    --\n    #Door\n    Size(2)\n",
        ),
    );
    check(
        SCENE,
        |scene| paste(Place::Before(named(scene, "Inn")), door),
        &SCENE.replace(
            "    // the inn\n",
            "    #Door\n    Size(2)\n    --\n    // the inn\n",
        ),
    );
    check(
        SCENE,
        |scene| paste(Place::FirstIn(children_of(named(scene, "Inn"))), door),
        &SCENE.replace(
            "#Inn Size(1)\n",
            "#Inn Size(1)\n    Children [\n        #Door\n        Size(2)\n    ]\n",
        ),
    );
    check(
        "#A Children [#B]",
        |scene| paste(Place::After(named(scene, "B")), "#C D"),
        "#A Children [#B -- #C D]",
    );
    check("", |_| paste(Place::LastIn(Holder::Top), "#A"), "#A\n");
    check(
        "// Copyright: nobody\n",
        |_| paste(Place::LastIn(Holder::Top), "#A"),
        "// Copyright: nobody\n\n#A\n",
    );
    check(
        "#A\r\nB {\r\n\tx: 1\r\n}\r\n",
        |scene| paste(Place::LastIn(children_of(named(scene, "A"))), "#C\nD"),
        "#A\r\nB {\r\n\tx: 1\r\n}\r\nChildren [\r\n\t#C\r\n\tD\r\n]\r\n",
    );
}

#[test]
fn a_copy_gets_a_name_and_points_to_itself() {
    let text = "#Door Children [ #Lock Link(#Door) -- #Key ]\n--\nLink(#Door)\n";
    check(
        text,
        |scene| Edit::Duplicate {
            things: vec![named(scene, "Door")],
        },
        "#Door Children [ #Lock Link(#Door) -- #Key ]\n--\n\
         #Door2 Children [ #Lock Link(#Door2) -- #Key ]\n--\nLink(#Door)\n",
    );
}

#[test]
fn what_was_cut_keeps_its_name() {
    let mut scene = OpenScene::from_file(SCENE).unwrap();
    let mill = named(&scene, "Mill");
    let copy = scene.document().copy(&[mill]);
    assert!(copy.starts_with("#Mill\nLink(#Inn)\nChildren [\n    #Wheel"));
    let cut = Command::new(Author::Person, vec![Edit::Remove { things: vec![mill] }]);
    scene.run(&cut.named(CommandName::Cut)).unwrap();
    run(&mut scene, paste(Place::LastIn(Holder::Top), &copy)).unwrap();
    assert!(
        scene
            .document()
            .write()
            .ends_with(&format!("]\n--\n{copy}\n"))
    );
    let names: Vec<CommandName> = scene.steps().map(|step| step.name).collect();
    assert_eq!(names, [CommandName::Cut, CommandName::Paste]);
}

#[test]
fn a_new_name_is_followed_by_what_points_to_it() {
    let rename = |name: &'static str| {
        move |scene: &OpenScene| Edit::Rename {
            thing: named(scene, "Inn"),
            name: Some(name.to_owned()),
        }
    };
    check(SCENE, rename("Pub"), &SCENE.replace("#Inn", "#Pub"));
    // A name with a space cannot stand behind `#`. Bevy wants it in its component.
    check(
        SCENE,
        rename("The \"Red\" Inn"),
        &SCENE.replace(
            "#Inn Size",
            "#Inn bevy_ecs::name::Name(\"The \\\"Red\\\" Inn\") Size",
        ),
    );
    check(
        "#A Name(\"Long one\") B\n",
        |scene| Edit::Rename {
            thing: named(scene, "Long one"),
            name: Some("C".to_owned()),
        },
        "#C B\n",
    );
    check(
        "#A B\n",
        |scene| Edit::Rename {
            thing: named(scene, "A"),
            name: None,
        },
        "B\n",
    );
    // What somebody wrote beside the long name stays.
    let shorter = |old: &'static str| {
        move |scene: &OpenScene| Edit::Rename {
            thing: named(scene, old),
            name: Some("C".to_owned()),
        }
    };
    for (before, after) in [
        ("Name(\"Long one\") // oak\nB\n", "#C // oak\nB\n"),
        ("#A Name(\"Long one\") // oak\nB\n", "#C // oak\nB\n"),
        ("#A\nName(\"Long one\") // oak\n", "#C // oak\n"),
        (
            "Name(\"Old\") // oak\n#A\nName(\"Long one\")\n",
            "// oak\n#C\n",
        ),
    ] {
        check(before, shorter("Long one"), after);
    }
}

fn rename(old: &str, new: Option<&str>) -> impl FnOnce(&OpenScene) -> Edit {
    move |scene| Edit::Rename {
        thing: named(scene, old),
        name: new.map(ToOwned::to_owned),
    }
}

fn point(old: usize, to: usize, is_optional: bool) -> impl FnOnce(&OpenScene) -> Edit {
    move |scene| {
        let all = scene.document().all_things();
        let thing = |at: usize| *all.get(at).unwrap();
        Edit::PointTo {
            things: vec![thing(old)],
            part: "L".to_owned(),
            field: "to".parse().unwrap(),
            to: thing(to),
            is_optional,
        }
    }
}

/// A value finds a thing by one word behind `#`, and it has to be the only one. People go on seeing the name they know.
#[test]
fn a_value_points_to_any_thing() {
    let long = |name: &str| format!("bevy_ecs::name::Name(\"{name}\")");
    let [oak, door] = ["Old oak", "Door"].map(long);
    for (before, after) in [
        (
            "#A -- L { to: 1 }".to_owned(),
            "#A -- L { to: #A }".to_owned(),
        ),
        (
            format!("{oak} -- L {{ to: 1 }}"),
            format!("#Oldoak {oak} -- L {{ to: #Oldoak }}"),
        ),
        // No thing has the name, and a value looks for it.
        (
            format!("{oak} -- L {{ to: 1 }} M(#Oldoak)"),
            format!("#Oldoak2 {oak} -- L {{ to: #Oldoak2 }} M(#Oldoak)"),
        ),
        // Bevy would take the first of the two.
        (
            "#Door -- L { to: 1 } -- #Door".to_owned(),
            format!("#Door2 {door} -- L {{ to: #Door2 }} -- #Door"),
        ),
        (
            "village::Tree -- L { to: 1 }".to_owned(),
            "#Tree village::Tree -- L { to: #Tree }".to_owned(),
        ),
        // What nearly everything has says nothing, and a choice has its type before it.
        (
            "b::Transform c::Visibility::Hidden a::Sun -- L { to: 1 }".to_owned(),
            "#Sun b::Transform c::Visibility::Hidden a::Sun -- L { to: #Sun }".to_owned(),
        ),
        (
            "b::Kind::Oak -- L { to: 1 }".to_owned(),
            "#Kind b::Kind::Oak -- L { to: #Kind }".to_owned(),
        ),
        (
            "b::Transform -- L { to: 1 }".to_owned(),
            "#Thing b::Transform -- L { to: #Thing }".to_owned(),
        ),
        (
            ":\"trees/old oak.bsn\" -- L { to: 1 }".to_owned(),
            ":\"trees/old oak.bsn\" #oldoak -- L { to: #oldoak }".to_owned(),
        ),
    ] {
        check(&before, point(1, 0, false), &after);
        let optional = after
            .replacen("to: ", "to: Some(", 1)
            .replacen(" }", ") }", 1);
        check(&before, point(1, 0, true), &optional);
    }
    check("L { to: 1 }", point(0, 0, false), "#L\nL { to: #L }");
}

/// Bevy looks a name up in the whole file, so two things with one name would be mixed up. The person
/// gets the name all the same, in the component that no value looks at.
#[test]
fn a_name_that_is_pointed_to_stays_the_only_one() {
    let long = |name: &str| format!("bevy_ecs::name::Name(\"{name}\")");
    let text = "#A -- #B -- L(#A) -- M(#B)\n";
    for (old, new) in [("A", "B"), ("B", "A")] {
        let after = text.replacen(&format!("#{old}"), &format!("#{old} {}", long(new)), 1);
        check(text, rename(old, Some(new)), &after);
    }
    for (before, old, new, after) in [
        // Only one of the two is pointed to, and nobody could say any more which.
        (
            "#A -- #B -- L(#A)",
            "A",
            "B",
            format!("#A {} -- #B -- L(#A)", long("B")),
        ),
        (
            "#A -- #B -- L(#B)",
            "A",
            "B",
            format!("#A {} -- #B -- L(#B)", long("B")),
        ),
        // A value looks for a name that no thing has.
        (
            "#B -- L(#A) M(#B)",
            "B",
            "A",
            format!("#B {} -- L(#A) M(#B)", long("A")),
        ),
        (
            "Name(\"C D\") -- L(#A)",
            "C D",
            "A",
            "Name(\"A\") -- L(#A)".to_owned(),
        ),
        // The last name counts, so the long one has to stand behind the short one.
        (
            "Name(\"C D\") #E -- L(#A)",
            "E",
            "A",
            format!("#E {} -- L(#A)", long("A")),
        ),
        // Nothing points to either.
        ("#A -- #B -- C", "A", "B", "#B -- #B -- C".to_owned()),
        // The other name is its own.
        ("#A #B -- L(#A)", "B", "A", "#A -- L(#A)".to_owned()),
        (
            "#A #B -- L(#A) M(#B)",
            "B",
            "A",
            "#A -- L(#A) M(#A)".to_owned(),
        ),
        (
            "#A Name(\"C D\") -- L(#A)",
            "C D",
            "A",
            "#A -- L(#A)".to_owned(),
        ),
    ] {
        check(before, rename(old, Some(new)), &after);
    }
    check(
        ":\"a.bsn\" C -- L(#A)",
        |scene| Edit::Rename {
            thing: scene.document().all_things()[0],
            name: Some("A".to_owned()),
        },
        &format!(":\"a.bsn\" {} C -- L(#A)", long("A")),
    );
}

/// The new name can be an earlier one of the thing itself, and still belong to another thing too.
#[test]
fn an_earlier_name_can_also_be_that_of_another_thing() {
    // The last name counts, so `Door` is what the thing is called.
    let rename = |scene: &OpenScene| Edit::Rename {
        thing: named(scene, "Door"),
        name: Some("Door2".to_owned()),
    };
    let long = "bevy_ecs::name::Name(\"Door2\")";
    check(
        "#Door2 #Door -- L(#Door) -- #Door2",
        rename,
        &format!("#Door2 #Door {long} -- L(#Door) -- #Door2"),
    );
    check(
        " A [ A [ A [ #Door2  #Door ] ]  --  A [ A{\n} ] ]  A(A(A{ a: #Door\n}))  #Door2 ",
        rename,
        &format!(
            " A [ A [ A [ #Door2  #Door {long} ] ]  --  A [ A{{\n}} ] ]  A(A(A{{ a: #Door\n}}))  #Door2 "
        ),
    );
    // Only this thing has the name, so the values can follow.
    check(
        "#Door2 #Door -- L(#Door) M(#Door2)",
        rename,
        "#Door2 -- L(#Door2) M(#Door2)",
    );
}

#[test]
fn a_name_that_a_value_needs_does_not_go() {
    let without = |scene: &OpenScene| Edit::RemovePart {
        things: vec![named(scene, "A")],
        part: "#".to_owned(),
    };
    let text = "#A B -- L(#A)";
    for error in [refused(text, rename("A", None)), refused(text, without)] {
        assert!(matches!(error, EditError::NameIsNeeded(_)), "{error:?}");
    }
    check("#A B", without, "B");
    check("#A #A B -- L(#A)", without, "#A B -- L(#A)");
}

/// The new line that ends a comment stays, or the comment would swallow the parts behind it.
#[test]
fn a_line_comment_ends_when_the_name_behind_it_goes() {
    let first = |scene: &OpenScene| Edit::Rename {
        thing: scene.document().all_things()[0],
        name: None,
    };
    for (before, after) in [
        ("A // why\n#B /* b */ C", "A // why\n/* b */ C"),
        ("A // why\r\n#B /* b */ C", "A // why\r\n/* b */ C"),
        ("A // why\n#B /* b */", "A // why\n /* b */"),
        ("A // why\n#B C", "A // why\nC"),
        // Here the text without the line is a scene too, and has lost `D`.
        ("A // why\n#B /* b */#C D", "A // why\n /* b */ D"),
    ] {
        check(before, first, after);
    }
}

/// Nobody can say which of the two a value means. The reason holds the other one.
#[test]
fn a_name_that_is_there_twice_does_not_change() {
    let text = "#A -- #A -- L(#A)";
    let scene = OpenScene::from_file(text).unwrap();
    let [first, second, _] = scene.document().all_things()[..] else {
        panic!("three things");
    };
    for (thing, other) in [(first, second), (second, first)] {
        let rename = |name: Option<&str>| Edit::Rename {
            thing,
            name: name.map(ToOwned::to_owned),
        };
        let part = "#".to_owned();
        let things = vec![thing];
        for edit in [
            rename(Some("B")),
            rename(None),
            Edit::RemovePart { things, part },
        ] {
            assert_eq!(refused(text, |_| edit), EditError::NameIsTaken(other));
        }
    }
    let long = "#A bevy_ecs::name::Name(\"Long one\") -- #A -- L(#A)";
    check(text, rename("A", Some("Long one")), long);
}

#[test]
fn what_is_pasted_keeps_pointing_to_the_same_things() {
    for (before, pasted, after) in [
        // `Door2` is free in the scene, and comes with the text.
        (
            "#Door",
            "#A L(#Door2) Children [ #Door2 ] -- #Door M(#Door)",
            "#Door\n--\n#A L(#Door2) Children [ #Door2 ]\n--\n#Door3 M(#Door3)",
        ),
        // The first of two keeps its name, so what points to it stays.
        ("B", "#A L(#A) -- #A", "B\n--\n#A L(#A)\n--\n#A2"),
        // Nothing has the name `A2`, and something already looks for it.
        ("#A L(#A2)", "#A", "#A L(#A2)\n--\n#A3"),
    ] {
        check(before, |_| paste(Place::LastIn(Holder::Top), pasted), after);
    }
}

#[test]
fn a_value_of_the_template_is_not_that_of_the_component() {
    let set =
        |field: &'static str| move |scene: &OpenScene| set(named(scene, "A"), "@House", field, "9");
    let text = "#A @House { size: 1, @size: 3 }";
    check(text, set("size"), "#A @House { size: 9, @size: 3 }");
    check(text, set("@size"), "#A @House { size: 1, @size: 9 }");
    check(
        "#A @House { @size: 3 }",
        set("size"),
        "#A @House { @size: 3, size: 9 }",
    );
    check("#A @House", set("@size"), "#A @House { @size: 9 }");
    for (field, after) in [
        ("size", "#A @House { @size: 3 }"),
        ("@size", "#A @House { size: 1 }"),
    ] {
        check(
            text,
            |scene| Edit::ResetValue {
                things: vec![named(scene, "A")],
                part: "@House".to_owned(),
                field: field.parse().unwrap(),
            },
            after,
        );
    }
}

/// Some programs of Windows write three bytes at the start of a file, and they count too.
#[test]
fn a_scene_with_a_byte_order_mark_stays_readable() {
    let scene = |length: usize| format!("\u{feff}#A B(\"{}\")", "x".repeat(length));
    let most = (16 << 20) - scene(0).len();
    let to = |length: usize| {
        move |scene: &OpenScene| {
            set(
                named(scene, "A"),
                "B",
                "0",
                &format!("\"{}\"", "x".repeat(length)),
            )
        }
    };
    check(&scene(1), to(most), &scene(most));
    assert_eq!(refused(&scene(1), to(most + 1)), EditError::SceneTooLarge);
}

#[test]
fn a_file_of_windows_keeps_its_line_ends() {
    let text = "#A // one\r\nX { // values\r\n  a: 1, // x\r\n  b: 2 // y\r\n}\r\n--\r\n#B // last";
    check(
        text,
        |scene| Edit::Duplicate {
            things: vec![named(scene, "A")],
        },
        &text.replace(
            "#B",
            "#A2 // one\r\nX { // values\r\n  a: 1, // x\r\n  b: 2 // y\r\n}\r\n--\r\n#B",
        ),
    );
    check(
        text,
        |_| paste(Place::LastIn(Holder::Top), "#C /* a\nb */\nD"),
        &format!("{text}\r\n--\r\n#C /* a\r\nb */\r\nD"),
    );
    check(
        text,
        |scene| Edit::ResetValue {
            things: vec![named(scene, "A")],
            part: "X".to_owned(),
            field: "a".parse().unwrap(),
        },
        &text.replace("  a: 1, // x\r\n", ""),
    );
}

#[test]
fn a_thing_moves_with_everything_in_it() {
    check(
        SCENE,
        |scene| Edit::Move {
            things: vec![named(scene, "Wheel")],
            place: Place::After(named(scene, "Town")),
        },
        "\
// Copyright: nobody

#Town
Children [
    // the inn
    #Inn Size(1)
    --
    #Mill
    Link(#Inn)
    Children [
    ]
]
--
#Wheel // it turns
Turning {
    speed: 1.5, // slow
}
",
    );
    let text = "#A -- #B -- #C -- #D\n";
    let several = |scene: &OpenScene| Edit::Move {
        things: vec![named(scene, "D"), named(scene, "B")],
        place: Place::FirstIn(Holder::Top),
    };
    check(text, several, "#B -- #D -- #A -- #C\n");
}

/// Everything that is not about the group stays byte for byte.
#[test]
fn things_go_into_a_group_and_keep_their_text() {
    let gather = |names: &'static [&str]| {
        move |scene: &OpenScene| Edit::Gather {
            things: names.iter().map(|name| named(scene, name)).collect(),
            into: "#Group".to_owned(),
            relationship: "Children".to_owned(),
        }
    };
    check(
        SCENE,
        gather(&["Wheel", "Inn"]),
        "\
// Copyright: nobody

#Town
Children [
    #Group
    Children [
        // the inn
        #Inn Size(1)
        --
        #Wheel // it turns
        Turning {
            speed: 1.5, // slow
        }
    ]
    --
    #Mill
    Link(#Inn)
    Children [
    ]
]
",
    );
    // No place changes, and the step is still about the things when undo takes the group away.
    let mut scene = OpenScene::from_file("#A -- #B -- #C\n").unwrap();
    let (a, c) = (named(&scene, "A"), named(&scene, "C"));
    let edit = gather(&["A", "C"])(&scene);
    let step = run(&mut scene, edit).unwrap().step.unwrap();
    let group = named(&scene, "Group");
    assert_eq!(scene.step(step).unwrap().things, [group, a, c]);
}

#[test]
fn a_thing_does_not_move_into_itself() {
    let into = |scene: &OpenScene, thing: &str, place: Place| Edit::Move {
        things: vec![named(scene, thing)],
        place,
    };
    for (thing, holder) in [("Town", "Wheel"), ("Mill", "Mill")] {
        let error = refused(SCENE, |scene| {
            let holder = children_of(named(scene, holder));
            into(scene, thing, Place::LastIn(holder))
        });
        assert_eq!(error, EditError::IntoItself);
    }
    let error = refused(SCENE, |scene| {
        into(scene, "Town", Place::Before(named(scene, "Wheel")))
    });
    assert_eq!(error, EditError::IntoItself);
}

#[test]
fn a_move_to_the_same_place_is_no_step() {
    let mut scene = OpenScene::from_file(SCENE).unwrap();
    let (inn, mill) = (named(&scene, "Inn"), named(&scene, "Mill"));
    let edit = Edit::Move {
        things: vec![inn],
        place: Place::Before(mill),
    };
    assert_eq!(run(&mut scene, edit).unwrap().step, None);
    assert_eq!(scene.document().write(), SCENE);
}

#[test]
fn parts_come_and_go() {
    let add = |part: &'static str| {
        move |scene: &OpenScene| Edit::AddPart {
            things: vec![named(scene, "Mill")],
            part: part.to_owned(),
        }
    };
    check(
        SCENE,
        add("village::Mill {\n    sails: 4\n}"),
        &SCENE.replace(
            "Link(#Inn)\n",
            "Link(#Inn)\n    village::Mill {\n        sails: 4\n    }\n",
        ),
    );
    check(
        SCENE,
        add("@Building"),
        &SCENE.replace("#Mill\n", "#Mill\n    @Building\n"),
    );
    check(
        SCENE,
        add(":\"mill.bsn\""),
        &SCENE.replace("#Mill\n", ":\"mill.bsn\"\n    #Mill\n"),
    );
    check(
        SCENE,
        |scene| Edit::RemovePart {
            things: vec![named(scene, "Mill")],
            part: "Link".to_owned(),
        },
        &SCENE.replace("    Link(#Inn)\n", ""),
    );
    check(
        SCENE,
        |scene| Edit::RemovePart {
            things: vec![named(scene, "Town")],
            part: "Children".to_owned(),
        },
        "// Copyright: nobody\n\n#Town\n",
    );
    check(
        SCENE,
        |scene| Edit::ReplacePart {
            things: vec![named(scene, "Wheel")],
            part: "Turning".to_owned(),
            new: "Broken".to_owned(),
        },
        &SCENE.replace(
            "Turning {\n            speed: 1.5, // slow\n        }",
            "Broken",
        ),
    );
    // A thing without parts still needs its place in the list.
    check(
        "A Children [ B ]",
        |scene| Edit::RemovePart {
            things: vec![scene.document().all_things()[1]],
            part: "B".to_owned(),
        },
        "A Children [ -- ]",
    );
}

#[test]
fn a_component_is_there_only_once() {
    let error = refused(SCENE, |scene| Edit::AddPart {
        things: vec![named(scene, "Mill"), named(scene, "Inn")],
        part: "Size(3)".to_owned(),
    });
    assert!(matches!(error, EditError::PartIsThere(_)));
}

#[test]
fn a_wrong_text_changes_nothing_and_has_its_line() {
    let error = refused(SCENE, |scene| {
        paste(Place::After(named(scene, "Town")), "#A\nB {\n  c\n}")
    });
    let EditError::Text(mistake) = error else {
        panic!("{error:?}");
    };
    assert_eq!(
        (mistake.kind, mistake.line),
        (MistakeKind::FieldWithoutValue, 3)
    );
    for part in ["", "A B", "#A", "Children [ A ]", "{ code() }"] {
        let error = refused(SCENE, |scene| Edit::AddPart {
            things: vec![named(scene, "Mill")],
            part: part.to_owned(),
        });
        assert!(
            matches!(error, EditError::Text(_) | EditError::NotAPart),
            "{part}"
        );
    }
    let error = refused(SCENE, |scene| {
        set(named(scene, "Wheel"), "Turning", "speed", "1 } B {")
    });
    assert!(matches!(error, EditError::Text(_)));
    let error = refused(SCENE, |scene| {
        set(named(scene, "Wheel"), "Turning", "axis.x", "1")
    });
    assert_eq!(error, EditError::ValueNotWritten(0));
}

#[test]
fn a_command_counts_whole_or_not_at_all() {
    let mut scene = OpenScene::from_file(SCENE).unwrap();
    let (inn, mill) = (named(&scene, "Inn"), named(&scene, "Mill"));
    let edits = vec![
        Edit::Duplicate { things: vec![mill] },
        Edit::Remove { things: vec![inn] },
        set(inn, "Size", "0", "2"),
    ];
    let error = scene.run(&Command::new(Author::Person, edits)).unwrap_err();
    assert_eq!(error.edit, 2);
    assert_eq!(error.reason, EditError::NoThing(inn));
    assert_eq!(scene.document().write(), SCENE);
    assert_eq!(scene.steps().count(), 0);
}

#[test]
fn a_scene_does_not_grow_beyond_what_can_be_read() {
    let deep = format!("{}#In{}", "#A Children [ ".repeat(255), " ]".repeat(255));
    let error = refused(&deep, |scene| {
        paste(Place::LastIn(children_of(named(scene, "In"))), "B(C(1))")
    });
    assert_eq!(error, EditError::TooDeep);
    let large = format!("#A Text(\"{}\")", "x".repeat((16 << 20) - 20));
    let error = refused(&large, |scene| {
        set(named(scene, "A"), "Text", "1", "\"0123456789\"")
    });
    assert_eq!(error, EditError::SceneTooLarge);
}

#[test]
fn a_step_says_who_did_what() {
    let mut scene = OpenScene::from_file(SCENE).unwrap();
    let wheel = named(&scene, "Wheel");
    let author = Author::Agent {
        tool: "claude".into(),
        task: "turn faster".into(),
    };
    let edit = set(wheel, "Turning", "speed", "3");
    scene
        .run(&Command::new(author.clone(), vec![edit]))
        .unwrap();
    let step = scene.steps().next().unwrap();
    assert_eq!(step.name, CommandName::SetValue);
    assert_eq!(step.author, author);
    assert_eq!(step.things, [wheel]);
    assert_eq!(step.subject.unwrap().raw(), "Wheel");
    assert_eq!(step.detail.unwrap().raw(), "Turning.speed");
    assert!(step.is_done);
}
