// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A document keeps every byte, and shows what is in it (SCN-2, #148).

use wrensmith_scene::{Document, NotYet};

use crate::Outcome;

const HOUSE: &str = "\u{feff}// A house by the sea.\r\n\r\n\
    #House // home\r\n\
    :\"base.bsn\"\r\n\
    @village::House { @floors: 0x02, name: \"The \\\"old\\\" one\", }\r\n\
    village::Unknown::<f32>(1_000, 'a', 0..=3)   Marker\r\n\
    village::Riders [\r\n\
    \t// the first\r\n\
    \t#Anna   --\r\n\r\n\
    \t#Ben Link(#House) Text(\"x\") /* sits */\r\n\
    ] // both\r\n\
    Children[]\r\n\
    // the end";

#[test]
fn a_scene_comes_back_byte_for_byte() -> Outcome {
    for text in [HOUSE, "", "\n\n", "// only words", "A--", "--\n--"] {
        assert_eq!(Document::read(text)?.write(), text);
    }
    Ok(())
}

#[test]
fn a_view_shows_the_parts_the_lists_and_the_places() -> Outcome {
    let scene = Document::read(HOUSE)?;
    let house = scene.things().next().unwrap();
    assert_eq!(house.name().unwrap().raw(), "House");
    let keys: Vec<String> = house.parts().map(|part| part.key().into_raw()).collect();
    assert_eq!(
        keys,
        [
            "#",
            ":\"base.bsn\"",
            "@village::House",
            "village::Unknown<f32>",
            "Marker"
        ]
    );
    let lists: Vec<_> = house.lists().collect();
    assert_eq!(lists.len(), 2);
    assert_eq!(lists[0].relationship().raw(), "village::Riders");
    let riders: Vec<_> = lists[0].things().collect();
    assert_eq!(riders[1].name().unwrap().raw(), "Ben");
    let (owner, relationship) = riders[1].owner().unwrap();
    assert_eq!(
        (owner, relationship.raw().as_str()),
        (house.id(), "village::Riders")
    );
    assert_eq!(riders[1].before(), Some(riders[0].id()));
    assert_eq!(riders[0].after(), Some(riders[1].id()));
    Ok(())
}

#[test]
fn a_component_for_the_name_goes_over_the_short_name() -> Outcome {
    for (text, name) in [
        ("#A", Some("A")),
        ("#A Name(\"Main Camera\")", Some("Main Camera")),
        ("bevy_ecs::name::Name(\"B\") # A", Some("A")),
        ("village::Name(\"B\")", None),
        ("Name { x: 1 }", None),
    ] {
        let scene = Document::read(text)?;
        let found = scene.things().next().unwrap().name();
        assert_eq!(
            found.map(wrensmith_project::Foreign::into_raw).as_deref(),
            name
        );
    }
    Ok(())
}

#[test]
fn what_bevy_does_not_read_yet_has_its_line() -> Outcome {
    let found = Document::read(HOUSE)?.not_yet()?;
    assert_eq!(found.get(&NotYet::Comment).unwrap().line, 1);
    assert_eq!(found.get(&NotYet::Template).unwrap().line, 5);
    assert_eq!(found.get(&NotYet::Reference).unwrap().line, 11);
    assert!(Document::read("#A B { c: 1 }")?.not_yet()?.is_empty());
    Ok(())
}
