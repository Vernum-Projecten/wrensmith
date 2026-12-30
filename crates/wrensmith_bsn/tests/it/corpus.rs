// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The scenes that Bevy tries its macro with.
//!
//! They come from <https://github.com/bevyengine/bevy/pull/24233>, which is open, at commit
//! `1eee5d4630f2e1d50380f00c32e15b39b779529b`.

use wrensmith_bsn::MistakeKind::{
    self, BracketsAroundThing, Code, CommaBetweenThings, FieldWithoutValue,
};
use wrensmith_bsn::read;

/// What only a macro can hold, with the line.
const REFUSED: &[(&str, MistakeKind, usize)] = &[
    ("bsn/cached_asset", Code, 2),
    ("bsn/closure_value", Code, 1),
    ("bsn/const_unsafe_values", MistakeKind::WrongSign, 1),
    ("bsn/deprecated_commas", BracketsAroundThing, 1),
    ("bsn/doc_example", Code, 6),
    ("bsn/enum_tuple_variant", Code, 1),
    ("bsn/example_ui", Code, 10),
    ("bsn/expr_value", Code, 2),
    ("bsn/field_shorthand", FieldWithoutValue, 1),
    ("bsn/missing_field", FieldWithoutValue, 1),
    ("bsn/name_then_name_component", Code, 1),
    ("bsn/nested_bsn_list_prop", Code, 2),
    ("bsn/observer", Code, 2),
    ("bsn/observer_move", Code, 1),
    ("bsn/parens_only", BracketsAroundThing, 1),
    ("bsn/scene_component_props", Code, 2),
    ("bsn/scene_expression", Code, 1),
    ("bsn/scene_list_expression", Code, 1),
    ("bsn/struct_update", Code, 1),
    ("bsn/template_closure", Code, 1),
    ("bsn/template_dot_expression", Code, 1),
    ("bsn/template_value", Code, 1),
    ("bsn/values", Code, 11),
    ("bsn_list/cross_reference", Code, 1),
    ("bsn_list/deprecated_commas", BracketsAroundThing, 1),
];

#[test]
fn the_scenes_of_bevy_are_read_when_they_hold_no_code() -> std::io::Result<()> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/scenes");
    let mut count = 0;
    for list in ["bsn", "bsn_list"] {
        for file in std::fs::read_dir(format!("{folder}/{list}"))? {
            let file = file?.path();
            let name = format!("{list}/{}", file.file_stem().unwrap().to_string_lossy());
            let text = std::fs::read_to_string(&file)?;
            let refused = read(&text).err().map(|found| (found.kind, found.line));
            let expected = REFUSED.iter().find(|(refused, ..)| *refused == name);
            let expected = expected.map(|(_, kind, line)| (*kind, *line));
            assert_eq!(refused, expected, "{name}");
            count += 1;
        }
    }
    assert_eq!(count, 46);
    Ok(())
}

#[test]
fn things_after_a_comma_are_refused_with_the_reason() {
    assert_eq!(
        read("Children [A, B]").unwrap_err().kind,
        CommaBetweenThings
    );
}
