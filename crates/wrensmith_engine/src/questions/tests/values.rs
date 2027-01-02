// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the inspector asks about a thing in the view.

use std::collections::BTreeMap;
use std::time::Duration;

use bevy::app::Update;
use bevy::asset::UntypedAssetLoadFailedEvent;
use bevy::camera::visibility::RenderLayers;
use bevy::color::Color;
use bevy::ecs::change_detection::ResMut;
use bevy::ecs::component::Component;
use bevy::ecs::message::MessageReader;
use bevy::ecs::reflect::{AppTypeRegistry, ReflectComponent};
use bevy::ecs::resource::Resource;
use bevy::ecs::world::World;
use bevy::light::PointLight;
use bevy::light::gizmos::ShowLightGizmo;
use bevy::reflect::Reflect;
use bevy::reflect::std_traits::ReflectDefault;
use bevy::sprite::Sprite;
use bevy::transform::components::Transform;
use wrensmith_link::app::AskError;
use wrensmith_link::message::{
    CompleteValues, DescribeTypes, PartFrom, PartNow, ReadValues, Refusal, SceneText, Select,
    SelectHow, SelectWhat, ThingNumber, ThingValues, TypeInfo, ValueInside, ValueKind, ValueNow,
    WhyLeftOut,
};
use wrensmith_loader::values::default_of;
use wrensmith_scene::{Author, Command, Done, Edit, FoundValues, ThingId};

use super::copy::Held;
use crate::desk::{Desk, Outcome, Room, scene};
use crate::values::Teller;

const PLACE: &str = "bevy_transform::components::transform::Transform";
const IN_WORLD: &str = "bevy_transform::components::global_transform::GlobalTransform";
const HOUSE: &str = "wrensmith_engine::questions::tests::values::village::House";

/// The engine keeps what starts with its own name to itself, and here the game is a part of it.
mod village {
    use super::*;

    #[derive(Component, Default, Reflect)]
    #[reflect(Component, Default)]
    #[require(Transform)]
    pub(super) struct House {
        pub(super) height: f32,
        pub(super) rooms: u8,
        pub(super) is_open: bool,
        pub(super) sign: String,
        pub(super) paint: Color,
        pub(super) shape: Shape,
    }

    #[derive(Clone, Default, Reflect)]
    #[reflect(Default)]
    pub(super) enum Shape {
        #[default]
        Plain,
        Round {
            radius: f32,
        },
    }
}

pub(super) fn read(desk: &mut Desk, held: &Held, thing: u64) -> Result<ThingValues, AskError> {
    desk.ask(ReadValues {
        scene: scene(),
        version: held.version,
        thing: ThingNumber(thing),
    })
}

fn part<'v>(values: &'v ThingValues, name: &str) -> &'v PartNow {
    let mut parts = values.parts.iter();
    parts
        .find(|part| part.name.as_str() == name)
        .unwrap_or_else(|| panic!("no {name}"))
}

fn first(value: &ValueNow) -> &ValueNow {
    match value {
        ValueNow::Fields(fields) => &fields[0],
        other => panic!("{other:?}"),
    }
}

fn one(text: &str) -> ValueNow {
    ValueNow::One(text.into())
}

#[test]
fn a_thing_tells_every_value_with_what_its_file_leaves_out() -> Outcome {
    let room = Room::new()?;
    let mut desk = room.start()?;
    desk.app.register_type::<village::House>();
    let held = Held::new(&format!(
        "#Door {PLACE} {{ translation: glam::Vec3 {{ x: 2.0 }} }} {HOUSE} {{ rooms: 3, floors: 2 }} \
         village::Gone {{ size: 1 }} @village::Plan\n"
    ))?;
    held.show(&mut desk)?;
    let values = read(&mut desk, &held, 1)?;
    let place = part(&values, PLACE);
    assert_eq!(place.from, PartFrom::File);
    let ValueNow::Fields(fields) = &place.value else {
        panic!("{place:?}");
    };
    let moved = ValueNow::Fields(vec![one("2.0"), one("0.0"), one("0.0")]);
    assert_eq!(fields[0], moved);
    assert_eq!(fields[2], ValueNow::Fields(vec![one("1.0"); 3]), "left out");
    let house = part(&values, HOUSE);
    assert_eq!(deep(&house.value)[..2], ["0.0", "3"]);
    let brought = part(&values, IN_WORLD);
    assert_eq!(
        brought.from,
        PartFrom::Parts(vec![PLACE.into(), HOUSE.into()])
    );
    let left_out: Vec<_> = values
        .left_out
        .iter()
        .map(|part| (part.name.as_str(), part.why))
        .collect();
    assert_eq!(
        left_out,
        [
            ("village::Gone", WhyLeftOut::UnknownType),
            ("village::Plan", WhyLeftOut::Template)
        ]
    );
    let [misfit] = &values.misfits[..] else {
        panic!("{:?}", values.misfits);
    };
    assert!(misfit.as_str().contains("floors"), "{}", misfit.as_str());
    let text = held.scene.document().write();
    assert!(text.contains("floors: 2") && text.contains("village::Gone { size: 1 }"));
    Ok(())
}

/// The engine has no menus and leaves their parts out. The inspector needs both lists to know whether a part does
/// something where it stands.
#[test]
fn what_is_left_out_still_counts_for_the_part_beside_it() -> Outcome {
    const LINE: &str = "bevy_text::text::Underline";
    const LINES: &str = "bevy_pbr::wireframe::Wireframe";
    let room = Room::new()?;
    let mut desk = room.start()?;
    let held = Held::new(&format!(
        "#Title bevy_ui::widget::text::Text(\"a\") {LINE}\n--\n#Post {PLACE} {LINES}\n"
    ))?;
    held.show(&mut desk)?;
    let title = read(&mut desk, &held, 1)?;
    let mut has: Vec<_> = title.parts.iter().map(|it| it.name.as_str()).collect();
    assert!(wrensmith_scene::misplaced(LINE, &has).is_some(), "{has:?}");
    has.extend(title.left_out.iter().map(|it| it.name.as_str()));
    assert_eq!(wrensmith_scene::misplaced(LINE, &has), None, "{has:?}");
    // All that Bevy brings along for a thing is known as of Bevy, so this is still said.
    let post = read(&mut desk, &held, 2)?;
    let has: Vec<_> = post.parts.iter().map(|it| it.name.as_str()).collect();
    let wrong = wrensmith_scene::misplaced(LINES, &has);
    assert_eq!(wrong.map(|it| it.on), Some("a shape"), "{has:?}");
    Ok(())
}

/// Bevy works out the place in the world after the edit, and the answer waits for that.
#[test]
fn the_values_after_an_edit_have_what_follows_from_it() -> Outcome {
    let room = Room::new()?;
    let mut desk = room.start()?;
    let mut held = Held::new(&format!("#Door {PLACE}\n"))?;
    held.show(&mut desk)?;
    let old = held.version;
    let change = held.set(1, PLACE, "translation", "glam::Vec3 { x: 4.0 }");
    desk.ask(change)?;
    let values = read(&mut desk, &held, 1)?;
    assert_eq!(first(first(&part(&values, PLACE).value)), &one("4.0"));
    let in_world = deep(&part(&values, IN_WORLD).value);
    assert!(in_world.contains(&"4.0".to_owned()), "{in_world:?}");
    let stale = desk.ask(ReadValues {
        scene: scene(),
        version: old,
        thing: ThingNumber(1),
    });
    assert_eq!(stale, Err(AskError::Refused(Refusal::OtherVersion)));
    let gone = read(&mut desk, &held, 99);
    assert_eq!(gone, Err(AskError::Refused(Refusal::NoSuchThing)));
    Ok(())
}

/// Bevy reads a file that failed again each time that somebody asks for it, and the person would hear of it each time.
#[test]
fn a_look_asks_for_no_file() -> Outcome {
    let room = Room::new()?;
    let mut desk = room.start()?;
    let sprite = "bevy_sprite::sprite::Sprite";
    desk.app
        .register_type::<Sprite>()
        .init_resource::<Failed>()
        .add_systems(Update, count_failed);
    let held = Held::new(&format!(
        "#Door {PLACE} {sprite} {{ image: \"gone.png\" }}\n"
    ))?;
    held.show(&mut desk)?;
    desk.wait("the error", |desk| {
        desk.app.world().resource::<Failed>().0 > 0
    })?;
    for _ in 0..3 {
        let values = read(&mut desk, &held, 1)?;
        let image = first(&part(&values, sprite).value).clone();
        assert_eq!(image, one("\"gone.png\""));
        desk.work_for(Duration::from_millis(100));
    }
    assert_eq!(desk.app.world().resource::<Failed>().0, 1);
    Ok(())
}

/// How often a file could not be loaded.
#[derive(Default, Resource)]
struct Failed(usize);

fn count_failed(mut news: MessageReader<UntypedAssetLoadFailedEvent>, mut failed: ResMut<Failed>) {
    failed.0 += news.read().count();
}

/// Carries out an edit as the desk does: what only the engine knows comes from a question.
pub(super) fn edit(desk: &mut Desk, held: &mut Held, edit: Edit) -> Outcome<Option<String>> {
    let command = Command::new(Author::Person, vec![edit]);
    let mut found = FoundValues::default();
    loop {
        let missing = held.scene.missing_values(&command, &found);
        if missing.is_empty() {
            break;
        }
        let values = missing.iter().map(|one| ValueInside {
            thing: one.thing.map(|thing| ThingNumber(thing.number())),
            part: one.part.as_str().into(),
            parts: one.parts.iter().map(|part| part.as_str().into()).collect(),
            field: one.field.to_string().into(),
            outer: u32::try_from(one.outer).expect("a few steps"),
            value: one.value.as_deref().map(Into::into),
        });
        let question = CompleteValues {
            values: values.collect(),
            scene: Some(scene()),
        };
        let answers = desk.ask(question)?.values;
        for (one, answer) in missing.into_iter().zip(answers) {
            found.add(one, answer.map(SceneText::into_string));
        }
    }
    let mut refused = None;
    let change = held.change(|scene| match scene.run_knowing(&command, &found) {
        Ok(done) => done,
        Err(error) => {
            refused = Some(error.reason.to_string());
            Done::default()
        }
    });
    desk.ask(change)?;
    Ok(refused)
}

pub(super) fn set(part: &str, field: &str, value: &str) -> Edit {
    Edit::SetValue {
        things: vec![ThingId::from_number(1)],
        part: part.to_owned(),
        field: field.parse().expect("a way"),
        value: value.to_owned(),
    }
}

/// Each simple kind goes into the file, shows in the view, and comes back with undo.
#[test]
fn each_simple_value_changes_and_comes_back() -> Outcome {
    let room = Room::new()?;
    let mut desk = room.start()?;
    desk.app.register_type::<village::House>();
    let before = format!("#Door {HOUSE} // mine\n");
    let mut held = Held::new(&before)?;
    held.show(&mut desk)?;
    for (part_of, field, value, at) in [
        (HOUSE, "height", "2.5", 0),
        (HOUSE, "rooms", "3", 1),
        (HOUSE, "is_open", "true", 2),
        (HOUSE, "sign", "\"a \\\"b\\\"\"", 3),
    ] {
        let refused = edit(&mut desk, &mut held, set(part_of, field, value))?;
        assert_eq!(refused, None, "{field}");
        let values = read(&mut desk, &held, 1)?;
        let ValueNow::Fields(fields) = &part(&values, part_of).value else {
            return Err("no fields".into());
        };
        assert_eq!(fields[at], one(value), "{field}");
    }
    // A colour and a choice have values of their own.
    let shape = HOUSE.replace("House", "Shape");
    let red = "bevy_color::srgba::Srgba { red: 1.0, green: 0.0, blue: 0.0, alpha: 1.0 }";
    for (field, value) in [
        ("paint", format!("bevy_color::color::Color::Srgba({red})")),
        ("shape", format!("{shape}::Round {{ radius: 1.0 }}")),
        ("shape.radius", "2.0".to_owned()),
    ] {
        let refused = edit(&mut desk, &mut held, set(HOUSE, field, &value))?;
        assert_eq!(refused, None, "{field}");
    }
    let values = read(&mut desk, &held, 1)?;
    assert_eq!(values.misfits, []);
    let all = deep(&part(&values, HOUSE).value);
    assert_eq!(all[4..], ["1.0", "0.0", "0.0", "1.0", "2.0"]);
    // The house brings its place, and the file does not have it.
    let refused = edit(&mut desk, &mut held, set(PLACE, "translation.y", "9.0"))?;
    assert_eq!(refused, None);
    let text = held.scene.document().write();
    let place = format!("{PLACE} {{ translation: glam::Vec3 {{ y: 9.0 }} }}");
    assert!(text.contains(&place), "{text}");
    let back = Edit::ResetValue {
        things: vec![ThingId::from_number(1)],
        part: HOUSE.to_owned(),
        field: "rooms".parse()?,
    };
    assert_eq!(edit(&mut desk, &mut held, back)?, None);
    let values = read(&mut desk, &held, 1)?;
    let house = part(&values, HOUSE);
    assert!(
        deep(&house.value).contains(&"0".to_owned()),
        "it starts with 0 again"
    );
    while held.scene.next_undo().is_some() {
        let change = held.change(|scene| scene.undo().expect("a list").expect("a step"));
        desk.ask(change)?;
    }
    assert_eq!(held.scene.document().write(), before);
    let values = read(&mut desk, &held, 1)?;
    let house = part(&values, HOUSE);
    assert_eq!(deep(&house.value)[..4], ["0.0", "0", "false", "\"\""]);
    // Nothing brings a light, and a value that does not fit changes nothing.
    let light = "bevy_light::point_light::PointLight";
    for wrong in [
        set(light, "range", "1.0"),
        set(PLACE, "translation.x", "\"a\""),
    ] {
        let refused = edit(&mut desk, &mut held, wrong)?;
        assert!(refused.is_some());
    }
    assert_eq!(held.scene.document().write(), before);
    Ok(())
}

/// Returns every single value, because a text of the project does not show itself in a log.
fn deep(value: &ValueNow) -> Vec<String> {
    match value {
        ValueNow::One(text) => vec![text.as_str().to_owned()],
        ValueNow::Fields(all) | ValueNow::Choice { values: all, .. } => {
            all.iter().flat_map(deep).collect()
        }
        _ => Vec::new(),
    }
}

/// Returns every text that a person can see of a value.
fn texts(value: &ValueNow) -> Vec<&str> {
    match value {
        ValueNow::One(text) | ValueNow::Locked { text, .. } => vec![text.as_str()],
        ValueNow::Fields(all) | ValueNow::Choice { values: all, .. } => {
            all.iter().flat_map(texts).collect()
        }
        _ => Vec::new(),
    }
}

/// Returns the parts of our list that can stand on a thing. The others are of the whole game, or Bevy makes them while it
/// plays.
fn parts_to_add(list: &str) -> impl Iterator<Item = &str> {
    list.split("\n[part.\"").skip(1).filter_map(|part| {
        let can_stand = part.contains("\nuse = \"add\"") || part.contains("\nuse = \"with\"");
        Some(part.split_once("\"]").filter(|_| can_stand)?.0)
    })
}

/// Bevy describes what it cannot look into by the path of its type, which says nothing to a person.
#[test]
fn no_value_of_a_part_in_our_list_shows_a_name_of_the_code() -> Outcome {
    let list = include_str!("../../../../../data/bevy/parts.toml");
    let room = Room::new()?;
    let mut desk = room.start()?;
    let (mut told, mut raw) = (0, Vec::new());
    for name in parts_to_add(list) {
        let held = Held::new(&format!("#Thing {name}\n"))?;
        held.show(&mut desk)?;
        let values = read(&mut desk, &held, 1)?;
        let all = values.parts.iter();
        let Some(part) = all.clone().find(|part| part.name.as_str() == name) else {
            continue;
        };
        told += 1;
        let found = texts(&part.value).into_iter();
        let found = found.filter(|text| ["Reflect(", "::", "<"].iter().any(|it| text.contains(it)));
        raw.extend(found.map(|text| format!("{name}: {text}")));
    }
    assert!(told > 100, "{told}");
    assert!(raw.is_empty(), "{raw:#?}");
    Ok(())
}

/// The view switches cameras off, and it puts what is selected on a layer of its own. A person never reads that, because
/// they would take it for their own setting. A plain world of Bevy says what each part really brings along.
#[test]
fn what_the_view_does_for_itself_is_not_told() -> Outcome {
    let list = include_str!("../../../../../data/bevy/parts.toml");
    let named = |name: &str| list.contains(&format!("[part.\"{name}\"]"));
    let room = Room::new()?;
    let mut desk = room.start()?;
    let nobody = |_| None;
    let (mut told, mut ours) = (0, Vec::new());
    for name in parts_to_add(list) {
        let held = Held::new(&format!("#Thing {name}\n"))?;
        held.show(&mut desk)?;
        desk.ask(Select {
            scene: scene(),
            what: SelectWhat::Things(vec![ThingNumber(1)]),
            how: SelectHow::Only,
        })?;
        desk.round();
        desk.round();
        let values = read(&mut desk, &held, 1)?;
        let registry = desk.app.world().resource::<AppTypeRegistry>().clone();
        let registry = registry.read();
        let Some(kind) = registry.get_with_type_path(name) else {
            continue;
        };
        let (Some(start), Some(component)) = (default_of(kind), kind.data::<ReflectComponent>())
        else {
            continue;
        };
        let mut plain = World::new();
        let mut plain = plain.spawn_empty();
        component.insert(&mut plain, start.as_partial_reflect(), &registry);
        let files = crate::scene::files_now(desk.app.world());
        for part in &values.parts {
            let brought = part.name.as_str();
            let kind = registry.get_with_type_path(brought);
            let Some(kind) = kind.filter(|_| named(brought)) else {
                continue;
            };
            let wanted = kind.data::<ReflectComponent>();
            let wanted = wanted.and_then(|it| it.reflect(&plain));
            let mut teller = Teller::new(&registry, &files, &nobody);
            let wanted = wanted.map(|it| teller.tell(it.as_partial_reflect()));
            told += 1;
            if wanted.as_ref() != Some(&part.value) {
                ours.push(format!("{name}, {brought}: {:?}, {wanted:?}", part.value));
            }
        }
    }
    assert!(told > 150, "{told}");
    assert!(ours.is_empty(), "{ours:#?}");
    Ok(())
}

/// What is selected gets a layer for its outline, and a light shows how far it reaches.
#[test]
fn what_the_view_puts_on_a_selected_thing_is_not_told() -> Outcome {
    const LAYERS: &str = "bevy_camera::visibility::RenderLayers";
    const REACH: &str = "bevy_light::gizmos::ShowLightGizmo";
    let held = Held::new(
        "#Lamp bevy_light::point_light::PointLight
--
#Picture bevy_sprite::sprite::Sprite { custom_size: Some(glam::Vec2 { x: 1.0, y: 1.0 }) }
",
    )?;
    let around = tempfile::tempdir()?;
    let mut asker = super::Asker::in_project(around.path())?;
    for piece in held.pieces() {
        asker.pictures(piece)?;
    }
    for (number, ours) in [(1, REACH), (2, LAYERS)] {
        let thing = ThingNumber(number);
        asker.pictures(Select {
            scene: scene(),
            what: SelectWhat::Things(vec![thing]),
            how: SelectHow::Only,
        })?;
        let world = asker.app.world_mut();
        let (lit, layered) = (
            world
                .query::<(&ShowLightGizmo, &PointLight)>()
                .iter(world)
                .count(),
            world
                .query::<(&RenderLayers, &Sprite)>()
                .iter(world)
                .count(),
        );
        assert_eq!((lit, layered), if number == 1 { (1, 0) } else { (0, 1) });
        let (_, values) = asker.asks(ReadValues {
            scene: scene(),
            version: held.version,
            thing,
        })?;
        let values = values?;
        assert!(
            values.parts.iter().all(|part| part.name.as_str() != ours),
            "{ours}"
        );
    }
    Ok(())
}

/// The app offers to remove only what then is gone.
#[test]
fn a_part_says_what_else_gives_it_to_the_thing() -> Outcome {
    let room = Room::new()?;
    let mut desk = room.start()?;
    let lamp = "bevy_light::point_light::PointLight";
    let held = Held::new(&format!("#Lamp {PLACE} {lamp}\n--\n#Empty {PLACE}\n"))?;
    held.show(&mut desk)?;
    let values = read(&mut desk, &held, 1)?;
    let needed = Some(PartFrom::Parts(vec![lamp.into()]));
    assert_eq!(part(&values, PLACE).without_file, needed);
    assert_eq!(part(&values, lamp).without_file, None);
    let values = read(&mut desk, &held, 2)?;
    assert_eq!(part(&values, PLACE).without_file, None);
    Ok(())
}

/// Our list says what a choice of Bevy begins with in the inspector. Each fits into a real component.
#[test]
fn what_our_list_lets_a_choice_begin_with_fits() -> Outcome {
    const LENS: &str = "bevy_camera::projection::Projection";
    const PICTURE: &str = "bevy_sprite::sprite::Sprite";
    const TEXT: &str = "bevy_text::text::TextFont";
    const LINES: &str = "bevy_gizmos::retained::Gizmo";
    let list = include_str!("../../../../../data/bevy/parts.toml");
    let (_, list) = list.split_once("[begins]\n").ok_or("no list")?;
    let list = list.lines().take_while(|line| !line.is_empty());
    let list = list.map(|line| {
        let (name, text) = line.split_once(" = ").expect("a name and a text");
        (name.trim_matches('"'), text.trim_matches('"'))
    });
    let list: Vec<_> = list.collect();
    let (_, flat) = list
        .iter()
        .find(|(name, _)| name.ends_with("Projection::Orthographic"))
        .ok_or("no flat lens")?;
    let room = Room::new()?;
    let mut desk = room.start()?;
    let mut tried = 0;
    for (name, text) in &list {
        let (kind, _) = name.rsplit_once("::").ok_or("no choice")?;
        let (base, part_of, way) = match kind.rsplit("::").next().unwrap_or_default() {
            // The part is the choice itself.
            "Projection" | "LineHeight" | "ParallaxCorrection" => (*text, kind, None),
            "ScalingMode" => (*flat, LENS, Some("0.scaling_mode")),
            "SpriteAlphaMode" => (PICTURE, PICTURE, Some("alpha_mode")),
            "SpriteImageMode" => (PICTURE, PICTURE, Some("image_mode")),
            "FogFalloff" => (
                "bevy_pbr::fog::DistanceFog",
                "bevy_pbr::fog::DistanceFog",
                Some("falloff"),
            ),
            "ScreenSpaceAmbientOcclusionQualityLevel" => {
                let part = "bevy_pbr::ssao::ScreenSpaceAmbientOcclusion";
                (part, part, Some("quality_level"))
            }
            "FontSize" => (TEXT, TEXT, Some("font_size")),
            "GizmoLineJoint" => (LINES, LINES, Some("line_config.joints")),
            "GizmoLineStyle" => (LINES, LINES, Some("line_config.style")),
            // The view has no sound, no menus and no tiles, and plays nothing.
            "Volume" | "NodeImageMode" | "AlphaMode2d" | "RepeatAnimation" | "SliceScaleMode" => {
                continue;
            }
            _ => return Err(format!("say where {kind} stands").into()),
        };
        let mut held = Held::new(&format!("#Thing {base}\n"))?;
        held.show(&mut desk)?;
        if let Some(way) = way {
            let refused = edit(&mut desk, &mut held, set(part_of, way, text))?;
            assert_eq!(refused, None, "{name}");
        }
        let values = read(&mut desk, &held, 1)?;
        assert_eq!(values.misfits, [], "{name}");
        assert_eq!(values.left_out, [], "{name}");
        tried += 1;
    }
    assert!(tried > 15);
    Ok(())
}

/// Each value without a name in a choice that a part starts with: the way to it, and what it is.
fn without_names(
    types: &BTreeMap<String, TypeInfo>,
    kind: &str,
    start: &ValueNow,
    way: &[String],
) -> Vec<(String, String)> {
    let below = |step: String, of: &str, value: &ValueNow| {
        let way = [way, &[step]].concat();
        match value {
            ValueNow::One(text) => (way.join("."), text.as_str().to_owned(), Vec::new()),
            _ => (
                String::new(),
                String::new(),
                without_names(types, of, value, &way),
            ),
        }
    };
    let mut found = Vec::new();
    match (types.get(kind).map(|info| &info.kind), start) {
        (Some(ValueKind::Fields { fields }), ValueNow::Fields(values)) => {
            for (at, (field, value)) in fields.iter().zip(values).enumerate() {
                let name = field.name.as_ref().map(|name| name.as_str().to_owned());
                let step = name.unwrap_or_else(|| at.to_string());
                found.extend(below(step, field.of.as_str(), value).2);
            }
        }
        (Some(ValueKind::Choices { choices }), ValueNow::Choice { name, values }) => {
            let choice = choices.iter().find(|choice| choice.name == *name);
            let fields = choice.map_or(&[][..], |choice| &choice.fields);
            for (at, (field, value)) in fields.iter().zip(values).enumerate() {
                let name = field.name.as_ref().map(|name| name.as_str().to_owned());
                let has_name = name.is_some();
                let step = name.unwrap_or_else(|| at.to_string());
                let (way, text, inside) = below(step, field.of.as_str(), value);
                found.extend(inside);
                if !has_name && !text.is_empty() {
                    found.push((way, text));
                }
            }
        }
        _ => {}
    }
    found
}

/// The button of the inspector writes the start value there, because a choice without it is none that Bevy reads.
#[test]
fn every_choice_of_our_list_goes_back_to_its_start() -> Outcome {
    let list = include_str!("../../../../../data/bevy/parts.toml");
    let parts = list.lines().filter_map(|line| {
        let name = line.strip_prefix("[part.\"")?;
        name.strip_suffix("\"]")
    });
    let parts: Vec<&str> = parts.collect();
    let room = Room::new()?;
    let mut desk = room.start()?;
    let types = parts.iter().map(|part| (*part).into()).collect();
    let types = desk.ask(DescribeTypes { types })?.types;
    let types: BTreeMap<String, TypeInfo> = types
        .into_iter()
        .map(|info| (info.name.as_str().to_owned(), info))
        .collect();
    let mut tried = Vec::new();
    for part in parts {
        let Some(start) = types.get(part).and_then(|info| info.start.as_ref()) else {
            continue;
        };
        for (way, text) in without_names(&types, part, start, &[]) {
            let other = match text.parse::<f64>() {
                Ok(number) => format!("{:?}", number + 1.0),
                Err(_) => text.clone(),
            };
            // A part that is a choice itself has to stand there with its values.
            let base = match start {
                ValueNow::Choice { name, .. } => format!("{part}::{}({text})", name.as_str()),
                _ => part.to_owned(),
            };
            let mut held = Held::new(&format!("#Thing {base}\n"))?;
            held.show(&mut desk)?;
            for value in [&other, &text] {
                let refused = edit(&mut desk, &mut held, set(part, &way, value))?;
                assert_eq!(refused, None, "{part} {way} {value}");
                let values = read(&mut desk, &held, 1)?;
                assert_eq!(values.misfits, [], "{part} {way} {value}");
                assert_eq!(values.left_out, [], "{part} {way} {value}");
            }
            tried.push(format!("{part} {way}"));
        }
    }
    for known in [
        "bevy_camera::components::Camera3d depth_load_op.0",
        "bevy_text::text::TextFont font_size.0",
        "bevy_text::text::LetterSpacing 0",
    ] {
        assert!(tried.iter().any(|it| it == known), "{known}: {tried:?}");
    }
    Ok(())
}
