// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::any::TypeId;

use bevy::app::{App, First, Last};
use bevy::asset::{Asset, AssetEvent, Handle};
use bevy::camera::ClearColor;
use bevy::camera::primitives::{Aabb, CascadesFrusta};
use bevy::camera::visibility::{
    CascadesVisibleEntities, CubemapVisibleEntities, DynamicSkinnedMeshBounds, VisibleEntities,
    VisibleMeshEntities,
};
use bevy::core_pipeline::prepass::PreviousViewData;
use bevy::ecs::change_detection::{DetectChanges as _, Res, ResMut};
use bevy::ecs::component::{ComponentId, ComponentInfo};
use bevy::ecs::message::{
    MessageReader, MessageRegistry, MessageUpdateSystems, ShouldUpdateMessages,
};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::IntoScheduleConfigs as _;
use bevy::ecs::system::{In, IntoSystem as _, Local, SystemChangeTick};
use bevy::ecs::world::World;
use bevy::gizmos::{GizmoAsset, GizmoHandles};
use bevy::image::{Image, TextureAtlasLayout};
use bevy::light::atmosphere::ScatteringMedium;
use bevy::light::cluster::Clusters;
use bevy::light::{Cascades, GlobalAmbientLight};
use bevy::mesh::Mesh;
use bevy::mesh::skinning::SkinnedMeshInverseBindposes;
use bevy::pbr::StandardMaterial;
use bevy::pbr::decal::ForwardDecalMaterial;
use bevy::picking::pointer::PointerInteraction;
use bevy::render::storage::ShaderBuffer;
use bevy::shader::Shader;
use bevy::sprite_render::{ColorMaterial, SpriteMeshMaterial, TilemapChunkMaterial};
use bevy::text::Font;
use bevy::transform::components::GlobalTransform;
use bevy::window::RequestRedraw;

use crate::picture::Outlook;
use crate::show::{GridLook, Helper};

/// How many more pictures follow the last change. Bevy needs up to two to bring in a picture or a
/// material whose parts came later.
const AFTERWARDS: u8 = 2;

/// The most rounds in a row without drawing in which something came from the app. A pointer that
/// moves for hours over a still view would otherwise fill the memory with its messages.
const LONGEST: u16 = 1000;

/// Whether the view needs a new picture.
#[derive(Debug, Default, Resource)]
pub(crate) struct Redraw {
    asked: bool,
    left: u8,
    drew: bool,
    /// The rounds without drawing in which the pointer moved.
    kept: u16,
}

impl Redraw {
    /// Asks for a picture in this round, or in the next one when this one drew already.
    pub(crate) const fn ask(&mut self) {
        self.asked = true;
    }

    /// Whether a picture was asked for that could not be drawn yet.
    pub(super) const fn is_asked(&self) -> bool {
        self.asked
    }

    /// Decides whether this round draws. What cannot be sent now stays asked for.
    pub(super) fn decide(&mut self, outlook: Outlook) -> bool {
        let wants = self.asked || outlook.owes || self.kept > LONGEST;
        self.drew = outlook.can_send && (wants || self.left > 0);
        self.asked = wants && !self.drew;
        if self.drew {
            self.left = if wants {
                AFTERWARDS
            } else {
                self.left.saturating_sub(1)
            };
            self.kept = 0;
        }
        self.drew
    }

    /// Notes that the last round did not draw, because another one follows right away.
    pub(super) const fn draws_later(&mut self) {
        self.drew = false;
    }

    /// Notes that a message came that asks for no picture by itself.
    pub(crate) const fn keep_message(&mut self) {
        self.kept = self.kept.saturating_add(1);
    }
}

pub(super) fn add_to(app: &mut App) {
    app.add_systems(First, keep_messages.before(MessageUpdateSystems));
    app.add_systems(
        Last,
        (
            notice_requests,
            notice_things.pipe(ask_if),
            notice_surroundings,
            (
                notice_asset::<Image>,
                notice_asset::<TextureAtlasLayout>,
                notice_asset::<Mesh>,
                notice_asset::<SkinnedMeshInverseBindposes>,
                notice_asset::<Font>,
                notice_lines,
                notice_asset::<ScatteringMedium>,
                notice_asset::<Shader>,
                notice_asset::<ShaderBuffer>,
            ),
            (
                notice_asset::<StandardMaterial>,
                notice_asset::<ForwardDecalMaterial<StandardMaterial>>,
                notice_asset::<ColorMaterial>,
                notice_asset::<SpriteMeshMaterial>,
                notice_asset::<TilemapChunkMaterial>,
                notice_asset::<GridLook>,
            ),
        ),
    );
}

/// Keeps the messages of Bevy until the part that draws has seen them.
///
/// Bevy drops a message in the second round after it was written, and this part does not run in
/// each one. A shader that was loaded meanwhile would never be used. Bevy has this switch for the
/// same reason, for systems with a fixed step.
fn keep_messages(redraw: Res<Redraw>, mut messages: ResMut<MessageRegistry>) {
    messages.should_update = if redraw.drew {
        ShouldUpdateMessages::Ready
    } else {
        ShouldUpdateMessages::Waiting
    };
}

fn notice_requests(mut requests: MessageReader<RequestRedraw>, mut redraw: ResMut<Redraw>) {
    if requests.read().count() > 0 {
        redraw.ask();
    }
}

/// Finds out whether a placed thing changed in any way, was made or is gone.
///
/// It looks at every component, so none can be forgotten here, also not one of a later Bevy.
/// Left out is only what Bevy works out itself in each round. A mistake in that list shows: the
/// view never comes to rest.
fn notice_things(world: &World, ticks: SystemChangeTick, mut seen: Local<Seen>) -> bool {
    let place = world.component_id::<GlobalTransform>();
    let archetypes = world.archetypes();
    let helper = world.component_id::<Helper>();
    let mut changed = false;
    seen.0.resize_with(archetypes.len(), Default::default);
    for (archetype, seen) in archetypes.iter().zip(&mut seen.0) {
        if !place.is_some_and(|place| archetype.contains(place)) {
            continue;
        }
        // Whoever changes what they follow asks for a picture.
        if helper.is_some_and(|helper| archetype.contains(helper)) {
            continue;
        }
        // What loses a component or goes away leaves its archetype. What comes in its place in
        // the same round is new, and that shows below.
        let count = archetype.entities().len();
        changed |= seen.count != count;
        seen.count = count;
        let watched = seen.watched.get_or_insert_with(|| {
            // Bevy works out the box around a model with a skeleton from its joints in each round.
            // They have a place, so they are watched themselves.
            let has_skeleton = world.component_id::<DynamicSkinnedMeshBounds>();
            let has_skeleton = has_skeleton.is_some_and(|mark| archetype.contains(mark));
            let is_box = |kind| has_skeleton && kind == Some(TypeId::of::<Aabb>());
            let is_watched = |id: &ComponentId| {
                let about = world.components().get_info(*id);
                let kind = about.map(ComponentInfo::type_id);
                kind.is_some_and(|kind| !is_worked_out(kind) && !is_box(kind))
            };
            archetype.iter_components().filter(is_watched).collect()
        });
        changed = changed
            || archetype.entities().iter().any(|thing| {
                world.get_entity(thing.id()).is_ok_and(|thing| {
                    watched.iter().any(|id| {
                        let marks = thing.get_change_ticks_by_id(*id);
                        marks.is_some_and(|marks| {
                            marks.is_changed(ticks.last_run(), ticks.this_run())
                        })
                    })
                })
            });
    }
    changed
}

/// What [`notice_things`] knows of each archetype.
#[derive(Default)]
struct Seen(Vec<Kind>);

#[derive(Default)]
struct Kind {
    count: usize,
    watched: Option<Box<[ComponentId]>>,
}

/// Whether Bevy writes this component in each round, from others that are watched.
pub(super) fn is_worked_out(kind: Option<TypeId>) -> bool {
    let worked_out = [
        TypeId::of::<Cascades>(),
        TypeId::of::<CascadesFrusta>(),
        TypeId::of::<CascadesVisibleEntities>(),
        TypeId::of::<Clusters>(),
        TypeId::of::<CubemapVisibleEntities>(),
        TypeId::of::<PointerInteraction>(),
        TypeId::of::<PreviousViewData>(),
        TypeId::of::<VisibleEntities>(),
        TypeId::of::<VisibleMeshEntities>(),
    ];
    kind.is_some_and(|kind| worked_out.contains(&kind))
}

fn ask_if(In(wanted): In<bool>, mut redraw: ResMut<Redraw>) {
    if wanted {
        redraw.ask();
    }
}

fn notice_surroundings(
    background: Res<ClearColor>,
    light: Res<GlobalAmbientLight>,
    mut redraw: ResMut<Redraw>,
) {
    if background.is_changed() || light.is_changed() {
        redraw.ask();
    }
}

fn notice_asset<A: Asset>(mut events: MessageReader<AssetEvent<A>>, mut redraw: ResMut<Redraw>) {
    if events.read().count() > 0 {
        redraw.ask();
    }
}

/// Notices lines that something in the scene keeps. The ones that a system draws anew in each round
/// are always new for Bevy, and that system asks when they really are.
fn notice_lines(
    mut events: MessageReader<AssetEvent<GizmoAsset>>,
    drawn: Option<Res<GizmoHandles>>,
    mut redraw: ResMut<Redraw>,
) {
    let mut drawn = drawn.iter().flat_map(|drawn| drawn.handles().values());
    let drawn: Vec<_> = drawn.by_ref().flatten().map(Handle::id).collect();
    let is_kept = |event: &AssetEvent<GizmoAsset>| match event {
        AssetEvent::Added { id } | AssetEvent::Modified { id } => !drawn.contains(id),
        _ => true,
    };
    if events.read().filter(|event| is_kept(event)).count() > 0 {
        redraw.ask();
    }
}

#[cfg(test)]
mod tests {
    use bevy::app::App;
    use bevy::camera::ClearColor;
    use bevy::ecs::entity::Entity;
    use bevy::ecs::message::Messages;
    use bevy::transform::components::Transform;
    use bevy::window::{CursorLeft, RequestRedraw};

    use super::super::tests::{READY, engine, round};
    use super::{AFTERWARDS, LONGEST, Outlook, Redraw};

    fn app() -> App {
        let mut app = engine();
        settle(&mut app);
        app
    }

    fn settle(app: &mut App) {
        let rounds = (0..100).take_while(|_| round(app)).count();
        assert!(rounds < 100, "it never stops to draw");
    }

    #[test]
    fn a_picture_that_lacked_something_is_drawn_again() {
        const OWES: Outlook = Outlook {
            owes: true,
            ..READY
        };
        let mut redraw = Redraw::default();
        assert!(!redraw.decide(READY));
        for _ in 0..10 {
            assert!(redraw.decide(OWES));
        }
        for _ in 0..AFTERWARDS {
            assert!(redraw.decide(READY));
        }
        assert!(!redraw.decide(READY));
    }

    #[test]
    fn what_cannot_be_sent_now_is_drawn_later() {
        const FULL: Outlook = Outlook {
            can_send: false,
            ..READY
        };
        let mut redraw = Redraw::default();
        redraw.ask();
        for _ in 0..10 {
            assert!(!redraw.decide(FULL));
            assert!(redraw.is_asked());
        }
        assert!(redraw.decide(READY));
        assert!(!redraw.is_asked());
    }

    #[test]
    fn a_still_world_draws_nothing() {
        let mut app = app();
        app.world_mut().spawn(Transform::default());
        assert!(round(&mut app), "a new thing is drawn");
        for _ in 0..AFTERWARDS {
            assert!(round(&mut app), "it settles");
        }
        for _ in 0..100 {
            assert!(!round(&mut app), "nothing happens");
        }
    }

    #[test]
    fn a_thing_that_moves_draws_as_long_as_it_moves() {
        let mut app = app();
        let thing = app.world_mut().spawn(Transform::default()).id();
        for _ in 0..50 {
            if let Some(mut place) = app.world_mut().get_mut::<Transform>(thing) {
                place.translation.x += 1.0;
            }
            assert!(round(&mut app));
        }
    }

    #[test]
    fn messages_wait_for_the_next_round_that_draws() {
        let mut app = app();
        settle(&mut app);
        let count = |app: &App| app.world().resource::<Messages<CursorLeft>>().len();
        let window = Entity::PLACEHOLDER;
        app.add_message::<CursorLeft>();
        app.world_mut().write_message(CursorLeft { window });
        for _ in 0..10 {
            assert!(!round(&mut app));
        }
        assert_eq!(count(&app), 1);
        app.world_mut().resource_mut::<Redraw>().ask();
        settle(&mut app);
        assert_eq!(count(&app), 0);
    }

    #[test]
    fn a_pointer_that_moves_for_hours_does_not_fill_the_memory() {
        let mut redraw = Redraw::default();
        let mut longest = 0;
        let mut without = 0;
        for _ in 0..10_000 {
            redraw.keep_message();
            without = if redraw.decide(READY) { 0 } else { without + 1 };
            longest = longest.max(without);
        }
        assert_eq!(longest, usize::from(LONGEST));
    }

    #[test]
    fn what_changes_or_goes_is_drawn() {
        let mut app = app();
        let thing = app.world_mut().spawn(Transform::default()).id();
        settle(&mut app);
        app.world_mut().despawn(thing);
        assert!(round(&mut app), "a thing that is gone");
        settle(&mut app);
        app.world_mut().write_message(RequestRedraw);
        assert!(round(&mut app), "a request");
        settle(&mut app);
        app.world_mut().resource_mut::<ClearColor>().0 = bevy::color::Color::WHITE;
        assert!(round(&mut app), "the background");
    }
}
