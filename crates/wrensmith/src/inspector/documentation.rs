// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The page on docs.rs about a component of Bevy.

use semver::Version;
use wrensmith_project::bevy::SUPPORTED;

use crate::bevy_names as names;

/// Where the documentation of every published crate stands.
pub(super) const DOCS: &str = "https://docs.rs/";

/// Returns what stands behind [`DOCS`] for a component of Bevy, and nothing for one of somebody else.
///
/// The name of a type has the modules of the code in it, and many of those are private and have no page. So this is the
/// search in the crate that the component is from, which finds it in every version.
/// <https://doc.rust-lang.org/rustdoc/read-documentation/search.html>
pub(super) fn page_of(kind: &str, version: Option<&Version>) -> Option<String> {
    let (of, _) = kind.split_once("::")?;
    if !names::is_crate_of_bevy(of) {
        return None;
    }
    // Bevy gives all its crates the same number. Cargo may add more behind a plus, which docs.rs does not have.
    let version = Version {
        build: semver::BuildMetadata::EMPTY,
        ..version.cloned().unwrap_or(SUPPORTED)
    };
    let name = names::short(kind);
    Some(format!("{of}/{version}/{of}/?search={name}"))
}

#[cfg(test)]
mod tests {
    use super::super::sample::{HOUSE, MATERIAL, PLACE};
    use super::*;

    #[test]
    fn a_component_of_bevy_has_a_page_for_the_version_of_the_game() {
        let version = Version::new(0, 20, 0);
        let page = page_of(PLACE, Some(&version)).unwrap();
        assert_eq!(
            page,
            "bevy_transform/0.20.0/bevy_transform/?search=Transform"
        );
        let page = page_of(MATERIAL, None).unwrap();
        assert_eq!(
            page,
            format!("bevy_pbr/{SUPPORTED}/bevy_pbr/?search=MeshMaterial3d")
        );
        for kind in [PLACE, MATERIAL] {
            let page = page_of(kind, None).unwrap();
            assert!(wrensmith_ui_open::is_page(&format!("{DOCS}{page}")));
        }
    }

    #[test]
    fn a_component_of_a_game_or_of_another_crate_has_none() {
        for kind in [HOUSE, "bevy_rapier3d::dynamics::RigidBody", "Transform", ""] {
            assert_eq!(page_of(kind, None), None, "{kind}");
        }
    }
}
