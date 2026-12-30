// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

use super::{
    Beside, DEEPEST, LARGEST_MODEL, MISFIT, MOST_WITHOUT_DATA, ONE_PART, Sizes, check_model,
};
use crate::scene::limits::Beyond;
use crate::scene::tests::png_header;

const LONGEST: u32 = 16384;

/// One file beside the model, `a.bin`.
struct File(Vec<u8>);

impl Beside for File {
    fn size(&self, name: &str) -> Option<u64> {
        self.read(name)
            .and_then(|bytes| bytes.len().try_into().ok())
    }

    fn note_picture(&self, _: &str) {}

    fn read(&self, name: &str) -> Option<Vec<u8>> {
        (name == "a.bin").then(|| self.0.clone())
    }
}

fn check_with(mut model: Value, beside: &File) -> Result<(), Beyond> {
    model["asset"] = json!({"version": "2.0"});
    check_model(model.to_string().as_bytes(), LONGEST, beside).map(drop)
}

fn check(model: Value) -> Result<(), Beyond> {
    check_with(model, &File(Vec::new()))
}

fn data(bytes: &[u8]) -> String {
    let text = STANDARD.encode(bytes);
    format!("data:application/octet-stream;base64,{text}")
}

const TOO_LARGE: Result<(), Beyond> = Err(Beyond::Model {
    most: LARGEST_MODEL,
});

/// Puts a model into the form of a `.glb` file.
fn binary(text: &str, data: &[u8]) -> Vec<u8> {
    let length = |bytes: usize| u32::try_from(bytes).expect("short").to_le_bytes();
    let mut text = text.as_bytes().to_vec();
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut bytes = b"glTF\x02\0\0\0".to_vec();
    bytes.extend(length(12 + 8 + text.len() + 8 + data.len()));
    bytes.extend(length(text.len()));
    bytes.extend(b"JSON");
    bytes.extend(text);
    bytes.extend(length(data.len()));
    bytes.extend(b"BIN\0");
    bytes.extend(data);
    bytes
}

fn chain(length: usize) -> Value {
    let node = |at| {
        if at < length {
            json!({"children": [at]})
        } else {
            json!({})
        }
    };
    json!({"nodes": (1..=length).map(node).collect::<Vec<_>>()})
}

#[test]
fn a_model_may_go_deep_but_not_for_ever() {
    assert_eq!(check(chain(DEEPEST)), Ok(()));
    let too_deep = Err(Beyond::Depth { most: DEEPEST });
    assert_eq!(check(chain(DEEPEST + 1)), too_deep);
    let mut model = chain(DEEPEST + 1);
    model["asset"] = json!({"version": "2.0"});
    let model = binary(&model.to_string(), &[]);
    assert_eq!(
        check_model(&model, LONGEST, &File(Vec::new())),
        Err(Beyond::Depth { most: DEEPEST })
    );
    for other in [&b"glTF\x02"[..], b"\x89PNG", b"{\"nodes\": 3}", b""] {
        let checked = check_model(other, LONGEST, &File(Vec::new()));
        assert_eq!(
            checked,
            Ok(Sizes::default()),
            "its reader says what is wrong"
        );
    }
}

#[test]
fn it_knows_what_a_model_unpacks_to() {
    let picture = png_header(1000, 1000, 8);
    let model = json!({"asset": {"version": "2.0"}, "nodes": [{}], "scenes": [{"nodes": [0]}],
        "images": [{"uri": data(&picture)}], "textures": [{"source": 0}, {"source": 0}],
        "buffers": [{"byteLength": 5, "uri": data(b"12345")}]});
    let size = check_model(model.to_string().as_bytes(), LONGEST, &File(Vec::new()));
    let made = 2 * 4_000_000 + ONE_PART;
    assert_eq!(size, Ok(Sizes { data: 5, made }));
}

#[test]
fn a_part_of_a_model_stands_in_one_place() {
    // Each level has two parts, and both hold the same two of the next one.
    let twice = |level: usize| json!({"children": [2 * level + 2, 2 * level + 3]});
    let mut nodes: Vec<_> = (0..17)
        .flat_map(|level| [twice(level), twice(level)])
        .collect();
    nodes.extend([json!({}), json!({})]);
    let no_tree = Err(Beyond::NoTree);
    assert_eq!(check(json!({"nodes": nodes})), no_tree);
    assert_eq!(check(json!({"nodes": [{"children": [0]}]})), no_tree);
    assert_eq!(
        check(json!({"nodes": [{"children": [1]}, {"children": [0]}]})),
        no_tree
    );
    assert_eq!(check(json!({"nodes": [{"children": [1, 1]}, {}]})), no_tree);
    let with_roots = |roots: Value| {
        check(json!({"nodes": [{"children": [1]}, {}], "scenes": [{"nodes": roots}]}))
    };
    assert_eq!(with_roots(json!([0, 0])), no_tree);
    assert_eq!(with_roots(json!([0, 1])), no_tree);
    assert_eq!(with_roots(json!([0])), Ok(()));
}

/// Every scene makes all its things again, and so does every part with the same shape.
#[test]
fn a_model_has_no_end_of_parts() {
    let nodes = vec![json!({"mesh": 0}); 2000];
    let roots: Vec<_> = (0..nodes.len()).collect();
    let model = |scenes: usize| {
        let scenes = vec![json!({"nodes": roots}); scenes];
        let shape = json!({"primitives": vec![json!({"attributes": {}}); 99]});
        check(json!({"nodes": nodes, "scenes": scenes, "meshes": [shape]}))
    };
    assert_eq!(model(1), Ok(()));
    assert_eq!(model(20), TOO_LARGE);
}

/// A model with one buffer of 120 bytes in one view, and this about its values.
fn with_values(accessor: Value) -> Result<(), Beyond> {
    check(json!({
        "buffers": [{"byteLength": 120, "uri": data(&[0; 120])}],
        "bufferViews": [{"buffer": 0, "byteLength": 120}],
        "accessors": [accessor],
    }))
}

#[test]
fn a_model_counts_only_what_its_data_holds() {
    let values = |count: u64| json!({"bufferView": 0, "componentType": 5126, "type": "VEC3", "count": count});
    assert_eq!(with_values(values(10)), Ok(()));
    assert_eq!(with_values(values(11)), Err(MISFIT));
    assert_eq!(with_values(values(u64::MAX)), Err(MISFIT));
    let view = json!({"buffer": 0, "byteLength": 121});
    let buffer = json!({"byteLength": 120, "uri": data(&[0; 120])});
    let model = json!({"buffers": [buffer], "bufferViews": [view]});
    assert_eq!(check(model), Err(MISFIT));
    let buffer = |length: u32| json!({"buffers": [{"byteLength": length, "uri": "a.bin"}]});
    let file = File(vec![0; 120]);
    assert_eq!(check_with(buffer(120), &file), Ok(()));
    assert_eq!(check_with(buffer(121), &file), Err(MISFIT));
}

#[test]
fn values_without_data_have_a_limit() {
    let part = json!({"bufferView": 0});
    let mut indices = part.clone();
    indices["componentType"] = json!(5125);
    let values = |count: u64| {
        let sparse = json!({"count": 1, "indices": indices, "values": part});
        json!({"componentType": 5126, "type": "SCALAR", "count": count, "sparse": sparse})
    };
    assert_eq!(with_values(values(MOST_WITHOUT_DATA >> 2_u32)), Ok(()));
    let too_many = Err(Beyond::Model {
        most: MOST_WITHOUT_DATA,
    });
    assert_eq!(with_values(values(900_000_000)), too_many);
    let mut lies = values(1);
    lies["sparse"]["count"] = json!(2);
    assert_eq!(with_values(lies), Err(MISFIT));
}

/// Bevy reads the values again for each piece that names them.
#[test]
fn a_model_uses_its_values_not_without_end() {
    let model = |pieces: usize, changes: usize| {
        let piece = json!({"attributes": {"POSITION": 0}, "targets": vec![json!({}); changes]});
        let (points, all) = (100_000, 1_200_000);
        check_with(
            json!({
                "buffers": [{"byteLength": all, "uri": "a.bin"}],
                "bufferViews": [{"buffer": 0, "byteLength": all}],
                "accessors": [
                    {"bufferView": 0, "componentType": 5126, "type": "VEC3", "count": points},
                ],
                "meshes": [{"primitives": vec![piece; pieces]}],
            }),
            &File(vec![0; all]),
        )
    };
    assert_eq!(model(100, 1), Ok(()));
    assert_eq!(model(8000, 0), TOO_LARGE);
    assert_eq!(model(1, 3000), TOO_LARGE);
}

/// The three places where a model keeps a picture.
#[test]
fn a_picture_inside_a_model_has_the_same_limits() {
    let check = |side: u32, textures: usize| {
        let picture = png_header(side, side, 8);
        let length = picture.len();
        let view = json!({"buffer": 0, "byteLength": length});
        let inside = json!([{"bufferView": 0, "mimeType": "image/png"}]);
        let textures = vec![json!({"source": 0}); textures];
        let own = json!({"images": [{"uri": data(&picture)}], "textures": textures});
        let mut beside = json!({"images": inside, "textures": textures, "bufferViews": [view]});
        beside["buffers"] = json!([{"byteLength": length, "uri": "a.bin"}]);
        let mut binary_model = beside.clone();
        binary_model["buffers"] = json!([{"byteLength": length}]);
        binary_model["asset"] = json!({"version": "2.0"});
        let binary_model = binary(&binary_model.to_string(), &picture);
        let file = File(picture);
        [
            check_with(own, &file),
            check_with(beside, &file),
            check_model(&binary_model, LONGEST, &file).map(drop),
        ]
    };
    assert_eq!(check(8192, 1), [Ok(()); 3]);
    assert_eq!(
        check(100_000, 1),
        [Err(Beyond::Side { longest: LONGEST }); 3]
    );
    assert_eq!(check(8192, 40), [TOO_LARGE; 3]);
}
