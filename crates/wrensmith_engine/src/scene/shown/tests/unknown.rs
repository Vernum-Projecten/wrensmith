// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the engine does not know (SCN-40), because the game does not compile, an add-on is gone or a type got another
//! name. It stays in the scene as it is, and the inspector says so.

use wrensmith_link::message::{SceneText, WhyLeftOut};
use wrensmith_scene::Document;

use super::bases::Both;
use super::*;
use crate::desk::Outcome;
use crate::scene::shown::values_of;

const COMPONENT: &str =
    "village::Gone { name: \"a \\\"b\\\"\", deep: village::Old::<f32>(1, 0x02) } // kept";
const FIELD: &str = "spin: village::Spin(3.0)";
const CHOICE: &str = "Visibility::Ghost { since: 1 }";

#[test]
fn what_nobody_knows_stays_as_it_is_through_every_edit() -> Outcome {
    let text = format!(
        "#Door\n{COMPONENT}\nTransform {{ translation: glam::Vec3 {{ x: 1.0, w: 9.0 }}, {FIELD} }}\n{CHOICE}\n--\n#Box\n"
    );
    let mut both = Both::new(&[("a.bsn", &text)])?;
    let (door, side) = (named(&both.view, "Door"), named(&both.view, "Box"));
    let inside = |thing| Holder::Thing {
        thing,
        relationship: CHILDREN.to_owned(),
    };
    let now = |both: &Both| scene(&both.view).document().write();
    let holds = |both: &Both, when: &str| {
        for part in [
            COMPONENT,
            FIELD,
            "w: 9.0",
            &CHOICE.replace("Visibility", VISIBILITY),
        ] {
            assert!(now(both).contains(part), "{part} {when}: {}", now(both));
        }
    };
    let set = |field: &str, value: &str| Edit::SetValue {
        things: vec![door],
        part: TRANSFORM.to_owned(),
        field: field.parse().expect("a way"),
        value: value.to_owned(),
    };
    for edit in [
        set("translation.x", "2.0"),
        // These are not in the file, so the engine is asked for what is around them.
        set("translation.y", "3.0"),
        set("scale.z", "4.0"),
        Edit::Rename {
            thing: door,
            name: Some("Gate".to_owned()),
        },
        Edit::AddPart {
            things: vec![door],
            part: format!("{LINK}(#Gate)"),
        },
        Edit::ResetValue {
            things: vec![door],
            part: TRANSFORM.to_owned(),
            field: "translation.y".parse()?,
        },
        Edit::PointTo {
            things: vec![door],
            part: LINK.to_owned(),
            field: "0".parse()?,
            to: side,
            is_optional: false,
        },
        Edit::AddPartAround {
            things: vec![door],
            part: VISIBILITY.to_owned(),
        },
        Edit::Add {
            place: Place::Before(door),
            things: "#Mat\n".to_owned(),
        },
        Edit::ReplacePart {
            things: vec![door],
            part: LINK.to_owned(),
            new: format!("{LINK}(#Box)"),
        },
        Edit::RemovePart {
            things: vec![door],
            part: LINK.to_owned(),
        },
        Edit::Move {
            things: vec![door],
            place: Place::LastIn(inside(side)),
        },
        Edit::Gather {
            things: vec![door],
            into: "#Group".to_owned(),
            relationship: CHILDREN.to_owned(),
        },
        Edit::Move {
            things: vec![door],
            place: Place::FirstIn(Holder::Top),
        },
        Edit::Paste {
            place: Place::LastIn(inside(door)),
            things: "#Lamp\n".to_owned(),
        },
        Edit::Remove { things: vec![side] },
        Edit::Duplicate { things: vec![door] },
    ] {
        let name = format!("after {edit:?}");
        both.run(edit)?;
        holds(&both, &name);
    }
    let copies = now(&both).matches(COMPONENT).count();
    assert_eq!(copies, 2, "the copy has it too");
    Ok(())
}

#[test]
fn the_inspector_hears_what_nobody_knows() -> Outcome {
    let text = format!("#Door\n{COMPONENT}\nTransform {{ {FIELD} }}\n{CHOICE}\n");
    let mut both = Both::new(&[("a.bsn", &text)])?;
    let door = named(&both.view, "Door");
    let copy = Document::copy_of(&scene(&both.view).document().hand_over())?;
    let values = values_of(both.view.world_mut(), &copy, door).ok_or("the door")?;
    let [gone] = &*values.left_out else {
        return Err(format!("{:?}", values.left_out).into());
    };
    assert_eq!(
        (gone.name.as_str(), gone.why),
        ("village::Gone", WhyLeftOut::UnknownType)
    );
    let misfits: Vec<&str> = values.misfits.iter().map(SceneText::as_str).collect();
    for (kind, value) in [(TRANSFORM, "spin"), (VISIBILITY, "Ghost")] {
        let is_told = misfits
            .iter()
            .any(|it| it.contains(kind) && it.contains(value));
        assert!(is_told, "{kind} {value}: {misfits:?}");
    }
    Ok(())
}
