// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Lists of values, such as the points of a way or the prices of a shop.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use bevy::reflect::TypeRegistration;

use super::*;
use crate::values::lists::has_no_order;

const MANY: &str = "wrensmith_loader::values::tests::lists::Many";

#[derive(Clone, Component, Debug, PartialEq, Reflect)]
#[reflect(Component, Default)]
struct Many {
    numbers: Vec<f32>,
    places: Vec<Vec3>,
    names: VecDeque<String>,
    deep: Vec<Vec<u8>>,
    maybe: Option<Vec<u8>>,
    grid: [[u8; 2]; 2],
    stops: Vec<(f32, Choice)>,
    prices: HashMap<String, f64>,
    days: BTreeMap<u8, Vec<u8>>,
    marks: HashSet<u8>,
    pictures: Vec<Handle<Image>>,
    things: Vec<Entity>,
    pair: (f32, u8),
    corners: [(u8, Vec<u8>); 1],
    best: Option<(u8, u8)>,
    trios: Vec<(u8, f32, String)>,
}

impl Default for Many {
    fn default() -> Self {
        Self {
            numbers: vec![1.0, 2.0, 3.0],
            places: Vec::new(),
            names: VecDeque::new(),
            deep: vec![vec![1, 2, 3]],
            maybe: Some(vec![1, 2, 3]),
            grid: [[1, 2], [3, 4]],
            stops: Vec::new(),
            prices: HashMap::from([("old".to_owned(), 1.0)]),
            days: BTreeMap::new(),
            marks: HashSet::from([1, 2]),
            pictures: Vec::new(),
            things: Vec::new(),
            pair: (1.0, 2),
            corners: [(1, vec![1, 2])],
            best: None,
            trios: Vec::new(),
        }
    }
}

fn app() -> App {
    let mut app = super::app();
    app.register_type::<Many>();
    app
}

fn many(fields: &str) -> (Many, Vec<String>) {
    let (made, misfits) = make(&app(), &[&format!("{MANY} {{ {fields} }}")]);
    (made.expect("a component"), misfits)
}

fn fits(fields: &str) -> Many {
    let (made, misfits) = many(&fields.replace("List", "wrensmith_loader::List"));
    assert_eq!(misfits, [""; 0], "{fields}");
    made
}

/// A file says all rows or none. So a shorter list leaves no row of the default behind.
#[test]
fn a_list_in_a_file_takes_the_place_of_the_whole_list() {
    assert_eq!(fits("numbers: List(7.5)").numbers, [7.5]);
    assert_eq!(fits("numbers: List()").numbers, [0.0; 0]);
    assert_eq!(fits("numbers: List(1, 2, 3, 4,)").numbers.len(), 4);
    assert_eq!(fits("deep: List(List(9), List())").deep, [vec![9], vec![]]);
    assert_eq!(fits("maybe: List(9)").maybe, Some(vec![9]));
    assert_eq!(fits("maybe: Some(List())").maybe, Some(vec![]));
    assert_eq!(fits("maybe: None").maybe, None);
    assert_eq!(
        fits("grid: List(List(5, 6), List(7, 8))").grid,
        [[5, 6], [7, 8]]
    );
    assert_eq!(fits("marks: List(3, 3)").marks, HashSet::from([3]));
    assert_eq!(fits("things: List(#Door)").things.len(), 1);
    assert_eq!(fits("pictures: List(\"a.png\", \"\")").pictures.len(), 2);
    // A row starts from the default of its type, and not from another row.
    let places = fits("places: List(glam::Vec3 { y: 2.0 }, glam::Vec3 { x: 1.0 })").places;
    assert_eq!(places, [Vec3::new(0.0, 2.0, 0.0), Vec3::new(1.0, 0.0, 0.0)]);
}

#[test]
fn a_pair_has_two_values() {
    let pair = |text: &str| fits(&text.replace("Pair", "wrensmith_loader::Pair"));
    let prices = pair("prices: List(Pair(\"egg\", 0.5), Pair(\"hen\", 9))").prices;
    let expected = [("egg".to_owned(), 0.5), ("hen".to_owned(), 9.0)];
    assert_eq!(prices, HashMap::from(expected));
    let days = pair("days: List(Pair(2, List(1, 2)), Pair(1, List()))").days;
    assert_eq!(days, BTreeMap::from([(1, vec![]), (2, vec![1, 2])]));
    let stops = pair("stops: List(Pair(0.5, Choice::Nothing), (1, Choice::Nothing))").stops;
    assert_eq!(stops, [(0.5, Choice::Nothing), (1.0, Choice::Nothing)]);
    assert_eq!(pair("pair: Pair(3, 4)").pair, (3.0, 4));
    let corners = pair("corners: List(Pair(3, List(9)))").corners;
    assert_eq!(corners, [(3, vec![9])]);
    assert_eq!(pair("best: Pair(3, 4)").best, Some((3, 4)));
}

#[test]
fn a_row_that_does_not_fit_is_left_out_with_its_place() {
    let (made, misfits) = many("numbers: wrensmith_loader::List(4, \"a\", 6)");
    assert_eq!(made.numbers, [4.0, 6.0]);
    assert!(misfits[0].contains("numbers.1"), "{misfits:?}");
    for (field, word) in [
        ("numbers: 3", "does not fit"),
        ("numbers: (1, 2)", "does not fit"),
        ("numbers: other::List(1)", "does not fit"),
        ("numbers: wrensmith_loader::List", "does not fit"),
        ("numbers: wrensmith_loader::List { a: 1 }", "does not fit"),
        ("numbers: wrensmith_loader::Pair(1, 2)", "does not fit"),
        ("grid: wrensmith_loader::List(1)", "the type needs 2"),
        ("grid: wrensmith_loader::List(1, 2, 3)", "it has 3 values"),
        ("pair: wrensmith_loader::List(3, 4)", "does not fit"),
        ("pair: wrensmith_loader::Pair(3)", "does not fit"),
        ("best: (3)", "a value is missing"),
    ] {
        let (made, misfits) = many(field);
        assert_eq!(made, Many::default(), "{field}");
        assert!(
            misfits.len() == 1 && misfits[0].contains(word),
            "{field}: {misfits:?}"
        );
    }
    let (made, misfits) = many("prices: wrensmith_loader::List(1)");
    assert!(made.prices.is_empty() && misfits[0].contains("here stands a pair"));
    let twice = "wrensmith_loader::Pair(\"a\", 1), wrensmith_loader::Pair(\"a\", 2)";
    let (made, misfits) = many(&format!("prices: wrensmith_loader::List({twice})"));
    assert_eq!(made.prices, HashMap::from([("a".to_owned(), 2.0)]));
    assert!(misfits[0].contains("twice"), "{misfits:?}");
}

/// What the app writes means the same when it is read, and is the same text in each run.
#[test]
fn a_list_that_is_written_reads_the_same() {
    let app = app();
    let first = Many {
        numbers: vec![0.1, -3.0],
        places: vec![Vec3::ONE],
        names: ["a \"b\"".to_owned()].into(),
        deep: vec![vec![], vec![7]],
        maybe: Some(vec![]),
        stops: vec![(0.5, Choice::Both(1.5, 2))],
        trios: vec![(1, 2.5, "c".to_owned()), (4, 5.0, String::new())],
        prices: ["egg", "hen", "cow"]
            .map(|name| (name.to_owned(), 1.5))
            .into(),
        days: BTreeMap::from([(3, vec![1])]),
        marks: [9, 4, 200].into(),
        ..Many::default()
    };
    let registry = app.world().resource::<AppTypeRegistry>().read();
    let text = |value: &Many| write(&registry, &files(&app), value).expect("it can be written");
    let written = text(&first);
    assert!(
        written.contains("marks: wrensmith_loader::List(200, 4, 9)"),
        "{written}"
    );
    let (again, misfits) = make::<Many>(&app, &[&written]);
    assert_eq!((again.as_ref(), misfits), (Some(&first), vec![]));
    assert_eq!(text(&first.clone()), written);
}

/// Bevy keeps them in a list that it cannot make from one that only looks like it.
#[cfg(feature = "bevy_camera")]
#[test]
fn the_layers_of_a_camera_read_and_write() {
    use bevy::camera::visibility::RenderLayers;

    let mut app = app();
    app.register_type::<RenderLayers>();
    let registry = app.world().resource::<AppTypeRegistry>().read();
    let layers = RenderLayers::from_layers(&[0, 3, 70]);
    let written = write(&registry, &files(&app), &layers).expect("it can be written");
    assert_eq!(make(&app, &[&written]), (Some(layers), vec![]), "{written}");
}

/// Bevy's reader refuses the whole file for a range or a letter in it, and makes no new `IndexSet`.
#[test]
fn a_list_that_nobody_could_read_again_is_not_written() {
    let mut app = app();
    app.register_type::<Vec<Strict>>()
        .register_type::<Vec<Range<f32>>>()
        .register_type::<Vec<char>>();
    let registry = app.world().resource::<AppTypeRegistry>();
    // Bevy registers an `IndexSet` like this, without a way to make one.
    let closed = TypeRegistration::of::<HashSet<i8>>();
    registry.write().add_registration(closed);
    let registry = registry.read();
    let text = |list: &dyn Reflect| write(&registry, &files(&app), list.as_partial_reflect());

    let strict = Strict {
        size: 1.0,
        count: 2,
    };
    assert_eq!(text(&HashSet::from([1_i8])), None);
    assert!(text(&vec![strict]).is_some());
    assert_eq!(text(&vec![0.0_f32..1.0]), None);
    assert_eq!(text(&vec!['a']), None);
}

/// A file would change without an edit, or lose the order that a person gave it.
#[test]
fn only_a_type_without_an_order_gets_one() {
    for (name, is_so) in [
        ("HashMap<String, f32>", true),
        ("EntityHashSet", true),
        ("BTreeMap<HashSet<u8>, u8>", false),
        ("IndexMap<String, HashSet<u8>>", false),
        ("IndexSet<u8, FixedHasher>", false),
    ] {
        assert_eq!(has_no_order(name), is_so, "{name}");
    }
}

#[derive(Clone, Component, Debug, Default, PartialEq, Reflect)]
#[reflect(Component, Default)]
struct Branch {
    #[reflect(default)]
    more: Vec<Branch>,
}

/// The threads of Bevy that load a scene have 2 MB.
#[test]
fn lists_as_deep_as_a_file_can_have_them_fit_a_small_thread() {
    let work = || {
        let mut app = app();
        app.register_type::<Branch>();
        let name = "wrensmith_loader::values::tests::lists::Branch";
        let (open, close) = (
            format!("{name} {{ more: wrensmith_loader::List("),
            ") }".to_owned(),
        );
        // Each has two brackets.
        let times = (0..Limits::default().depth).step_by(2).count();
        let text = open.repeat(times) + &close.repeat(times);
        let (made, misfits) = make::<Branch>(&app, &[&text]);
        assert_eq!(misfits, [""; 0]);
        let made = made.expect("a branch");
        let registry = app.world().resource::<AppTypeRegistry>().read();
        assert_eq!(write(&registry, &files(&app), &made), Some(text));
    };
    let thread = std::thread::Builder::new().stack_size(2 << 20).spawn(work);
    thread.expect("a thread").join().expect("it fits");
}
