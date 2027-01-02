// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the file says of a thing while the 3D view is too busy to say its values.

use gpui_kit::SharedString;
use wrensmith_bsn::{Limits, PartKind, read_part};
use wrensmith_link::message::ThingContent;

use super::{Content, MATERIAL, Note, Part, of_type, place_first, without_values};
use crate::bevy_names::{self as names, MESH};
use crate::language::Text;

/// Returns what to show until the values come. `before` is what the panel has of the same thing: everything that the view
/// said stays, and what is new in the file stands where it will have its values. Only the view knows whether a part that
/// left the file is still there, such as the place that a lamp brings along.
pub(in super::super) fn coming(thing: &ThingContent, before: Option<&Content>) -> Content {
    let mut parts = before.map_or_default(|it| it.parts.clone());
    parts.retain(|part| part.note != Some(Note::Coming));
    let end = parts
        .iter()
        .rposition(|it| it.is_in_file && !is_left_out(it));
    let mut end = end.map_or(0, |at| at + 1);
    for part in &thing.parts {
        let Some(kind) = component(part.text.as_str()).filter(|it| !names::is_hidden(it)) else {
            continue;
        };
        let is_shown = parts.iter().any(|it| {
            let mut kinds = it.rows.iter().map(|row| &row.part).chain([&it.kind]);
            kinds.any(|kind| of_type(part.text.as_str(), kind).is_some())
        });
        if is_shown {
            continue;
        }
        // The material has its values below the mesh.
        if kind == MATERIAL
            && let Some(mesh) = parts.iter_mut().find(|it| it.kind == MESH)
        {
            mesh.title = SharedString::from(Text::new("inspector.mesh_and_material")).into();
            continue;
        }
        let part = Part {
            note: Some(Note::Coming),
            ..without_values(&kind)
        };
        parts.insert(end, part);
        end += 1;
    }
    place_first(&mut parts);
    let name = thing.thing.name.as_ref();
    Content {
        name: name.map_or_else(String::new, |name| name.as_str().to_owned()),
        parts,
        misfits: Vec::new(),
    }
}

/// Returns the type of a component. Another scene is none, and what it brings only the view knows.
fn component(text: &str) -> Option<String> {
    let PartKind::Component { path, .. } = read_part(text, Limits::default()).ok()?.kind else {
        return None;
    };
    let path = path.type_path();
    // A choice has its name behind the type.
    let of = path.rsplit_once("::").map(|(of, _)| of);
    let of = of.filter(|of| names::part(of).is_some());
    Some(of.unwrap_or(&path).to_owned())
}

/// Whether it is in the file and not in the view.
const fn is_left_out(part: &Part) -> bool {
    !matches!(part.note, None | Some(Note::NoValues | Note::Coming))
}
