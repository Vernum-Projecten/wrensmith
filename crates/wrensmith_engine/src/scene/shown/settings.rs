// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The settings of the scene in the view, such as its background. They go with the scene, as in a game.

use std::any::TypeId;

use bevy::camera::ClearColor;
use bevy::ecs::reflect::ReflectResource;
use bevy::ecs::world::World;
use bevy::light::{DirectionalLightShadowMap, GlobalAmbientLight, PointLightShadowMap};
use bevy::reflect::{PartialReflect, ReflectMut, TypePath as _, TypeRegistration};
use wrensmith_bsn::{Part, PartKind};
use wrensmith_loader::SceneSettings;
use wrensmith_loader::host::{Setting, set};
use wrensmith_loader::values::find_type;
use wrensmith_scene::{Changes, ThingView};

use super::ShownScene;
use super::build::Builder;

/// The longest side of the picture of a shadow. A scene can ask for more than the graphics card has.
const MOST_SHADOW: usize = 4096;
/// The same for a lamp. It has six of them, and there can be many lamps.
const MOST_SHADOW_OF_A_LAMP: usize = 2048;

impl Builder<'_> {
    /// Sets what the scene says, when a thing with settings is among what changed.
    pub(super) fn follow_settings(
        &mut self,
        world: &mut World,
        shown: &mut ShownScene,
        changes: &Changes,
    ) {
        let edited = changes.parts.iter().map(|part| &part.thing);
        let touched = changes.added.iter().chain(edited).chain(&changes.removed);
        // The last one in the file wins.
        let touched = touched.chain(&changes.moved);
        let mut is_touched = false;
        for thing in touched {
            let had = shown.settings.remove(thing);
            let has = self
                .document
                .thing(*thing)
                .is_some_and(|it| has_settings(&it));
            if has {
                shown.settings.insert(*thing);
            }
            is_touched |= had || has;
        }
        if is_touched {
            self.set_settings(world, shown);
        }
    }

    fn set_settings(&mut self, world: &mut World, shown: &ShownScene) {
        let mut settings = Vec::new();
        // In the order of the file, because the last one wins, as in the game.
        let all = self.document.all_things().into_iter();
        for id in all.filter(|id| shown.settings.contains(id)) {
            let Some(thing) = self.document.thing(id) else {
                continue;
            };
            for view in thing.parts() {
                let Some(Part {
                    kind: PartKind::Component { path, fields },
                    ..
                }) = view.read()
                else {
                    continue;
                };
                let name = path.type_path().into_owned();
                let found = find_type(self.registry, &name);
                let Some((kind, _)) = found.filter(|(kind, _)| shows(kind)) else {
                    continue;
                };
                let parts = [(path, fields)];
                let whole = self.value(shown, id, kind, &parts, &mut Vec::new());
                let [(_, fields)] = parts;
                if let Some(mut whole) = whole {
                    let is_lamp = kind.type_id() == TypeId::of::<PointLightShadowMap>();
                    let most = if is_lamp {
                        MOST_SHADOW_OF_A_LAMP
                    } else {
                        MOST_SHADOW
                    };
                    limit_shadow(&mut *whole, most);
                    settings.push(Setting::new(kind.type_id(), whole, &[fields]));
                }
            }
        }
        set(world, None, settings);
    }
}

/// Whether a resource is a setting of the scene, and no mistake on its thing.
pub(super) fn is_setting(thing: &ThingView<'_>, kind: &TypeRegistration) -> bool {
    kind.data::<ReflectResource>().is_some() && has_settings(thing)
}

fn has_settings(thing: &ThingView<'_>) -> bool {
    let name = SceneSettings::type_path();
    thing.parts().any(|part| part.key().raw() == name)
}

/// What a person sees in the view. The others would change the editor itself, such as the speed of its time.
fn shows(kind: &TypeRegistration) -> bool {
    [
        ClearColor::type_path(),
        GlobalAmbientLight::type_path(),
        DirectionalLightShadowMap::type_path(),
        PointLightShadowMap::type_path(),
    ]
    .contains(&kind.type_info().type_path())
}

fn limit_shadow(whole: &mut dyn PartialReflect, most: usize) {
    if let ReflectMut::Struct(whole) = whole.reflect_mut()
        && let Some(size) = whole.field_mut("size")
        && let Some(size) = size.try_downcast_mut::<usize>()
    {
        *size = (*size).clamp(1, most);
    }
}
