// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Every change of the scene and of its file is in the joined scene or in a question.

use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;
use proptest::sample::Index;

use super::tests::{choose, choose_all, joined, remove, run, set};
use super::*;
use crate::command::{Author, Command, Edit, Holder, Place};
use crate::file::{Fingerprint, Recovery, SceneName};
use crate::history::{Done, OpenScene, StepId};

/// A thing as a person means it. Its part `Id` never changes, so it tells which one it is whatever it is called.
#[derive(Clone, Debug)]
struct Meant {
    id: String,
    owner: Option<String>,
    name: String,
    values: BTreeMap<&'static str, String>,
    /// The thing that its value points to, and the name in that value.
    to: Option<String>,
    to_name: String,
    comment: Option<String>,
}

/// Reads what a scene means, in the order of the file.
fn meant(text: &str) -> Vec<Meant> {
    let document = Document::read(text).unwrap_or_else(|mistake| panic!("{mistake}\n{text}"));
    let part = |thing: ThingId, key: &str| {
        let mut parts = document.thing(thing).unwrap().parts();
        let part = parts.find(|part| part.key().raw() == key)?;
        Some(part.text().into_raw())
    };
    let name = |thing: ThingId| {
        let name = document.thing(thing).unwrap().name();
        name.map_or_else(String::new, Foreign::into_raw)
    };
    let all = document.all_things();
    let each = all.iter().map(|thing| {
        let to = part(*thing, "To").unwrap();
        let to = to
            .trim_start_matches("To(#")
            .trim_end_matches(')')
            .to_owned();
        // A value means the name behind `#`.
        let target = all.iter().find(|other| {
            part(**other, "#").is_some_and(|name| name.trim_start_matches('#') == to)
        });
        let parts = &document.tree.things.get(thing).unwrap().parts;
        let comment = parts
            .iter()
            .find(|part| part.core().starts_with("Id"))
            .unwrap();
        let comment = comment.trail().trim().to_owned();
        let owner = document.thing(*thing).unwrap().owner();
        Meant {
            id: part(*thing, "Id").unwrap(),
            owner: owner.map(|(owner, _)| part(owner, "Id").unwrap()),
            name: name(*thing),
            values: BTreeMap::from([
                ("A", part(*thing, "A").unwrap_or_default()),
                ("B", part(*thing, "B").unwrap_or_default()),
            ]),
            to: target.map(|target| part(*target, "Id").unwrap()),
            to_name: to,
            comment: (!comment.is_empty()).then_some(comment),
        }
    });
    each.collect()
}

fn with_id<'m>(all: &'m [Meant], id: &str) -> Option<&'m Meant> {
    all.iter().find(|it| it.id == id)
}

/// Whether another thing has the same name. No value can point to both then.
fn shares_its_name(all: &[Meant], id: &str) -> bool {
    let name = with_id(all, id).map(|it| &it.name);
    all.iter().filter(|it| Some(&it.name) == name).count() > 1
}

/// Says which changes of one side are neither in the joined scene nor in a question.
fn lost(
    start: &[Meant],
    side: &[Meant],
    versions: &[&[Meant]],
    joined: &[Meant],
    asked: &[(String, Topic)],
) -> Vec<String> {
    // A question about a thing is also about what is in it.
    let is_asked = |id: &str, topics: &[Topic]| {
        asked.iter().any(|(of, topic)| {
            let is_above = |all: &[Meant]| {
                let above =
                    std::iter::successors(with_id(all, id), |it| with_id(all, it.owner.as_ref()?));
                above.take(20).any(|it| it.id == *of)
            };
            let is_whole = *topic == Topic::Exists && versions.iter().any(|all| is_above(all));
            is_whole || (of == id && topics.contains(topic))
        })
    };
    let value = |part: &str| Topic::Value {
        part: part.to_owned(),
        field: "0".parse().unwrap(),
    };
    let part = |part: &str| Topic::Part(part.to_owned());
    let mut lost = Vec::new();
    for now in side {
        let id = &now.id;
        let was = with_id(start, id);
        let found: Vec<&Meant> = joined.iter().filter(|it| it.id == *id).collect();
        let mut look =
            |what: &str, is_new: bool, topics: &[Topic], is_it: &dyn Fn(&Meant) -> bool| {
                if is_new && !found.iter().any(|it| is_it(it)) && !is_asked(id, topics) {
                    lost.push(format!("{what} of {id}"));
                }
            };
        look("presence", was.is_none(), &[], &|_| true);
        let is_new = was.is_none_or(|was| was.name != now.name);
        // A name that is taken gets a number.
        let stem = |name: &str| {
            name.trim_end_matches(|letter: char| letter.is_ascii_digit())
                .to_owned()
        };
        look("name", is_new, &[Topic::Name], &|it| {
            stem(&it.name) == stem(&now.name)
        });
        let is_new = was.is_none_or(|was| was.owner != now.owner);
        let topics = [Topic::Place];
        // Two that would go into each other are one question.
        let owner = |it: &&Meant| with_id(side, it.owner.as_ref()?);
        let mut above = std::iter::successors(Some(now), owner);
        let owner_is_asked = above.any(|it| is_asked(&it.id, &topics));
        look("place", is_new && !owner_is_asked, &topics, &|it| {
            it.owner == now.owner
        });
        for (key, text) in &now.values {
            let is_new = was.is_none_or(|was| was.values[key] != *text);
            look(key, is_new, &[value(key), part(key)], &|it| {
                it.values[key] == *text
            });
        }
        // A value can also find another thing because the first one with that name went. Nobody changed it then.
        let is_new = now.to.is_some()
            && was.is_none_or(|was| was.to != now.to && was.to_name != now.to_name);
        // What it points to can be a question too.
        let target_is_asked = now.to.as_ref().is_some_and(|to| {
            is_asked(to, &[]) || shares_its_name(joined, to) && is_asked(to, &[Topic::Name])
        });
        let topics = [value("To"), part("To")];
        look("target", is_new && !target_is_asked, &topics, &|it| {
            it.to == now.to
        });
        let is_new = now.comment.is_some() && was.is_none_or(|was| was.comment != now.comment);
        look("comment", is_new, &[], &|it| it.comment == now.comment);
    }
    for was in start.iter().filter(|was| with_id(side, &was.id).is_none()) {
        // One with another name and another value counts as a new thing. So does one without a name when its list has
        // more or fewer of them.
        let is_there = joined
            .iter()
            .any(|it| it.id == was.id && !it.name.is_empty() && it.name == was.name);
        if is_there && !is_asked(&was.id, &[]) {
            lost.push(format!("deletion of {}", was.id));
        }
    }
    // The order of two that were in one list before, and are in it now.
    let place = |all: &[Meant], id: &str| all.iter().position(|it| it.id == id);
    for (one, two) in side
        .iter()
        .flat_map(|one| side.iter().map(move |two| (one, two)))
    {
        let places = [start, side, joined].map(|all| {
            let (first, second) = (with_id(all, &one.id)?, with_id(all, &two.id)?);
            // With another name and another value it is a new thing, at a place of its own.
            let is_it = |it: &Meant, other: &Meant| {
                let was = with_id(start, &it.id);
                !it.name.is_empty() && it.name == other.name
                    || was.is_some_and(|was| !was.name.is_empty() && was.name == it.name)
            };
            let is_one_list = first.owner == second.owner
                && first.owner == one.owner
                && is_it(first, one)
                && is_it(second, two);
            is_one_list.then(|| place(all, &one.id) < place(all, &two.id))
        });
        if let [Some(was), Some(now), Some(is)] = places
            && was != now
            && is != now
        {
            let in_list = side.iter().filter(|it| it.owner == one.owner);
            let mut in_list = in_list.map(|it| &it.id);
            if !in_list.any(|id| is_asked(id, &[Topic::Place, Topic::Order])) {
                lost.push(format!("order of {} and {}", one.id, two.id));
            }
        }
    }
    lost
}

/// One edit of a person or of another program.
type Small = (u8, Index, Index, usize);

const NAMES: [&str; 5] = ["Door", "Rock", "Gate", "Well", "Owl"];

fn small() -> impl Strategy<Value = Small> {
    (0_u8..13, any::<Index>(), any::<Index>(), 0_usize..5)
}

/// The other program only gives names that are new to its file. When a thing gets the name of another one that goes, nobody
/// can tell which of the two it is.
fn new_name(scene: &OpenScene, pick: usize, id: usize) -> String {
    if (100..200).contains(&id) {
        return NAMES[pick].to_owned();
    }
    let name = ["Gate", "Well", "Wall", "Lane", "Bush"][pick];
    // One from before the save keeps its name for itself, also when it goes.
    if !(200..300).contains(&id) || scene.document().write().contains(name) {
        format!("{name}{id}")
    } else {
        name.to_owned()
    }
}

fn edit_a_little(scene: &mut OpenScene, (kind, one, two, pick): &Small, id: usize) {
    match kind {
        9 | 10 => return drop(scene.undo().unwrap()),
        11 => return drop(scene.redo().unwrap()),
        // Wrensmith ends without a word, and the work comes back.
        12 => {
            let kept = Recovery::of(scene, &SceneName::new("a.bsn", None));
            let back = Recovery::open(kept.bytes()).unwrap();
            assert!(!back.lost_steps);
            *scene = back.scene;
            return;
        }
        _ => {}
    }
    let all = scene.document().all_things();
    if all.is_empty() {
        return;
    }
    let (one, two) = (all[one.index(all.len())], all[two.index(all.len())]);
    let set = |part: &str, value: String| Edit::SetValue {
        things: vec![one],
        part: part.to_owned(),
        field: "0".parse().unwrap(),
        value,
    };
    let into = Holder::Thing {
        thing: two,
        relationship: "Children".to_owned(),
    };
    let edit = match kind {
        0 => set("A", id.to_string()),
        1 => {
            let Some(name) = scene.document().thing(two).unwrap().name() else {
                return;
            };
            set("To", format!("#{}", name.raw()))
        }
        2 => Edit::Rename {
            thing: one,
            name: Some(new_name(scene, *pick, id)),
        },
        3 | 4 => Edit::Move {
            things: vec![one],
            place: [Place::Before(two), Place::LastIn(into)][usize::from(*kind == 4)].clone(),
        },
        5 | 6 => Edit::Remove { things: vec![one] },
        7 => Edit::RemovePart {
            things: vec![one],
            part: "B".to_owned(),
        },
        _ => Edit::Add {
            place: [Place::After(two), Place::LastIn(into)][pick % 2].clone(),
            things: format!(
                "#{}\nId({id}) A(1) B(1) To(#Door)",
                new_name(scene, *pick, id)
            ),
        },
    };
    // One that does not fit changes nothing.
    drop(scene.run(&Command::new(Author::Person, vec![edit])));
}

const SMALL: &str = "\
#Door
Id(1) A(1) B(1) To(#Rock)
Children [
    #Rock
    Id(2) A(1) B(1) To(#Lamp)
    --
    #Lamp
    Id(3) A(1) B(1) To(#Door)
    --
    #Hut
    Id(4) A(1) B(1) To(#Owl)
]
--
#Oak
Id(5) A(1) B(1) To(#Oak)
--
#Owl
Id(6) A(1) B(1) To(#Rock)
--
#Hill
Id(7) A(1) B(1) To(#Owl)
--
Id(8) A(1) B(1) To(#Owl)
--
Id(9) A(1) B(1) To(#Oak)
";

/// What the file has, and what both had last, apart from what the scene itself knows of it.
struct Model {
    file: String,
    both: String,
    /// The steps with work of the other program, each with what both had before it.
    taken: Vec<(StepId, String)>,
    /// Those that are in the file.
    in_file: BTreeSet<StepId>,
}

impl Model {
    /// Returns what both had last. When somebody undid a step that the file has, it is what both had before it.
    fn start(&self, scene: &OpenScene) -> &str {
        let is_done = |step: StepId| scene.step(step).is_some_and(|step| step.is_done);
        let mut taken = self.taken.iter();
        let undone = taken.find(|(step, _)| self.in_file.contains(step) && !is_done(*step));
        undone.map_or(&self.both, |(_, before)| before)
    }

    fn take(&mut self, scene: &OpenScene, before: String, done: &Done) {
        self.both.clone_from(&self.file);
        if let Some(step) = done.step {
            assert!(scene.step(step).is_some());
            self.taken.push((step, before));
        }
        self.has_what_is_done(scene);
    }

    /// Saves the scene. A person was asked when the file has what the scene lacks.
    fn save(&mut self, scene: &mut OpenScene) {
        if scene.lacks_work_of_others() {
            scene.keep_over(Fingerprint::of(self.file.as_bytes()));
        }
        let save = scene.to_save();
        self.file = save.text().to_owned();
        self.both.clone_from(&self.file);
        scene.was_saved(save.saved);
        self.has_what_is_done(scene);
    }

    /// The scene and the file are the same now. A step that somebody does again comes back with the next save.
    fn has_what_is_done(&mut self, scene: &OpenScene) {
        let steps = self.taken.iter().map(|(step, _)| *step);
        let is_done = |step: &StepId| scene.step(*step).is_some_and(|step| step.is_done);
        self.in_file = steps.filter(is_done).collect();
    }
}

/// What happens before the scene and the file go their own ways.
#[derive(Clone, Copy, Debug)]
enum Before {
    Person,
    /// The other program changes the file. Over edits, the person takes the file, or both, or keeps the scene.
    File,
    Save,
}

/// Works on a scene while the other program works on its file, and saves it. Returns what both had and the file has.
fn work_and_save(scene: &mut OpenScene, before: &[(Before, Small)]) -> Model {
    let mut model = Model {
        file: SMALL.to_owned(),
        both: SMALL.to_owned(),
        taken: Vec::new(),
        in_file: BTreeSet::new(),
    };
    for (at, (what, edit)) in before.iter().enumerate() {
        match what {
            Before::Person => edit_a_little(scene, edit, 10 + at),
            Before::Save => model.save(scene),
            Before::File => {
                let mut other = OpenScene::from_file(&model.file).unwrap();
                edit_a_little(&mut other, edit, 300 + at);
                model.file = other.document().write();
                let before = model.start(scene).to_owned();
                if let Ok(done) = scene.read_again(&model.file) {
                    model.take(scene, before, &done);
                } else if edit.3 < 2 {
                    let done = scene.read_again_over_edits(&model.file).unwrap();
                    model.take(scene, before, &done);
                } else if edit.3 < 4 {
                    let choices = choose_all(scene, &model.file, &[true, false]);
                    let done = scene.keep_both(&model.file, &choices).unwrap();
                    model.take(scene, before, &done);
                } else {
                    scene.keep_over(Fingerprint::of(model.file.as_bytes()));
                    model.save(scene);
                }
            }
        }
    }
    model.save(scene);
    model
}

fn happens() -> impl Strategy<Value = Before> {
    prop_oneof![
        3 => Just(Before::Person),
        2 => Just(Before::File),
        1 => Just(Before::Save),
    ]
}

proptest! {
    /// The rule that matters most: nothing that one of the two did goes without a word.
    #[test]
    fn every_change_is_in_the_joined_scene_or_a_question(
        before in prop::collection::vec((happens(), small()), 0..8),
        yours in prop::collection::vec(small(), 0..5),
        file in prop::collection::vec(small(), 0..5),
        comment in prop::option::weighted(0.3, 1_usize..8),
        sides in prop::collection::vec(any::<bool>(), 1..5),
    ) {
        let mut scene = OpenScene::from_file(SMALL).unwrap();
        let model = work_and_save(&mut scene, &before);
        // A question before can have been answered so that one thing is there twice. Then its `Id` tells nothing.
        let ids: Vec<String> = meant(&model.file).into_iter().map(|it| it.id).collect();
        prop_assume!(ids.iter().collect::<BTreeSet<_>>().len() == ids.len());
        let saved = scene.document().all_things();
        let mut other = OpenScene::from_file(&model.file).unwrap();
        for (at, edit) in yours.iter().enumerate() {
            edit_a_little(&mut scene, edit, 100 + at);

        }
        for (at, edit) in file.iter().enumerate() {
            edit_a_little(&mut other, edit, 200 + at);
        }
        let mut file = other.document().write();
        if let Some(id) = comment {
            file = file.replace(&format!("Id({id})"), &format!("Id({id}) /* look */"));
        }
        let yours = scene.document().write();

        let first = model.start(&scene).to_owned();
        prop_assert_eq!(&scene.common_start().text, &first);
        let now = scene.document().all_things().into_iter().zip(meant(&yours));
        let all = saved.into_iter().zip(meant(&model.file)).chain(now);
        let all = all.chain(scene.common_start().things.clone().into_iter().zip(meant(&first)));
        let ids: BTreeMap<ThingId, String> = all.map(|(thing, it)| (thing, it.id)).collect();

        let choices = choose_all(&scene, &file, &sides);
        let compared = scene.compare(&file, &choices).unwrap();
        let text = joined(&mut scene, &file, &choices);
        let asked = compared.clashes.iter().map(|clash| (ids.get(&clash.thing).cloned().unwrap_or_default(), clash.topic.clone()));
        let asked: Vec<_> = asked.collect();
        let [start, yours, other, now] = [&*first, &*yours, &*file, &*text].map(meant);
        let versions = [&*start, &*yours, &*other];
        for (who, side) in [("yours", &yours), ("file", &other)] {
            let lost = lost(&start, side, &versions, &now, &asked);
            prop_assert!(lost.is_empty(), "{who}: {lost:?}\n{asked:?}\n{text}");
        }
        // What nobody changed still means the same thing.
        for was in &start {
            let all = [&yours, &other, &now].map(|all| with_id(all, &was.id));
            let [Some(yours), Some(other), Some(is)] = all else {
                continue;
            };
            let target = was.to.as_ref().filter(|to| with_id(&now, to).is_some());
            // With a new name there it can count as another thing.
            let is_same = |it: &Meant| it.to == was.to && it.to_name == was.to_name;
            if target.is_some() && is_same(yours) && is_same(other) {
                prop_assert_eq!(&is.to, &was.to, "{}\n{}", was.id, text);
            }
        }
    }
}

/// What a review found.
#[test]
fn an_edit_after_undo_of_the_file_is_an_edit() {
    let first = "#Oak\nA(1)\n--\n#Rock\nA(1)\n";
    let mut scene = OpenScene::from_file(first).unwrap();
    let file = first.replace("#Oak\nA(1)", "#Oak\nA(2)");
    scene.read_again(&file).unwrap();
    scene.undo().unwrap();
    set(&mut scene, "Rock", "A", "0", "5");
    let text = joined(&mut scene, &file, &Choices::new());
    assert_eq!(text, file.replace("#Rock\nA(1)", "#Rock\nA(5)"));
}

#[test]
fn a_step_that_the_file_never_had_is_no_start() {
    let first = "#Oak\nA(1)\n--\n#Rock\nA(1)\n";
    let mut scene = OpenScene::from_file(first).unwrap();
    let save = |scene: &mut OpenScene| {
        let save = scene.to_save();
        scene.was_saved(save.saved);
    };
    set(&mut scene, "Rock", "A", "0", "5");
    save(&mut scene);
    let other = scene.document().write().replace("#Oak\nA(1)", "#Oak\nA(2)");
    scene.read_again(&other).unwrap();
    for _ in 0..2 {
        scene.undo().unwrap();
    }
    scene.keep_over(Fingerprint::of(other.as_bytes()));
    save(&mut scene);
    for _ in 0..2 {
        scene.redo().unwrap();
    }
    let file = first.replace("#Oak\nA(1)", "#Oak\nA(3)");
    scene.read_again_over_edits(&file).unwrap();
    for _ in 0..2 {
        scene.undo().unwrap();
    }
    let text = joined(&mut scene, &file, &Choices::new());
    assert_eq!(text, file.replace("#Rock\nA(1)", "#Rock\nA(5)"));
}

#[test]
fn undo_goes_back_past_a_step_that_was_undone_before() {
    let file = |size: u8| format!("#Oak\nA({size})\n");
    let mut scene = OpenScene::from_file(&file(1)).unwrap();
    for size in [2, 3] {
        scene.read_again(&file(size)).unwrap();
    }
    scene.undo().unwrap();
    scene.read_again_over_edits(&file(4)).unwrap();
    for _ in 0..2 {
        scene.undo().unwrap();
    }
    assert_eq!(scene.document().write(), file(1));
    let text = joined(&mut scene, &file(4), &Choices::new());
    assert_eq!(text, file(4), "only the file changed");
}

/// A slow disk: the person undoes and edits before the save is done.
#[test]
fn a_late_save_keeps_the_start() {
    let first = "#Oak\nA(1)\n--\n#Rock\nA(1)\n";
    let mut scene = OpenScene::from_file(first).unwrap();
    let file = first.replace("#Oak\nA(1)", "#Oak\nA(2)");
    scene.read_again(&file).unwrap();
    set(&mut scene, "Oak", "A", "0", "3");
    let save = scene.to_save();
    let file = save.text().to_owned();
    for _ in 0..2 {
        scene.undo().unwrap();
    }
    set(&mut scene, "Rock", "A", "0", "5");
    scene.was_saved(save.saved);
    let text = joined(&mut scene, &file, &Choices::new());
    assert_eq!(text, file.replace("#Rock\nA(1)", "#Rock\nA(5)"));
}

#[test]
fn an_edit_like_one_that_was_undone_keeps_the_list() {
    let first = "#Oak\nA(1)\n--\n#Rock\nA(1)\n";
    let mut scene = OpenScene::from_file(first).unwrap();
    set(&mut scene, "Oak", "A", "0", "7");
    remove(&mut scene, "Rock");
    let save = scene.to_save();
    scene.was_saved(save.saved);
    scene.read_again("#Oak\nA(2)\n").unwrap();
    scene.undo().unwrap();
    scene.undo().unwrap();
    remove(&mut scene, "Rock");
    for _ in 0..2 {
        assert!(scene.undo().unwrap().is_some(), "the list is there");
    }
    assert_eq!(scene.document().write(), first);
}

#[test]
fn redo_brings_no_start_back_that_the_file_lacks() {
    let first = "#Oak\nId(1)\n";
    let mut scene = OpenScene::from_file(first).unwrap();
    let with_tree = format!("{first}--\n#Tree\nId(2)\n");
    scene.read_again(&with_tree).unwrap();
    scene.undo().unwrap();
    scene.keep_over(Fingerprint::of(with_tree.as_bytes()));
    let save = scene.to_save();
    scene.was_saved(save.saved);
    scene.redo().unwrap();
    let text = joined(&mut scene, "#Oak\nId(3)\n", &Choices::new());
    assert!(text.contains("#Tree") && text.contains("Id(3)"), "{text}");
}

#[test]
fn two_orders_of_one_list_are_a_question() {
    let list = |names: [&str; 3]| {
        let things = names.map(|name| format!("#{name}\nId(1)\n"));
        things.join("--\n")
    };
    let file = list(["B", "A", "C"]);
    let own = list(["C", "A", "B"]);
    for (side, now) in [(Side::Yours, &own), (Side::File, &file)] {
        let mut scene = OpenScene::from_file(&list(["A", "B", "C"])).unwrap();
        let all = scene.document().all_things();
        let edit = Edit::Move {
            things: vec![all[2]],
            place: Place::Before(all[0]),
        };
        run(&mut scene, vec![edit]);
        let compared = scene.compare(&file, &Choices::new()).unwrap();
        assert_eq!(compared.clashes.len(), 1);
        assert_eq!(compared.clashes[0].topic, Topic::Order);
        assert_eq!(&joined(&mut scene, &file, &choose(&compared, side)), now);
    }
}

#[test]
fn a_deleted_thing_is_no_new_name_for_another_one() {
    let scene = |name: &str| format!("#{name}\nId(1) A(1)\n");
    let mut open = OpenScene::from_file(&scene("Rock")).unwrap();
    set(&mut open, "Rock", "A", "0", "5");
    let compared = open.compare("#Lamp\nId(2) A(3)\n", &Choices::new());
    let compared = compared.unwrap();
    assert_eq!(compared.clashes.len(), 1);
    assert_eq!(compared.clashes[0].topic, Topic::Exists);
    let new = compared.clashes[0].renamed_to.as_ref();
    assert_eq!(new.map(|name| name.raw().as_str()), Some("Lamp"));
    assert!(!compared.brings_back);
}

#[test]
fn a_thing_and_one_in_it_can_get_new_names_together() {
    let first = "#Barn\nA(1)\nChildren [\n    #Door\n    To(#Barn)\n]\n";
    let mut scene = OpenScene::from_file(first).unwrap();
    set(&mut scene, "Barn", "A", "0", "5");
    let file = first.replace("Barn", "Hall").replace("Door", "Gate");
    let text = joined(&mut scene, &file, &Choices::new());
    assert_eq!(text, file.replace("A(1)", "A(5)"));
}

#[test]
fn two_alike_with_new_names_are_known_by_what_is_in_them() {
    let side = |name: &str, inside: &str, size: u8| {
        format!("#{name}\nA({size})\nChildren [\n    #{inside}\n    B(1)\n]\n")
    };
    let both = |one: String, two: String| format!("{one}--\n{two}");
    let first = both(side("Left", "Lamp", 1), side("Right", "Bell", 1));
    let edited = || {
        let mut scene = OpenScene::from_file(&first).unwrap();
        set(&mut scene, "Left", "A", "0", "5");
        scene
    };
    let file = both(side("East", "Bell", 1), side("West", "Lamp", 1));
    let text = joined(&mut edited(), &file, &Choices::new());
    assert_eq!(text, both(side("East", "Bell", 1), side("West", "Lamp", 5)));
    // Nobody can tell which is which, so it is a question.
    let file = both(side("East", "Horn", 1), side("West", "Drum", 1));
    let compared = edited().compare(&file, &Choices::new()).unwrap();
    assert_eq!(compared.left_to_choose(), 1);
}

/// A choice is about what the person saw.
#[test]
fn a_choice_ends_when_the_file_has_another_value() {
    let scene = |value: u8| format!("#Rock\nA({value})\n");
    let mut open = OpenScene::from_file(&scene(1)).unwrap();
    set(&mut open, "Rock", "A", "0", "5");
    let compared = open.compare(&scene(2), &Choices::new()).unwrap();
    let choices = choose(&compared, Side::File);
    let left =
        |open: &OpenScene, file: &str| open.compare(file, &choices).unwrap().left_to_choose();
    assert_eq!(left(&open, &scene(2)), 0);
    assert_eq!(left(&open, &scene(3)), 1);
}

#[test]
fn a_deleted_thing_with_a_new_comment_is_a_question() {
    let mut open = OpenScene::from_file("#Oak\nA(1)\n--\n#Rock\nA(1)\n").unwrap();
    remove(&mut open, "Rock");
    let file = "#Oak\nA(1)\n--\n#Rock\n// keep this one\nA(1)\n";
    let compared = open.compare(file, &Choices::new()).unwrap();
    assert_eq!(compared.left_to_choose(), 1);
}
