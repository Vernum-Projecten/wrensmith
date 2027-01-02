// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The view and the selection, for whoever asks: the app, its menus or an agent.

use bevy::ecs::query::With;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::RunSystemOnce as _;
use bevy::ecs::world::World;
use bevy::math::{Dir3, EulerRot, Quat, Vec2, Vec3};
use bevy::transform::components::Transform;
use wrensmith_link::engine::Link;
use wrensmith_link::message::{
    Amount, CameraMove, CameraPlace, CameraStand, Event, HandleSpace, HandleTool, HelperKind,
    HideAndLock, PathInProject, Point, Position, ReadSelection, Refusal, Select, SelectWhat,
    Selection, Shading, ThingMove, ThingNumber, ViewChange, ViewSide, ViewState,
};
use wrensmith_scene::ThingId;

use crate::gaze::{
    Eye, Look, SPEEDS, Speed, Through, UpIsDown, go, go_at_once, go_on, has_no_nearer, leave,
    look_through, now, turn_of,
};
use crate::pace::Redraw;
use crate::scene::{self, ShownScene};
use crate::select::{self, Bodies, HiddenOrLocked, Selected};
use crate::show::Shown;
use crate::tools::{self, Aside, Group, Shift, Tools};
use crate::view::{self, ViewCamera};

/// The number of the last question that changed the view.
#[derive(Clone, Copy, Default, Resource)]
pub(super) struct Newest(pub(super) u64);

/// Returns how the view stands. Before there is a camera, it is the usual one.
pub(super) fn state(world: &mut World) -> ViewState {
    let mut state = ViewState::default();
    let tools = *world.resource::<Tools>();
    state.tool = tools.tool;
    state.space = tools.space;
    state.snaps = tools.snaps;
    state.steps = tools.steps;
    let shown = *world.resource::<Shown>();
    state.shading = shown.shading;
    state.has_wireframe = shown.has_wireframe;
    state.grid = shown.grid;
    state.lights = shown.lights;
    state.cameras = shown.cameras;
    state.empty = shown.empty;
    state.sky = shown.sky;
    state.after = world.get_resource::<Newest>().map_or(0, |it| it.0);
    state.up_is_down = world.resource::<UpIsDown>().0;
    state.speed = Amount::new(world.resource::<Speed>().0).unwrap_or_default();
    let mut cameras = world.query_filtered::<Eye, With<ViewCamera>>();
    if let Ok(camera) = cameras.single_mut(world) {
        state.is_flat = camera.is_flat;
        state.side = camera.gaze.side;
        state.camera = CameraStand {
            at: position(camera.place.translation),
            target: position(camera.look().target),
        };
        state.right = position(camera.place.rotation * Vec3::X);
        state.height = Amount::new(camera.look().height).unwrap_or_default();
    }
    let through = world.resource::<Through>().thing();
    state.through = through.map(|thing| ThingNumber(thing.number()));
    state
}

fn position(place: Vec3) -> Position {
    Position::new(place.x, place.y, place.z).unwrap_or_default()
}

/// What the app knows of the view: its scene, and how it stands.
pub(crate) type Known = Option<(Option<PathInProject>, ViewState)>;

/// Tells the app how the view stands when that is new. Returns what the app knows now.
pub(crate) fn tell(world: &mut World, link: &Link, known: Known) -> Known {
    let state = state(world);
    let scene = scene::in_view(world);
    if known
        .as_ref()
        .is_some_and(|(there, old)| there.as_ref() == scene && *old == state)
    {
        return known;
    }
    let scene = scene.cloned();
    let event = Event::ViewChanged {
        scene: scene.clone(),
        state,
    };
    if link.tell(event).is_err() {
        return known;
    }
    Some((scene, state))
}

pub(crate) fn change(world: &mut World, changes: &[ViewChange]) -> Result<ViewState, Refusal> {
    let mut tools = *world.resource::<Tools>();
    let mut shown = *world.resource::<Shown>();
    let mut speed = *world.resource::<Speed>();
    let mut up_is_down = *world.resource::<UpIsDown>();
    let is_step = |step: Amount| (step.get() > 0.0).then_some(());
    for change in changes {
        match *change {
            ViewChange::Tool(tool) if tool != HandleTool::Unknown => tools.tool = tool,
            ViewChange::Space(space) if space != HandleSpace::Unknown => tools.space = space,
            ViewChange::Snaps(snaps) => tools.snaps = snaps,
            ViewChange::Steps(steps) => {
                let all = [steps.distance, steps.angle, steps.scale];
                let are_steps: Option<()> = all.into_iter().map(is_step).collect();
                are_steps.ok_or(Refusal::NotUnderstood)?;
                tools.steps = steps;
            }
            ViewChange::Shading(Shading::Wireframe) if !shown.has_wireframe => {
                return Err(Refusal::NotOnThisCard);
            }
            ViewChange::Shading(shading) if shading != Shading::Unknown => shown.shading = shading,
            ViewChange::Helper { kind, shown: is } => match kind {
                HelperKind::Grid => shown.grid = is,
                HelperKind::Lights => shown.lights = is,
                HelperKind::Cameras => shown.cameras = is,
                HelperKind::Empty => shown.empty = is,
                HelperKind::Sky => shown.sky = is,
                _ => return Err(Refusal::NotUnderstood),
            },
            ViewChange::UpIsDown(is) => up_is_down = UpIsDown(is),
            ViewChange::Speed(wanted) => {
                is_step(wanted).ok_or(Refusal::NotUnderstood)?;
                speed = Speed(wanted.get().clamp(SPEEDS.0, SPEEDS.1));
            }
            _ => return Err(Refusal::NotUnderstood),
        }
    }
    let old = *world.resource::<Tools>();
    if (old.tool, old.space) != (tools.tool, tools.space) {
        // A drag has one meaning from its begin to its end.
        tools::let_go(world);
    }
    world.insert_resource(tools);
    world.insert_resource(shown);
    world.insert_resource(speed);
    world.insert_resource(up_is_down);
    world.resource_mut::<Redraw>().ask();
    Ok(state(world))
}

pub(crate) fn move_camera(world: &mut World, to: &CameraMove) -> Result<ViewState, Refusal> {
    match to {
        CameraMove::Through(thing) => {
            let is_one = look_through(world, ThingId::from_number(thing.0));
            is_one.then_some(()).ok_or(Refusal::NoSuchThing)?;
            return Ok(state(world));
        }
        CameraMove::Orbit { .. } | CameraMove::Pan { .. } | CameraMove::Zoom { .. } => {}
        // They go somewhere else, and the camera stays where it is.
        _ => {
            leave(world);
        }
    }
    let Some((look, side)) = now(world) else {
        return Ok(state(world));
    };
    match to {
        CameraMove::Back {} => {}
        CameraMove::Selection => {
            let scene = scene::in_view(world).cloned();
            let selected = world.resource::<Selected>();
            let things = scene.map_or_else(Vec::new, |scene| selected.of(&scene).to_vec());
            show_things(world, &things)?;
        }
        CameraMove::Things(things) => {
            if things.is_empty() {
                return Err(Refusal::NoSuchThing);
            }
            show_things(world, &numbered(things))?;
        }
        CameraMove::Everything => show_things(world, &[])?,
        CameraMove::Side(side) => {
            if *side == ViewSide::Unknown || is_flat(world) {
                return Err(Refusal::NotUnderstood);
            }
            let turn = turn_of(*side).unwrap_or(look.turn);
            go(world, Look { turn, ..look }, *side);
        }
        CameraMove::Stand(stand) => stand_at(world, look, *stand)?,
        CameraMove::Return(place) => return_to(world, look, *place)?,
        CameraMove::Orbit { right, up } => {
            if is_flat(world) {
                return Err(Refusal::NotUnderstood);
            }
            let turn = turned(look.turn, right.get(), up.get());
            go_on(world, Look { turn, ..look }, ViewSide::Free);
        }
        CameraMove::Pan { right, up } => {
            let unit = look.height / view::height(world);
            let by = look.turn * (Vec3::new(right.get(), up.get(), 0.0) * unit);
            let target = look.target + by;
            go_on(world, Look { target, ..look }, side);
        }
        CameraMove::Zoom { factor } => {
            if factor.get() <= 0.0 {
                return Err(Refusal::NotUnderstood);
            }
            if has_no_nearer(world) {
                return Ok(state(world));
            }
            go_on(world, look.nearer(look.target, factor.get()), side);
        }
        _ => return Err(Refusal::NotUnderstood),
    }
    Ok(state(world))
}

/// Returns the things with these numbers.
fn numbered(things: &[ThingNumber]) -> Vec<ThingId> {
    let things = things.iter();
    things.map(|thing| ThingId::from_number(thing.0)).collect()
}

fn is_flat(world: &mut World) -> bool {
    let mut cameras = world.query_filtered::<Eye, With<ViewCamera>>();
    cameras.single_mut(world).is_ok_and(|camera| camera.is_flat)
}

/// Turns a camera around what it looks at, in degrees.
fn turned(turn: Quat, right: f32, up: f32) -> Quat {
    use std::f32::consts::{FRAC_PI_2, TAU};
    let (yaw, pitch, _) = turn.to_euler(EulerRot::YXZ);
    let pitch = (pitch - (up % 360.0).to_radians()).clamp(-FRAC_PI_2, FRAC_PI_2);
    let yaw = (yaw + (right % 360.0).to_radians()) % TAU;
    Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0)
}

/// Returns how a camera is turned that stands like this.
fn turn_for(stand: CameraStand) -> Result<Quat, Refusal> {
    let (at, target) = (Vec3::from(stand.at.get()), Vec3::from(stand.target.get()));
    let direction = Dir3::new(target - at).map_err(|_same| Refusal::NotUnderstood)?;
    Ok(Transform::default().looking_to(direction, Vec3::Y).rotation)
}

fn stand_at(world: &mut World, look: Look, stand: CameraStand) -> Result<(), Refusal> {
    let (at, target) = (Vec3::from(stand.at.get()), Vec3::from(stand.target.get()));
    if is_flat(world) {
        go(world, Look { target, ..look }, ViewSide::Free);
        return Ok(());
    }
    let turn = turn_for(stand)?;
    let mut cameras = world.query_filtered::<Eye, With<ViewCamera>>();
    let height = cameras
        .single_mut(world)
        .map_or(look.height, |camera| camera.height_at(at.distance(target)));
    let look = Look {
        target,
        turn,
        height,
    };
    go(world, look, ViewSide::Free);
    Ok(())
}

/// Looks as the app says that the view looked before.
fn return_to(world: &mut World, look: Look, place: CameraPlace) -> Result<(), Refusal> {
    let CameraPlace {
        camera,
        side,
        height,
    } = place;
    if side == ViewSide::Unknown || height.get() <= 0.0 {
        return Err(Refusal::NotUnderstood);
    }
    let (turn, side) = if is_flat(world) {
        (look.turn, ViewSide::Free)
    } else if let Some(turn) = turn_of(side) {
        (turn, side)
    } else {
        (turn_for(camera)?, side)
    };
    let look = Look {
        target: Vec3::from(camera.target.get()),
        turn,
        height: height.get(),
    };
    go_at_once(world, look, side);
    Ok(())
}

/// Goes to some things, or to the whole scene without one.
fn show_things(world: &mut World, things: &[ThingId]) -> Result<(), Refusal> {
    let shown = world.resource::<ShownScene>();
    let mut entities = Vec::with_capacity(things.len());
    for thing in things {
        entities.push(shown.entity_of(*thing).ok_or(Refusal::NoSuchThing)?);
    }
    let is_whole = entities.is_empty();
    if is_whole {
        entities = shown.entities().collect();
    }
    let body = move |bodies: Bodies| {
        // A sun can stand far away from everything that it shines on.
        let seen = entities
            .iter()
            .filter(|entity| bodies.parts(**entity).next().is_some());
        let seen: Vec<_> = seen.collect();
        let all: Vec<_> = if seen.is_empty() || !is_whole {
            entities.iter().collect()
        } else {
            seen
        };
        let all = all.into_iter().filter_map(|entity| bodies.body(*entity));
        all.reduce(select::Body::with)
    };
    let body = world.run_system_once(body).ok().flatten();
    let (Some(body), Some((look, side))) = (body, now(world)) else {
        return Ok(());
    };
    let mut cameras = world.query_filtered::<Eye, With<ViewCamera>>();
    if let Ok(camera) = cameras.single_mut(world) {
        // Something without a body is shown with a metre around it.
        let radius = if body.radius() > 1e-4 {
            body.radius()
        } else if camera.is_flat {
            100.0
        } else {
            1.0
        };
        let height = camera.height_for(radius);
        let target = body.middle();
        go(
            world,
            Look {
                target,
                height,
                ..look
            },
            side,
        );
    }
    Ok(())
}

pub(crate) fn select(world: &mut World, question: Select) -> Result<Selection, Refusal> {
    let scene = &question.scene;
    let document = scene::document_of(world, scene)?;
    match question.what {
        SelectWhat::Things(things) => {
            let things = numbered(&things);
            if things.iter().any(|thing| document.thing(*thing).is_none()) {
                return Err(Refusal::NoSuchThing);
            }
            select::select(world, scene, things, question.how);
        }
        SelectWhat::All => {
            let things = select::all(world, scene, document);
            select::select(world, scene, things, question.how);
        }
        SelectWhat::At(at) => {
            let at = in_view(world, scene, at)?;
            select::select_at(world, at, question.how);
        }
        SelectWhat::Between(one, other) => {
            let corners = (in_view(world, scene, one)?, in_view(world, scene, other)?);
            select::select_between(world, corners, question.how);
        }
        _ => return Err(Refusal::NotUnderstood),
    }
    Ok(world.resource::<Selected>().message(scene))
}

/// Hides and locks these things of a scene and nothing else in it.
pub(super) fn hide_and_lock(world: &mut World, question: HideAndLock) {
    world.resource_mut::<HiddenOrLocked>().set(question);
    world.resource_mut::<Redraw>().ask();
}

/// Returns a place in the view in units of the interface.
pub(super) fn in_view(
    world: &mut World,
    scene: &PathInProject,
    at: Point,
) -> Result<Vec2, Refusal> {
    if scene::in_view(world) != Some(scene) {
        return Err(Refusal::NotInView);
    }
    Ok(Vec2::new(at.x(), at.y()) / view::scale(world))
}

pub(super) fn selection(world: &World, question: &ReadSelection) -> Result<Selection, Refusal> {
    scene::document_of(world, &question.scene)?;
    Ok(world.resource::<Selected>().message(&question.scene))
}

/// Returns the one thing that somebody asks about.
pub(super) fn one_of(
    world: &World,
    scene: &PathInProject,
    things: &[ThingNumber],
) -> Result<ThingId, Refusal> {
    let document = scene::document_of(world, scene)?;
    let [thing] = things else {
        return Err(Refusal::NotUnderstood);
    };
    let thing = ThingId::from_number(thing.0);
    document.thing(thing).ok_or(Refusal::NoSuchThing)?;
    if scene::in_view(world) != Some(scene) {
        return Err(Refusal::NotInView);
    }
    Ok(thing)
}

/// Finds the things that move together.
pub(super) fn group_of(
    world: &World,
    scene: &PathInProject,
    things: &[ThingNumber],
) -> Result<Group, Refusal> {
    let document = scene::document_of(world, scene)?;
    let things = numbered(things);
    if things.is_empty() || things.iter().any(|thing| document.thing(*thing).is_none()) {
        return Err(Refusal::NoSuchThing);
    }
    if scene::in_view(world) != Some(scene) {
        return Err(Refusal::NotInView);
    }
    // Something without a place cannot move, such as a thing that only holds settings.
    Group::of(world, &things, &Aside::new()).ok_or(Refusal::NoSuchThing)
}

/// Returns what has no place and keeps one of the things from moving, such as one that only holds settings.
pub(super) fn without_place(
    world: &World,
    scene: &PathInProject,
    things: &[ThingNumber],
) -> Result<Vec<ThingNumber>, Refusal> {
    if scene::in_view(world) != Some(scene) {
        return Err(Refusal::NotInView);
    }
    let without = tools::without_place(world, &numbered(things)).into_iter();
    let without = without.map(|thing| ThingNumber(thing.number()));
    Ok(without.collect())
}

/// Finds the same things, and what happens to all of them in the world.
pub(super) fn work_out(
    world: &World,
    scene: &PathInProject,
    (things, by, space): (&[ThingNumber], ThingMove, HandleSpace),
) -> Result<(Group, Shift), Refusal> {
    let group = group_of(world, scene, things)?;
    let space = match space {
        HandleSpace::World => Quat::IDENTITY,
        HandleSpace::Local => group.turn,
        _ => return Err(Refusal::NotUnderstood),
    };
    let by = match by {
        ThingMove::Move(by) => Shift::Move(space * Vec3::from(by.get())),
        ThingMove::Turn { axis, degrees } => {
            let axis = Dir3::new(space * Vec3::from(axis.get()));
            let axis = axis.map_err(|_nothing| Refusal::NotUnderstood)?;
            let angle = (degrees.get() % 360.0).to_radians();
            Shift::Turn(Quat::from_axis_angle(*axis, angle))
        }
        ThingMove::Scale(by) => Shift::Scale(Vec3::from(by.get()), group.turn),
        _ => return Err(Refusal::NotUnderstood),
    };
    Ok((group, by))
}
