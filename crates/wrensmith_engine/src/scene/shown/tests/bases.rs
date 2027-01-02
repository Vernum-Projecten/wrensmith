// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A scene in a scene, and the same scene in a game that uses our loader.

use std::any::TypeId;
use std::fs;
use std::time::Instant;

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::asset::{AssetPlugin, AssetServer};
use bevy::camera::visibility::Visibility;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::{ChildOf, Children};
use bevy::ecs::name::Name;
use bevy::ecs::reflect::{AppTypeRegistry, ReflectComponent};
use bevy::ecs::world::World;
use bevy::reflect::TypePath as _;
use bevy::reflect::std_traits::ReflectDefault;
use bevy::scene::{ScenePatchInstance, ScenePlugin};
use bevy::transform::TransformPlugin;
use bevy::transform::components::{GlobalTransform, Transform};
use tempfile::TempDir;
use wrensmith_link::message::{Event, PartFrom, ReasonCode, ValueNow};
use wrensmith_loader::BsnPlugin;
use wrensmith_project::ProjectRoot;
use wrensmith_scene::Document;

use super::*;
use crate::desk::{LONG, Outcome, SCENE as PLACE};
use crate::scene::Files;
use crate::scene::shown::values_of;

/// Writes short names as Bevy needs them.
fn whole(text: &str) -> String {
    text.replace("Transform", TRANSFORM)
        // This one has the same word in it.
        .replace(&STANDS.replace("Transform", TRANSFORM), STANDS)
        .replace("CHILDREN", CHILDREN)
        .replace("Link", LINK)
        .replace("Visibility", VISIBILITY)
}

/// A project with some scenes, of which the first one is open.
pub(super) struct Both {
    folder: TempDir,
    pub(super) view: App,
    text: String,
}

impl Both {
    pub(super) fn new(files: &[(&str, &str)]) -> Outcome<Self> {
        Self::with(files, |_| {})
    }

    /// The view does `more` before it opens the first scene.
    pub(super) fn with(files: &[(&str, &str)], more: impl FnOnce(&mut App)) -> Outcome<Self> {
        let folder = tempfile::tempdir()?;
        fs::create_dir_all(folder.path().join("assets"))?;
        for (name, text) in files {
            fs::write(folder.path().join("assets").join(name), whole(text))?;
        }
        let text = whole(files.first().ok_or("a scene")?.1);
        let mut view = app();
        more(&mut view);
        let files = view.world().resource::<Files>().clone();
        files.open(ProjectRoot::open(folder.path())?);
        open(&mut view, &text);
        let mut both = Self { folder, view, text };
        both.rest()?;
        Ok(both)
    }

    /// Goes on until every scene in the scene is there, or cannot be read.
    pub(super) fn rest(&mut self) -> Outcome {
        let begun = Instant::now();
        loop {
            self.view.update();
            let world = self.view.world();
            let server = world.resource::<AssetServer>();
            let bases = &world.resource::<ShownScene>().bases;
            let is_done = bases
                .values()
                .map(|base| server.load_state(&base.file))
                .all(|state| state.is_loaded() || state.is_failed());
            if is_done {
                // Bevy tells it in the next round, and a place counts in the one after.
                for _ in 0..3 {
                    self.view.update();
                }
                return Ok(());
            }
            if begun.elapsed() > LONG {
                return Err("a scene is not read".into());
            }
        }
    }

    /// Changes a file as another program does.
    pub(super) fn write(&self, name: &str, text: &str) -> Outcome {
        Ok(fs::write(
            self.folder.path().join("assets").join(name),
            whole(text),
        )?)
    }

    /// Runs an edit, and gives the game the same scene.
    pub(super) fn run(&mut self, edit: Edit) -> Outcome {
        assert!(run(&mut self.view, edit));
        self.rest()?;
        self.text = scene(&self.view).document().write();
        fs::write(self.folder.path().join(PLACE), &self.text)?;
        Ok(())
    }

    /// Returns what a game makes of the scene.
    fn game(&self) -> Outcome<Vec<Node>> {
        let mut game = App::new();
        game.add_plugins((
            MinimalPlugins,
            AssetPlugin {
                file_path: self
                    .folder
                    .path()
                    .join("assets")
                    .to_string_lossy()
                    .into_owned(),
                watch_for_changes_override: Some(false),
                ..AssetPlugin::default()
            },
            TransformPlugin,
            ScenePlugin,
            BsnPlugin,
        ));
        game.register_type::<Link>()
            .register_type::<Way>()
            .register_type::<Transform>()
            .register_type::<GlobalTransform>()
            .register_type::<Visibility>();
        game.finish();
        game.cleanup();
        let file = game.world().resource::<AssetServer>().load("a.bsn");
        let first = game
            .world_mut()
            .spawn(ScenePatchInstance(file.clone()))
            .id();
        let begun = Instant::now();
        let is_loaded = |game: &App| {
            let server = game.world().resource::<AssetServer>();
            server.is_loaded_with_dependencies(&file)
        };
        while !is_loaded(&game) {
            if begun.elapsed() > LONG {
                return Err("the game has no scene".into());
            }
            game.update();
        }
        // Bevy spawns it in the next round, and a place counts in the one after.
        for _ in 0..3 {
            game.update();
        }
        let world = game.world();
        // Several things at the top stand in one that the game spawns.
        let tops = scene(&self.view).document().things().count();
        Ok(if tops == 1 {
            vec![node(world, first)]
        } else {
            children(world, first).map(|top| node(world, top)).collect()
        })
    }

    pub(super) fn view(&self) -> Vec<Node> {
        let world = self.view.world();
        let shown = world.resource::<ShownScene>();
        let tops = scene(&self.view).document().things();
        tops.map(|top| node(world, shown.things[&top.id()]))
            .collect()
    }

    /// Checks that the view has what the game has, and that nothing else is left in the view.
    pub(super) fn check(&self) -> Outcome {
        let view = self.view();
        assert_eq!(view, self.game()?, "{}", self.text);
        let mut places = self.view.world().try_query::<(Entity, &Transform)>();
        let places = places.as_mut().ok_or("places")?;
        let world = self.view.world();
        let shown = world.resource::<ShownScene>();
        let tops = scene(&self.view).document().things();
        let tops: Vec<Entity> = tops.map(|top| shown.things[&top.id()]).collect();
        let is_left = |thing: &Entity| {
            let top = world.get::<Name>(*thing).is_some().then(|| {
                let mut top = *thing;
                while let Some(of) = world.get::<ChildOf>(top) {
                    top = of.parent();
                }
                top
            });
            top.is_some_and(|top| !tops.contains(&top))
        };
        let left = places.iter(world).map(|(thing, _)| thing).filter(is_left);
        let left: Vec<_> = left.map(|thing| world.get::<Name>(thing)).collect();
        assert_eq!(left, [], "nothing else is in the view");
        Ok(())
    }

    fn reasons(&self) -> Vec<(ReasonCode, Vec<String>)> {
        let problems = self.view.world().resource::<Problems>();
        let reasons = problems.waiting().filter_map(|event| match event {
            // The models that every app here has are no files.
            Event::Problem {
                file: Some(file), ..
            } if file.as_str().contains(".model") => None,
            Event::Problem { reason, .. } => reason.clone(),
            _ => None,
        });
        let reasons = reasons.map(|reason| {
            let values = reason.values.iter().map(|value| value.as_str().to_owned());
            (reason.code, values.collect())
        });
        reasons.collect()
    }
}

/// A thing in the world with everything in it.
#[derive(Debug, PartialEq)]
pub(super) struct Node {
    pub(super) name: String,
    /// Where it is drawn, and whether.
    stands: Option<GlobalTransform>,
    /// What it points to, by the name of that.
    link: Option<String>,
    /// Each component with its values.
    components: Vec<String>,
    pub(super) children: Vec<Self>,
}

fn children(world: &World, thing: Entity) -> impl Iterator<Item = Entity> + '_ {
    let children = world.get::<Children>(thing).into_iter();
    children.flat_map(|children| children.iter().copied())
}

fn node(world: &World, thing: Entity) -> Node {
    let name = |thing: Entity| format!("{:?}", world.get::<Name>(thing));
    // These differ by their nature, or say which entity it is.
    let others = [
        TypeId::of::<ScenePatchInstance>(),
        TypeId::of::<Children>(),
        TypeId::of::<ChildOf>(),
        TypeId::of::<Link>(),
        TypeId::of::<wrensmith_loader::host::Nowhere>(),
    ];
    let registry = world.resource::<AppTypeRegistry>().read();
    let entity = world.entity(thing);
    let kinds = world.inspect_entity(thing).expect("it is there");
    let kinds = kinds.filter(|(_, kind)| kind.type_id().is_none_or(|id| !others.contains(&id)));
    let mut components: Vec<String> = kinds
        .map(|(_, kind)| {
            let id = kind.type_id().expect("a type of Rust");
            let value = registry.get_type_data::<ReflectComponent>(id);
            let value = value.and_then(|component| component.reflect(entity));
            format!("{} {value:?}", kind.name())
        })
        .collect();
    components.sort();
    Node {
        name: name(thing),
        stands: entity.get().copied(),
        link: entity.get::<Link>().map(|link| name(link.0)),
        components,
        children: children(world, thing)
            .map(|child| node(world, child))
            .collect(),
    }
}

const TREE: &str = "#Tree Transform { scale: glam::Vec3 { x: 2.0 } } Visibility Link(#Leaf)
CHILDREN [
    #Trunk Transform { translation: glam::Vec3 { y: 3.0 } } Link(#Tree)
    CHILDREN [ #Leaf Transform { translation: glam::Vec3 { x: 5.0 } } ]
    --
    #Nest Transform :\"nest.bsn\"
]";
/// A place in the world that the file says itself.
pub(super) const STANDS: &str = "bevy_transform::components::global_transform::GlobalTransform(glam::Affine3A { translation: glam::Vec3A { x: 3.0 } })";
pub(super) const NEST: &str = "#Egg Transform { translation: glam::Vec3 { z: 1.0 } } -- #Feather";
/// Nothing around its things has a place.
const BARE: &str = "CHILDREN [
    #Q Transform { translation: glam::Vec3 { x: 1.0 } } CHILDREN [ #R Transform ] -- :\"nest.bsn\"
]";
const WOOD: &str = "#Wood Transform Visibility
CHILDREN [
    :\"tree.bsn\" #Oak Transform { translation: glam::Vec3 { x: 1.0 } }
    CHILDREN [ #Swing Transform Link(#Oak) -- #Rope ]
    --
    #Pine :\"tree.bsn\" Visibility::Hidden
    --
    CHILDREN [ #Loose Transform { translation: glam::Vec3 { x: 7.0 } } ]
    --
    #Bare CHILDREN [ #Also Transform ]
]";

fn wood() -> Outcome<Both> {
    Both::new(&[("a.bsn", WOOD), ("tree.bsn", TREE), ("nest.bsn", NEST)])
}

#[test]
fn a_scene_in_a_scene_is_in_the_view_what_it_is_in_the_game() -> Outcome {
    let both = wood()?;
    both.check()?;
    let view = both.view();
    let oak = &view[0].children[0];
    let names: Vec<&str> = oak.children.iter().map(|child| &*child.name).collect();
    assert!(names[0].contains("Trunk") && names[2].contains("Swing"));
    assert!(oak.link.as_ref().is_some_and(|link| link.contains("Leaf")));
    assert_eq!(both.reasons(), []);
    Ok(())
}

#[test]
fn a_thing_says_which_of_its_parts_come_from_where() -> Outcome {
    let mut both = wood()?;
    let oak = named(&both.view, "Oak");
    let entity = entity(&both.view, oak);
    let world = both.view.world_mut();
    world.entity_mut(entity).insert(Sprite::default());
    let copy = Document::copy_of(&scene(&both.view).document().hand_over())?;
    let values = values_of(both.view.world_mut(), &copy, oak).ok_or("the oak")?;
    let part = |name: &str| {
        let name = whole(name);
        let mut parts = values.parts.iter();
        parts.find(|part| part.name.as_str() == name).ok_or(name)
    };
    let place = part("Transform")?;
    assert_eq!(place.from, PartFrom::File);
    let ValueNow::Fields(fields) = &place.value else {
        return Err("no fields".into());
    };
    let one = |text: &str| ValueNow::One(text.into());
    let moved = ValueNow::Fields(vec![one("1.0"), one("0.0"), one("0.0")]);
    let large = ValueNow::Fields(vec![one("2.0"), one("1.0"), one("1.0")]);
    assert_eq!((&fields[0], &fields[2]), (&moved, &large), "of both scenes");
    assert_eq!(part("Visibility")?.from, PartFrom::OtherScene);
    let link = part("Link")?;
    assert_eq!(link.from, PartFrom::OtherScene);
    // The leaf is inside the other scene, so it has no number here.
    assert_eq!(link.value, ValueNow::Fields(vec![ValueNow::Thing(None)]));
    let sprite = Sprite::type_path();
    assert_eq!(part(sprite)?.from, PartFrom::Program);
    Ok(())
}

/// The file gets only what the person set. Everything beside it stays as the other scene has it, in the view and in
/// the game.
#[test]
fn a_value_in_a_part_of_another_scene_leaves_the_others_as_they_are() -> Outcome {
    let mut both = wood()?;
    let (oak, pine) = (named(&both.view, "Oak"), named(&both.view, "Pine"));
    let set = |thing: ThingId, part: &str, field: &str, value: &str| Edit::SetValue {
        things: vec![thing],
        part: whole(part),
        field: field.parse().expect("a way"),
        value: value.to_owned(),
    };
    // The part is in the file, and its scale is not. The other scene has it with 2 for X.
    both.run(set(oak, "Transform", "scale.y", "3.0"))?;
    both.check()?;
    assert!(
        both.text.contains("scale: glam::Vec3 { y: 3.0 }"),
        "{}",
        both.text
    );
    let place = |both: &Both, thing| {
        *both
            .view
            .world()
            .get::<Transform>(entity(&both.view, thing))
            .expect("a place")
    };
    assert_eq!(place(&both, oak).scale.to_array(), [2.0, 3.0, 1.0]);
    // The file does not have this part at all.
    both.run(set(pine, "Transform", "translation.z", "7.0"))?;
    both.check()?;
    let part = whole("Transform { translation: glam::Vec3 { z: 7.0 } }");
    assert!(both.text.contains(&part), "{}", both.text);
    assert_eq!(place(&both, pine).scale.to_array(), [2.0, 1.0, 1.0]);
    Ok(())
}

#[test]
fn each_edit_around_a_scene_in_a_scene_shows_as_in_the_game() -> Outcome {
    let mut both = wood()?;
    let of = |both: &Both, name: &str| named(&both.view, name);
    let key = |text: &str| whole(text);
    let oak = of(&both, "Oak");
    // Without its own part, the thing has the one of the other scene.
    both.run(Edit::RemovePart {
        things: vec![oak],
        part: key("Transform"),
    })?;
    both.check()?;
    both.run(Edit::AddPart {
        things: vec![oak],
        part: key("Transform { translation: glam::Vec3 { z: 4.0 } }"),
    })?;
    both.check()?;
    let swing = of(&both, "Swing");
    both.run(Edit::Move {
        things: vec![swing],
        place: Place::FirstIn(Holder::Thing {
            thing: of(&both, "Pine"),
            relationship: CHILDREN.to_owned(),
        }),
    })?;
    both.check()?;
    let base = scene(&both.view).document().thing(oak).ok_or("the oak")?;
    let base = base.parts().find(|part| part.text().raw().contains(".bsn"));
    let base = base.ok_or("the other scene")?.key().into_raw();
    both.run(Edit::RemovePart {
        things: vec![oak],
        part: base,
    })?;
    both.check()?;
    both.run(Edit::AddPart {
        things: vec![oak],
        part: ":\"nest.bsn\"".to_owned(),
    })?;
    both.check()?;
    both.run(Edit::Remove { things: vec![oak] })?;
    both.check()?;
    // Everything comes back, also what the document does not have.
    assert!(change(&mut both.view, |scene| scene.undo().ok()?));
    both.rest()?;
    both.text = scene(&both.view).document().write();
    fs::write(both.folder.path().join(PLACE), &both.text)?;
    both.check()?;
    take(both.view.world_mut());
    let world = both.view.world();
    let mut names = world.try_query::<&Name>().ok_or("names")?;
    let left: Vec<_> = names
        .iter(world)
        .filter(|name| name.contains('e'))
        .collect();
    assert_eq!(left, Vec::<&Name>::new());
    Ok(())
}

#[test]
fn what_is_wrong_in_a_scene_in_a_scene_is_told() -> Outcome {
    let both = Both::new(&[
        (
            "a.bsn",
            "#Top CHILDREN [ :\"b.bsn\" -- #Gone :\"gone.bsn\" -- #Broken :\"broken.bsn\" ]",
        ),
        (
            "b.bsn",
            "#House village::Tiles(3) Transform { translation: 3 }
             village::Birds [ #Crow Transform { translation: glam::Vec3 { x: 2.0 } } ]
             CHILDREN [ :\"gone.bsn\" #Shed ]",
        ),
        ("broken.bsn", "#One (("),
    ])?;
    let mut both = both;
    for _ in 0..8 {
        both.view.update();
    }
    let reasons = both.reasons();
    let has = |code: ReasonCode, value: &str| {
        let mut all = reasons.iter();
        all.any(|(found, values)| *found == code && values.iter().any(|it| it.contains(value)))
    };
    assert!(
        has(ReasonCode::UnknownComponents, "village::Tiles"),
        "{reasons:?}"
    );
    assert!(
        has(ReasonCode::OwnRelationships, "village::Birds"),
        "{reasons:?}"
    );
    assert!(has(ReasonCode::OtherScenes, "gone.bsn"), "{reasons:?}");
    assert!(
        has(ReasonCode::ValueRefused, "b.bsn, line 1"),
        "{reasons:?}"
    );
    assert!(
        reasons
            .iter()
            .any(|(code, _)| *code == ReasonCode::FileMissing)
    );
    assert!(
        reasons
            .iter()
            .any(|(code, _)| *code == ReasonCode::FileBroken)
    );
    // The birds are there, at their own place.
    let world = both.view.world();
    let mut names = world
        .try_query::<(&Name, Option<&ChildOf>)>()
        .ok_or("one")?;
    let crow = names.iter(world).find(|(name, _)| name.as_str() == "Crow");
    assert_eq!(crow.ok_or("the crow")?.1, None);
    Ok(())
}

/// Scenes that each stand ten times in the next one make a hundred thousand things from a few words.
#[test]
fn scenes_in_scenes_cannot_fill_the_memory() -> Outcome {
    let ten = |file: &str| {
        let one = format!(":\"{file}\"");
        format!("CHILDREN [ {} ]", vec![one; 10].join(" -- "))
    };
    let many = format!("CHILDREN [ {} ]", vec!["#A Transform"; 100].join(" -- "));
    let mut files = vec![("a.bsn".to_owned(), ten("1.bsn"))];
    for at in 1..3 {
        files.push((format!("{at}.bsn"), ten(&format!("{}.bsn", at + 1))));
    }
    files.push(("3.bsn".to_owned(), many));
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (&**name, &**text))
        .collect();
    let both = Both::new(&files)?;
    let shown = both.view.world().resource::<ShownScene>();
    let parts = shown.size_of_bases.parts;
    assert!(parts <= 10_000, "{parts}");
    let told = both.reasons();
    assert!(
        told.iter()
            .any(|(code, _)| *code == ReasonCode::OtherSceneTooLarge),
        "{told:?}"
    );
    Ok(())
}

/// A game finds the type of a list by its whole name only.
#[test]
fn a_list_with_a_short_name_is_told() -> Outcome {
    let both = Both::new(&[("a.bsn", "#Top Transform Children [ #Under Transform ]")])?;
    assert_eq!(
        children(both.view.world(), named_entity(&both, "Top")).count(),
        0
    );
    let told = (ReasonCode::UnknownComponents, vec!["Children".to_owned()]);
    assert_eq!(both.reasons(), [told]);
    Ok(())
}

fn named_entity(both: &Both, name: &str) -> Entity {
    let shown = both.view.world().resource::<ShownScene>();
    shown.things[&named(&both.view, name)]
}

#[test]
fn a_thing_that_moves_into_one_without_a_place_stands_as_in_the_game() -> Outcome {
    let place = |x: u8| format!("Transform {{ translation: glam::Vec3 {{ x: {x}.0 }} }}");
    let text = format!(
        "#Top {} CHILDREN [ #Bare -- #Moves {} CHILDREN [ #In {} ] ]",
        place(1),
        place(4),
        place(2),
    );
    let mut both = Both::new(&[("a.bsn", &text)])?;
    both.check()?;
    let (moves, bare) = (named(&both.view, "Moves"), named(&both.view, "Bare"));
    let into = |thing| Edit::Move {
        things: vec![moves],
        place: Place::FirstIn(Holder::Thing {
            thing,
            relationship: CHILDREN.to_owned(),
        }),
    };
    both.run(into(bare))?;
    both.check()?;
    let top = named(&both.view, "Top");
    both.run(into(top))?;
    both.check()?;
    // The same when the thing around it loses its place, and when that comes back.
    both.run(Edit::RemovePart {
        things: vec![moves],
        part: whole("Transform"),
    })?;
    both.check()?;
    both.run(Edit::AddPart {
        things: vec![moves],
        part: whole(&place(3)),
    })?;
    both.check()?;
    // A part of the scene goes there with everything in it, and comes back.
    let text = format!(
        "#Bare -- #Moves Transform CHILDREN [ #Around Transform CHILDREN [ #In {} ] ]",
        place(2),
    );
    let mut both = Both::new(&[("a.bsn", &text)])?;
    let (moves, bare) = (named(&both.view, "Moves"), named(&both.view, "Bare"));
    both.run(Edit::Move {
        things: vec![moves],
        place: Place::FirstIn(Holder::Thing {
            thing: bare,
            relationship: CHILDREN.to_owned(),
        }),
    })?;
    both.check()?;
    both.run(Edit::Move {
        things: vec![moves],
        place: Place::LastIn(Holder::Top),
    })?;
    both.check()
}

/// The things of another scene belong to nothing in the document, so nobody else removes them.
#[test]
fn what_a_base_brought_goes_with_it() -> Outcome {
    let bird = "#Nest Transform village::Birds [ #Crow Transform ] CHILDREN [ #Egg Transform ]";
    let mut both = Both::new(&[("a.bsn", "#Top :\"nest.bsn\""), ("nest.bsn", bird)])?;
    let count = |both: &Both, name: &str| {
        let world = both.view.world();
        let names = world.try_query::<&Name>();
        names.map_or(0, |mut names| {
            names.iter(world).filter(|it| it.as_str() == name).count()
        })
    };
    assert_eq!((count(&both, "Crow"), count(&both, "Egg")), (1, 1));
    let top = named(&both.view, "Top");
    both.run(Edit::Remove { things: vec![top] })?;
    assert_eq!((count(&both, "Crow"), count(&both, "Egg")), (0, 0));
    Ok(())
}

/// The view shows only what a game takes.
#[test]
fn another_scene_is_found_as_in_the_game() -> Outcome {
    let folder = tempfile::tempdir()?;
    let whole_path = folder.path().join("tree.bsn");
    let whole_path = whole_path.to_string_lossy().replace('\\', "/");
    for (path, is_there) in [
        ("tree.bsn", true),
        ("a/../tree.bsn", true),
        ("./tree.bsn", true),
        ("../assets/tree.bsn", false),
        (&*whole_path, false),
        ("project-0://tree.bsn", false),
        ("project-1://tree.bsn", false),
        ("tree.bsn#Part", false),
    ] {
        let text = format!("#Top -- #Uses :\"{path}\"");
        let both = Both::new(&[("a.bsn", &text), ("tree.bsn", "#Tree CHILDREN [ #Leaf ]")])?;
        both.check()?;
        assert_eq!(
            both.view()[1].children.len(),
            usize::from(is_there),
            "{path}"
        );
        assert_eq!(both.reasons().is_empty(), is_there, "{path}");
    }
    Ok(())
}

/// Until the other scene is read, what is in its thing stands nowhere.
#[test]
fn a_place_that_comes_with_another_scene_counts_for_everything_inside() -> Outcome {
    let place = "Transform { translation: glam::Vec3 { x: 4.0 } }";
    let inside = format!("#Middle Transform CHILDREN [ #In {place} ]");
    let text = format!("#Top :\"nest.bsn\" CHILDREN [ {inside} ]");
    let both = Both::new(&[("a.bsn", &text), ("nest.bsn", "#Nest Transform")])?;
    both.check()?;
    let stands = both
        .view
        .world()
        .get::<GlobalTransform>(named_entity(&both, "In"));
    assert_eq!(stands.ok_or("a place")?.translation().x, 4.0);
    Ok(())
}

/// Bevy follows a circle for ever.
#[test]
fn a_base_cannot_put_its_thing_into_another_one() -> Outcome {
    let nest = "#Nest Transform bevy_ecs::hierarchy::ChildOf(#Egg) CHILDREN [ #Egg Transform ]";
    let text = "#Top Transform CHILDREN [ #Home :\"nest.bsn\" ]";
    let both = Both::new(&[("a.bsn", text), ("nest.bsn", nest)])?;
    let world = both.view.world();
    let home = named_entity(&both, "Home");
    let parent = world.get::<ChildOf>(home).map(ChildOf::parent);
    assert_eq!(parent, Some(named_entity(&both, "Top")));
    both.check()
}

/// The desk names both for an open scene. This is for what only the files have.
#[test]
fn a_scene_that_is_inside_itself_is_named() -> Outcome {
    let both = Both::new(&[
        ("a.bsn", "#Top :\"b.bsn\""),
        ("b.bsn", "#One :\"c.bsn\""),
        ("c.bsn", "#Two :\"b.bsn\""),
    ])?;
    let reasons = both.reasons();
    let told = reasons
        .iter()
        .find(|(code, _)| *code == ReasonCode::ScenesInCircle);
    let (_, values) = told.ok_or_else(|| format!("{reasons:?}"))?;
    assert_eq!(*values, ["assets/b.bsn"]);
    Ok(())
}

/// Each file has few brackets, and together they would end the engine.
#[test]
fn a_scene_that_gets_too_deep_with_another_one_is_left_out() -> Outcome {
    let deep = |inside: &str, count: usize| {
        (0..count).fold(inside.to_owned(), |text, _| format!("CHILDREN [ {text} ]"))
    };
    for (count, is_told) in [(100, false), (200, true)] {
        let (outer, inner) = (deep(":\"b.bsn\"", count), deep("#Leaf", 100));
        let both = Both::new(&[("a.bsn", &outer), ("b.bsn", &inner)])?;
        let mut told = both.reasons().into_iter();
        let is_there = told.any(|(code, _)| code == ReasonCode::OtherSceneTooDeep);
        assert_eq!(is_there, is_told, "{count}");
    }
    Ok(())
}

#[test]
fn a_thing_that_moves_too_deep_loses_its_other_scene_until_it_comes_back() -> Outcome {
    let deep =
        |inside: &str| (0..200).fold(inside.to_owned(), |text, _| format!("CHILDREN [ {text} ]"));
    let (outer, inner) = (deep("#Bottom"), deep("#Leaf"));
    let text = format!("#Uses :\"b.bsn\" -- {outer}");
    let mut both = Both::new(&[("a.bsn", &text), ("b.bsn", &inner)])?;
    let (uses, bottom) = (named(&both.view, "Uses"), named(&both.view, "Bottom"));
    let is_shown = |both: &Both| {
        let shown = both.view.world().resource::<ShownScene>();
        shown.scene_of(uses).is_some()
    };
    assert!(is_shown(&both));
    let bottom = Holder::Thing {
        thing: bottom,
        relationship: CHILDREN.to_owned(),
    };
    for (place, is_there) in [
        (Place::FirstIn(bottom), false),
        (Place::LastIn(Holder::Top), true),
    ] {
        both.run(Edit::Move {
            things: vec![uses],
            place,
        })?;
        assert_eq!(is_shown(&both), is_there);
        let told = (ReasonCode::OtherSceneTooDeep, vec!["b.bsn".to_owned()]);
        assert!(both.reasons().contains(&told));
    }
    Ok(())
}

fn random_thing(depth: u32) -> BoxedStrategy<String> {
    let part = prop::sample::select(vec![
        "Link(#A)",
        "Link(#Leaf)",
        "Transform",
        "Transform { translation: glam::Vec3 { x: 4.0 } }",
        "Transform { scale: glam::Vec3 { y: 2.0 } }",
        STANDS,
        "Visibility",
        "Visibility::Hidden",
        ":\"tree.bsn\"",
        ":\"nest.bsn\"",
        "#A",
        "#B",
        "bevy_ecs::name::Name(\"Long name\")",
        "bevy_ecs::hierarchy::ChildOf(#A)",
    ]);
    let own = prop::collection::vec(part, 0..5);
    // Something has to stand there.
    let own = own.prop_map(|parts| match &parts[..] {
        [] => "#E".to_owned(),
        parts => parts.join(" "),
    });
    if depth == 0 {
        return own.boxed();
    }
    let inside = prop::collection::vec(random_thing(depth.saturating_sub(1)), 0..4);
    (own, inside)
        .prop_map(|(own, inside)| match &inside[..] {
            [] => own,
            inside => format!("{own} CHILDREN [ {} ]", inside.join(" -- ")),
        })
        .boxed()
}

/// The models of these tests are no files, so a game cannot load them.
const fn brings_no_model(edit: &Random) -> bool {
    edit.kind != 9 || edit.value % 7 < 5
}

fn random_scene() -> impl Strategy<Value = String> {
    let things = prop::collection::vec(random_thing(2), 1..3);
    things.prop_map(|things| things.join(" -- "))
}

/// Gives a thing another scene, or takes that away. Nothing happens to a scene without things.
fn change_base(app: &mut App, thing: prop::sample::Index, file: usize) {
    let all = things(app);
    if all.is_empty() {
        return;
    }
    let thing = *thing.get(&all);
    let key = scene(app).document().thing(thing).and_then(|thing| {
        let mut parts = thing.parts();
        let part = parts.find(|part| part.text().raw().starts_with(':'));
        part.map(|part| part.key().into_raw())
    });
    let things = vec![thing];
    let part = [":\"tree.bsn\"", ":\"nest.bsn\"", ":\"bare.bsn\""][file].to_owned();
    run(
        app,
        match key {
            Some(part) => Edit::RemovePart { things, part },
            None => Edit::AddPart { things, part },
        },
    );
}

proptest! {
    #![proptest_config(ProptestConfig {
        failure_persistence: None,
        ..ProptestConfig::with_cases(48)
    })]

    #[test]
    fn any_scene_is_the_same_in_the_view_and_in_a_game(text in random_scene()) {
        if time_is_over() {
            return Ok(());
        }
        let both = Both::new(&[("a.bsn", &text), ("tree.bsn", TREE), ("nest.bsn", NEST)]).unwrap();
        both.check().unwrap();
    }

    #[test]
    fn any_scene_is_the_same_as_in_a_game_after_any_edits(
        text in random_scene(),
        edits in prop::collection::vec(
            (any_edit().prop_filter("a model", brings_no_model), any::<prop::sample::Index>(), 0..9_usize),
            1..8,
        ),
    ) {
        if time_is_over() {
            return Ok(());
        }
        let files = [("a.bsn", &*text), ("tree.bsn", TREE), ("nest.bsn", NEST), ("bare.bsn", BARE)];
        let mut both = Both::new(&files).unwrap();
        for (edit, thing, base) in &edits {
            if *base < 3 {
                change_base(&mut both.view, *thing, *base);
            } else {
                does(&mut both.view, edit);
            }
            both.rest().unwrap();
        }
        // An empty file shows nothing in a game, so there is nothing to compare.
        prop_assume!(!things(&both.view).is_empty());
        both.text = scene(&both.view).document().write();
        fs::write(both.folder.path().join(PLACE), &both.text).unwrap();
        both.check().unwrap();
    }
}

/// A part with lists, as a game has it.
#[derive(Clone, Component, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Default)]
struct Way {
    points: Vec<u8>,
    walk: Walk,
}

#[derive(Clone, Debug, Default, PartialEq, Reflect)]
enum Walk {
    #[default]
    Not,
    Along {
        stops: Vec<u8>,
        speed: f32,
    },
}

const WAY: &str = "wrensmith_engine::scene::shown::tests::bases::Way";

#[test]
fn a_list_goes_over_the_one_of_the_scene_inside_as_in_the_game() -> Outcome {
    let list = "wrensmith_loader::List";
    let walk = format!(
        "wrensmith_engine::scene::shown::tests::bases::Walk::Along {{ stops: {list}(1, \"no\", 3), speed: 1.0 }}"
    );
    let inner = format!("#Nest {WAY} {{ points: {list}(1, 2, 3), walk: {walk} }}");
    let text = format!("#Top :\"nest.bsn\" {WAY} {{ points: {list}(9) }}");
    let more = |view: &mut App| {
        view.register_type::<Way>();
    };
    let mut both = Both::with(&[("a.bsn", &text), ("nest.bsn", &inner)], more)?;
    both.check()?;
    let way = |both: &Both| {
        let top = entity(&both.view, named(&both.view, "Top"));
        both.view.world().get::<Way>(top).cloned()
    };
    let along = |stops: &[u8], speed| Walk::Along {
        stops: stops.to_vec(),
        speed,
    };
    let expected = Way {
        points: vec![9],
        walk: along(&[1, 3], 1.0),
    };
    assert_eq!(way(&both), Some(expected));
    // The list would stand in this file then, and without the row that does not fit.
    let set = Edit::SetValue {
        things: vec![named(&both.view, "Top")],
        part: WAY.to_owned(),
        field: "walk.speed".parse()?,
        value: "2.0".to_owned(),
    };
    assert!(!run(&mut both.view, set));
    assert_eq!(scene(&both.view).document().write(), text);
    Ok(())
}

/// The file of the scene says nothing of the list, so its rows come from the scene inside before one changes.
#[test]
fn a_row_of_a_list_from_the_scene_inside_changes_as_in_the_game() -> Outcome {
    let inner = format!("#Nest {WAY} {{ points: wrensmith_loader::List(1, 2, 3) }}");
    let text = "#Top :\"nest.bsn\"";
    let more = |view: &mut App| {
        view.register_type::<Way>();
    };
    let mut both = Both::with(&[("a.bsn", text), ("nest.bsn", &inner)], more)?;
    let top = named(&both.view, "Top");
    let change = |change| -> Outcome<Edit> {
        Ok(Edit::ChangeList {
            things: vec![top],
            part: WAY.to_owned(),
            field: "points".parse()?,
            change,
        })
    };
    let points = |both: &Both| {
        let way = both.view.world().get::<Way>(entity(&both.view, top));
        way.map(|way| way.points.clone())
    };
    // The scene inside changed since somebody looked.
    let other = change(RowChange::Remove {
        at: 1,
        row: "3".to_owned(),
    })?;
    assert!(!run(&mut both.view, other));
    both.run(change(RowChange::Remove {
        at: 1,
        row: "2.0".to_owned(),
    })?)?;
    both.check()?;
    assert_eq!(points(&both), Some(vec![1, 3]));
    assert!(change_back(&mut both.view));
    let set = Edit::SetValue {
        things: vec![top],
        part: WAY.to_owned(),
        field: "points.2".parse()?,
        value: "9".to_owned(),
    };
    both.run(set)?;
    both.check()?;
    assert_eq!(points(&both), Some(vec![1, 2, 9]));
    Ok(())
}

fn change_back(view: &mut App) -> bool {
    change(view, |scene| scene.undo().ok().flatten())
}
