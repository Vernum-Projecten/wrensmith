// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Our own list, `data/bevy/parts.toml`: the plain name, group and first values of each part.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::snapshot::Snapshot;

/// The ways of `wgpu` to talk to a graphics card.
const WAYS: [&str; 3] = ["dx12", "metal", "vulkan"];
/// The makers of graphics cards that the app can tell apart.
const MAKERS: [&str; 4] = ["amd", "apple", "intel", "nvidia"];

/// Says whether a person can read something there.
fn is_text(text: &str) -> bool {
    text.trim().ends_with('.')
}

/// The whole list.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Parts {
    /// The groups of the window "Add component", in order.
    pub groups: Vec<(String, String)>,
    /// What a person sees, by the name in Bevy.
    pub part: BTreeMap<String, Part>,
    /// What Bevy keeps for itself.
    pub inside_bevy: BTreeSet<String>,
    /// What people could use and the app does not offer, with the reason.
    pub not_offered: Vec<NotOffered>,
    /// What a computer has to have for some parts, by the word in `runs_on`.
    pub computer: BTreeMap<String, Computer>,
    /// What a part belongs on, by the word in `on`.
    pub thing: BTreeMap<String, Thing>,
    /// What a choice begins with, by its whole name.
    pub begins: BTreeMap<String, String>,
    /// The least of a number and sometimes the most, by its part and the way to it.
    #[serde(default)]
    pub limits: BTreeMap<String, Vec<String>>,
    /// Our name for a choice, and sometimes what it does, by its whole name.
    pub choice: BTreeMap<String, Vec<String>>,
    /// What Bevy makes of a whole file. A test loads one of each.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the test in `loaded.rs` reads it")
    )]
    pub file: BTreeMap<String, Vec<String>>,
    /// Parts that are there without a feature, and do nothing then.
    pub does_nothing: Vec<DoesNothing>,
}

/// Parts whose source does not say that they need a feature.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DoesNothing {
    /// The feature.
    pub without: String,
    /// The names in Bevy.
    pub parts: BTreeSet<String>,
}

/// Parts that are not offered.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotOffered {
    /// The reason that a person reads.
    pub because: String,
    /// The names in Bevy.
    pub parts: BTreeSet<String>,
}

/// What a computer has to have.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Computer {
    /// Each part that needs one of these features of Bevy runs on such a computer only.
    pub features: BTreeSet<String>,
    /// What a person reads when it is missing.
    pub say: String,
    /// What the graphics card has to offer, with the names of `wgpu`.
    #[serde(default)]
    pub abilities: BTreeSet<String>,
    /// The ways to talk to the card that work. Nothing means each of them.
    #[serde(default)]
    pub ways: BTreeSet<String>,
    /// The makers of the card. Nothing means each of them.
    #[serde(default)]
    pub makers: BTreeSet<String>,
    /// Words in the name of the card, and one of them has to be there. Nothing means each name.
    #[serde(default)]
    #[expect(dead_code, reason = "the app reads it, and it is no fact of Bevy")]
    pub names: BTreeSet<String>,
    /// The drivers that work, as Vulkan names them. Nothing means each of them.
    #[serde(default)]
    #[expect(dead_code, reason = "the app reads it, and it is no fact of Bevy")]
    pub drivers: BTreeSet<String>,
}

/// One component or resource.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    /// The name in our words.
    pub name: String,
    /// The key of its group.
    pub group: String,
    /// Where a person meets it.
    #[serde(rename = "use")]
    pub place: Place,
    /// What it does, in our own words.
    #[serde(default)]
    #[expect(dead_code, reason = "the app reads it, and it is no fact of Bevy")]
    pub says: Option<String>,
    /// How we read it. Without this, Bevy lists it.
    #[serde(default)]
    pub read: Read,
    /// What it belongs on, when it does nothing on other things.
    #[serde(default)]
    pub on: Option<String>,
    /// The features that `wrensmith_loader` needs for a part that it adds.
    #[serde(default)]
    pub loader: Vec<String>,
    /// What adds it, when no other part in Bevy brings it along.
    #[serde(default)]
    pub by: Option<String>,
    /// The features of Bevy that a project has to have, beside those that a new project has.
    #[serde(default)]
    pub needs: Vec<String>,
    /// The lines that a game has to have as well. The program `prove` builds and runs them.
    #[serde(default)]
    #[expect(dead_code, reason = "`build.rs` reads it for `prove`")]
    pub code: Vec<String>,
    /// A key of `computer`.
    #[serde(default)]
    pub runs_on: Option<String>,
    /// What a person has to do before, and the app cannot.
    #[serde(default)]
    pub before: Option<String>,
    /// What the app has to do in another way than for other parts.
    #[serde(default)]
    pub app: Option<String>,
    /// The values that a person has to give before it is added.
    #[serde(default)]
    pub choose: Vec<String>,
    /// What the other values get then: path and value, as Bevy writes it.
    #[serde(default)]
    pub start: Vec<(String, String)>,
    /// The values that show first: path, our name and the unit.
    #[serde(default)]
    pub first: Vec<Vec<String>>,
    /// The values that hardly anybody needs: path, our name and what it does.
    #[serde(default)]
    pub seldom: Vec<[String; 3]>,
    /// The values that keep their place below another one: path, our name and the unit.
    #[serde(default)]
    pub below: Vec<Vec<String>>,
    /// The ranges that have to go up from 0 to 1.
    #[serde(default)]
    pub shares: Vec<String>,
}

/// What a part belongs on.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Thing {
    /// What a person reads, such as "a lamp".
    pub say: String,
    /// It has a part of each list.
    pub has: Vec<Vec<String>>,
}

/// Where a person meets a part.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Place {
    /// In the window "Add component".
    Add,
    /// Beside another part, which brings it along or has a switch for it.
    With,
    /// In the settings of the scene.
    Scene,
    /// While the game plays.
    Play,
}

/// How we get its values.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Read {
    /// Bevy lists it.
    #[default]
    Listed,
    /// Bevy can read it, and we have to add it to the list of types.
    WeList,
    /// Bevy cannot read it, so we write its fields ourselves.
    Own,
    /// Bevy lists it when it is built with a feature that our tool cannot build.
    NotBuilt,
}

/// Whether a type of Bevy has this way to a value, also through the types inside it.
fn has_way(bevy: &Snapshot, ty: &str, way: &str) -> bool {
    let Some(kind) = bevy.types.get(ty) else {
        return false;
    };
    kind.fields.iter().any(|(name, field)| {
        let rest = way.strip_prefix(name.as_str());
        rest.is_some_and(|rest| {
            let inside = rest.strip_prefix('.');
            rest.is_empty() || inside.is_some_and(|rest| has_way(bevy, &field.ty, rest))
        })
    })
}

impl Parts {
    /// Says what is missing, unknown or written wrong.
    #[must_use]
    pub fn problems(&self, bevy: &Snapshot, about: &About) -> Vec<String> {
        let mut out = Vec::new();
        let shown = |role: &str| role == "component" || role == "resource";
        let in_bevy = bevy
            .types
            .iter()
            .filter(|(_, kind)| shown(&kind.role))
            .map(|(name, _)| name)
            .chain(bevy.unlisted.keys());
        let known: BTreeSet<&String> = in_bevy.collect();
        let not_offered = || self.not_offered.iter().flat_map(|it| &it.parts);
        let ours = self.part.keys().chain(&self.inside_bevy);
        let ours: BTreeSet<&String> = ours.chain(not_offered()).collect();
        for name in known.difference(&ours) {
            out.push(format!("new in Bevy, not in our list: {name}"));
        }
        for name in ours.difference(&known) {
            out.push(format!("in our list, not in Bevy: {name}"));
        }
        let mut seen = BTreeSet::new();
        let all = self.part.keys().chain(&self.inside_bevy);
        for name in all.chain(not_offered()).filter(|it| !seen.insert(*it)) {
            out.push(format!("twice in our list: {name}"));
        }
        for left in self.not_offered.iter().filter(|it| !is_text(&it.because)) {
            out.push(format!("no reason, not offered: {:?}", left.parts));
        }
        self.computers(about, &mut out);
        self.things(&known, &mut out);
        for name in self.begins.keys().chain(self.choice.keys()) {
            let (ty, choice) = name.rsplit_once("::").unwrap_or_default();
            let choices = bevy.types.get(ty).map(|it| &it.choices);
            if !choices.is_some_and(|all| all.iter().any(|it| it == choice)) {
                out.push(format!("a choice of our list is not in Bevy: {name}"));
            }
        }
        for (name, limits) in &self.limits {
            let mut ways = bevy.types.keys().filter_map(|ty| {
                let way = name.strip_prefix(ty.as_str())?;
                Some((ty, way.strip_prefix('.')?))
            });
            if !ways.any(|(ty, way)| has_way(bevy, ty, way)) {
                out.push(format!("a limit of our list is not in Bevy: {name}"));
            }
            let numbers = limits.iter().map(|it| it.parse::<f64>());
            let numbers: Result<Vec<f64>, _> = numbers.collect();
            if !numbers.is_ok_and(|all| matches!(all.len(), 1 | 2) && all.is_sorted()) {
                out.push(format!("a limit of our list is no number: {name}"));
            }
        }
        for (name, text) in &self.begins {
            if !text.starts_with(name.as_str()) {
                out.push(format!("`begins` has the text of another choice: {name}"));
            }
        }
        for (without, ty) in self
            .does_nothing
            .iter()
            .flat_map(|it| it.parts.iter().map(|ty| (&it.without, ty)))
            .filter(|(_, ty)| !self.part.contains_key(*ty))
        {
            out.push(format!(
                "does nothing without {without}, not in our list: {ty}"
            ));
        }
        let groups: BTreeSet<&str> = self.groups.iter().map(|(key, _)| key.as_str()).collect();
        let mut names = BTreeMap::new();
        for (ty, part) in &self.part {
            if !groups.contains(part.group.as_str()) {
                out.push(format!("no group {}: {ty}", part.group));
            }
            if let Some(other) = names.insert((&part.name, part.place == Place::Scene), ty) {
                out.push(format!("two parts are called {}: {other}, {ty}", part.name));
            }
            let in_loader = bevy.types.get(ty).and_then(|it| it.read);
            let listed = bevy.types.contains_key(ty) && in_loader.is_none();
            if listed != (part.read == Read::Listed) || in_loader.is_some_and(|it| it != part.read)
            {
                out.push(format!("`read` is wrong: {ty}"));
            }
            // The loader has a feature for a whole crate of Bevy, or for the piece of one that the part needs.
            let whole = ty.split("::").next().unwrap_or_default();
            let needs = bevy.types.get(ty).map(|it| it.needs.as_slice());
            let is_right = match in_loader {
                Some(_) => part.loader == [whole] || needs == Some(&part.loader[..]),
                None => part.loader.is_empty(),
            };
            if !is_right {
                out.push(format!("`loader` is wrong: {ty}"));
            }
            let role = bevy.types.get(ty).map(|it| &it.role);
            let role = role.or_else(|| bevy.unlisted.get(ty).map(|it| &it.role));
            if role.is_some_and(|it| (it == "resource") != (part.place == Place::Scene)) {
                out.push(format!("only a resource belongs to the scene: {ty}"));
            }
            if part.place == Place::With && part.by.is_none() && !bevy.is_brought(ty) {
                out.push(format!(
                    "nothing brings it along, say `by` what adds it: {ty}"
                ));
            }
            if part.before.as_deref().is_some_and(|it| !is_text(it)) {
                out.push(format!("`before` says nothing: {ty}"));
            }
            self.features(ty, part, bevy, &mut out);
            self.runs_on(ty, part, &mut out);
            given_values(ty, part, bevy, &mut out);
            if part.app.as_deref().is_some_and(|it| it.trim().is_empty()) {
                out.push(format!("`app` says nothing: {ty}"));
            }
            let mut paths: Vec<_> = part.seldom.iter().map(|[path, ..]| path).collect();
            paths.extend(&part.shares);
            paths.extend(part.below.iter().filter_map(|it| it.first()));
            for field in &part.first {
                let (2 | 3, Some(path)) = (field.len(), field.first()) else {
                    out.push(format!(
                        "a value needs a path, a name and maybe a unit: {ty}"
                    ));
                    continue;
                };
                paths.push(path);
            }
            for path in paths {
                let opaque = bevy.types.get(ty).is_some_and(|it| it.kind == "opaque");
                if known.contains(ty) && !opaque && !bevy.has_path(ty, path) {
                    out.push(format!("no value {path}: {ty}"));
                }
            }
        }
        out
    }

    /// Holds the features that we name against those that the source asks for.
    fn features(&self, ty: &str, part: &Part, bevy: &Snapshot, out: &mut Vec<String>) {
        let on = |name: &str| bevy.features.get(name).into_iter().flatten();
        let mut known: BTreeSet<&String> = on("default").collect();
        for (at, name) in part.needs.iter().enumerate() {
            let mut others = part.needs.iter().enumerate().filter(|(it, _)| *it != at);
            if !bevy.features.contains_key(name) {
                out.push(format!("no feature {name}: {ty}"));
            } else if known.contains(name) || others.any(|(_, it)| on(it).any(|it| it == name)) {
                out.push(format!("a project has the feature {name} already: {ty}"));
            }
        }
        let new_ones = known.clone();
        known.extend(part.needs.iter().flat_map(|it| on(it)));
        let listed = bevy.types.get(ty).map(|it| &it.needs);
        let needs = listed.or_else(|| bevy.unlisted.get(ty).map(|it| &it.needs));
        let needs: Vec<&String> = needs.into_iter().flatten().collect();
        let silent = self.does_nothing.iter();
        let silent = silent.filter(|it| it.parts.contains(ty));
        let silent: BTreeSet<&String> = silent.map(|it| &it.without).collect();
        for name in needs
            .iter()
            .chain(&silent)
            .filter(|it| !known.contains(*it))
        {
            out.push(format!("needs the feature {name}: {ty}"));
        }
        for name in part.needs.iter().filter(|it| !silent.contains(it)) {
            let brings = |it: &&String| !new_ones.contains(it) && needs.contains(it);
            if !on(name).any(|it| brings(&it)) {
                out.push(format!(
                    "nothing says why it needs the feature {name}: {ty}"
                ));
            }
        }
    }

    /// Holds the computer that we name against the features.
    fn runs_on(&self, ty: &str, part: &Part, out: &mut Vec<String>) {
        if let Some(word) = part.runs_on.as_ref()
            && !self.computer.contains_key(word)
        {
            out.push(format!("no computer {word}: {ty}"));
        }
        for (word, computer) in &self.computer {
            let needs_it = part.needs.iter().any(|it| computer.features.contains(it));
            if needs_it && part.runs_on.as_ref() != Some(word) {
                out.push(format!("runs only on the computer {word}: {ty}"));
            }
        }
    }

    /// Holds what the parts belong on against Bevy.
    fn things(&self, known: &BTreeSet<&String>, out: &mut Vec<String>) {
        let used: BTreeSet<_> = self.part.values().filter_map(|it| it.on.as_ref()).collect();
        for name in used.iter().filter(|it| !self.thing.contains_key(**it)) {
            out.push(format!("no thing {name:?} for `on`"));
        }
        for (name, thing) in &self.thing {
            if !used.contains(name) {
                out.push(format!("no part belongs on the thing {name:?}"));
            }
            if thing.say.trim().is_empty()
                || thing.has.is_empty()
                || thing.has.iter().any(Vec::is_empty)
            {
                out.push(format!("the thing {name:?} says nothing"));
            }
            for part in thing.has.iter().flatten().filter(|it| !known.contains(it)) {
                out.push(format!(
                    "the thing {name:?} has a part that is not in Bevy: {part}"
                ));
            }
        }
    }

    /// Holds what we say about a computer against what Bevy asks from it.
    fn computers(&self, about: &About, out: &mut Vec<String>) {
        for (word, computer) in &self.computer {
            let asked = about.abilities.get(word.as_str());
            if asked.unwrap_or(&BTreeSet::new()) != &computer.abilities {
                out.push(format!(
                    "Bevy asks for other abilities: computer {word}, {asked:?}"
                ));
            }
            if !is_text(&computer.say) {
                out.push(format!("`say` says nothing: computer {word}"));
            }
            let unknown = |given: &BTreeSet<String>, known: &[&str]| {
                let mut wrong = given.iter().filter(|it| !known.contains(&it.as_str()));
                wrong.next().cloned()
            };
            let wrong = unknown(&computer.ways, &WAYS).or(unknown(&computer.makers, &MAKERS));
            if let Some(wrong) = wrong {
                out.push(format!("the app does not know {wrong}: computer {word}"));
            }
            let mut parts = self.part.values();
            if !parts.any(|it| it.runs_on.as_ref() == Some(word)) {
                out.push(format!("no part runs on it: computer {word}"));
            }
        }
        for word in about
            .abilities
            .keys()
            .filter(|it| !self.computer.contains_key(**it))
        {
            out.push(format!("Bevy asks for abilities, and we do not: {word}"));
        }
    }
}

/// Holds the values that a person or the app gives against a part without a start value.
fn given_values(ty: &str, part: &Part, bevy: &Snapshot, out: &mut Vec<String>) {
    // Every value, and those that Bevy has no start for.
    let (fields, open): (BTreeSet<&String>, BTreeSet<&String>) =
        match (bevy.types.get(ty), bevy.unlisted.get(ty)) {
            (Some(kind), _) => {
                let open = kind.fields.iter().filter(|(_, it)| it.start.is_none());
                let open = open.filter(|_| kind.start.is_none());
                let open = open.map(|(path, _)| path).collect();
                (kind.fields.keys().collect(), open)
            }
            (None, Some(source)) => {
                let open = source.fields.keys().filter(|_| source.start.is_none());
                (source.fields.keys().collect(), open.collect())
            }
            (None, None) => return,
        };
    let paths = part.start.iter().map(|(path, _)| path);
    let given: BTreeSet<&String> = part.choose.iter().chain(paths).collect();
    for path in given.difference(&fields) {
        out.push(format!("no value {path} to give: {ty}"));
    }
    if matches!(part.place, Place::Add | Place::Scene) {
        for path in open.difference(&given) {
            out.push(format!("nobody gives the value {path}: {ty}"));
        }
    }
}

/// What we know about Bevy beside its types.
pub struct About {
    /// What the graphics card has to offer, by the key of `computer`.
    pub abilities: BTreeMap<&'static str, BTreeSet<String>>,
}

#[cfg(test)]
mod tests {
    use super::{About, Parts};
    use crate::snapshot::Snapshot;

    /// What is wrong with a lamp that is written like this.
    fn wrong(lines: &str) -> Vec<String> {
        wrong_with("", lines)
    }

    /// The same, for a lamp of which Bevy says this too.
    fn wrong_with(says: &str, lines: &str) -> Vec<String> {
        let bevy = r#"{"bevy": "1", "unlisted": {},
                "features": {"default": ["default", "look"], "look": ["look"],
                             "rays": ["glow", "rays"], "glow": ["glow"]},
                "types": {"a::Lamp": {SAYS "kind": "struct", "role": "component", "needs": ["rays"]}}}"#;
        let bevy: Snapshot = serde_json::from_str(&bevy.replace("SAYS", says)).unwrap();
        let parts: Parts = toml::from_str(&format!(
            "groups = [[\"light\", \"Light\"]]\ninside_bevy = []\nthing = {{}}\nbegins = {{}}\nchoice = {{}}\nfile = {{}}\nnot_offered = []\ndoes_nothing = []\n\
             [computer.rays]\nfeatures = [\"rays\"]\nsay = \"It needs rays.\"\nabilities = [\"RAYS\"]\n\
             [part.\"a::Lamp\"]\nname = \"Lamp\"\ngroup = \"light\"\nuse = \"add\"\n{lines}"
        ))
        .unwrap();
        let about = About {
            abilities: [("rays", ["RAYS".to_owned()].into())].into(),
        };
        parts.problems(&bevy, &about)
    }

    #[test]
    fn a_text_for_a_person_says_something() {
        let right = "runs_on = \"rays\"\nneeds = [\"rays\"]\n";
        let nothing = wrong(&format!("{right}before = \" \""));
        assert_eq!(nothing, ["`before` says nothing: a::Lamp"]);
    }

    /// Bevy has no start value for the lamp, so somebody has to give each value.
    #[test]
    fn a_part_without_a_start_value_says_who_gives_its_values() {
        let right = "runs_on = \"rays\"\nneeds = [\"rays\"]\n";
        let part = |lines: &str| {
            wrong_with(
                r#""fields": {"glow": {"type": "f32"}},"#,
                &format!("{right}{lines}"),
            )
        };
        assert_eq!(part(""), ["nobody gives the value glow: a::Lamp"]);
        assert_eq!(part("choose = [\"glow\"]"), [""; 0]);
        assert_eq!(part("start = [[\"glow\", \"1.0\"]]"), [""; 0]);
        assert_eq!(
            part("choose = [\"glow\", \"blue\"]"),
            ["no value blue to give: a::Lamp"]
        );
    }

    /// A new Bevy can list a part that the loader adds until then.
    #[test]
    fn a_part_that_bevy_lists_itself_leaves_the_loader() {
        let part = "runs_on = \"rays\"\nneeds = [\"rays\"]\nread = \"own\"\nloader = [\"rays\"]";
        assert_eq!(wrong_with(r#""read": "own","#, part), [""; 0]);
        let other = ["`read` is wrong: a::Lamp"];
        assert_eq!(wrong_with(r#""read": "we-list","#, part), other);
        let now = ["`read` is wrong: a::Lamp", "`loader` is wrong: a::Lamp"];
        assert_eq!(wrong(part), now);
        let without = part.replace("loader = [\"rays\"]", "");
        let none = ["`loader` is wrong: a::Lamp"];
        assert_eq!(wrong_with(r#""read": "own","#, &without), none);
    }

    #[test]
    fn a_part_names_its_features_and_its_computer() {
        let right = "runs_on = \"rays\"\n";
        let with = |needs: &str| wrong(&format!("{right}needs = {needs}"));
        assert_eq!(with(r#"["rays"]"#), [""; 0]);
        assert_eq!(wrong(right), ["needs the feature rays: a::Lamp"]);
        let twice = "a project has the feature glow already: a::Lamp";
        assert_eq!(
            with(r#"["rays", "glow"]"#),
            [twice, "nothing says why it needs the feature glow: a::Lamp"]
        );
        let default = "a project has the feature look already: a::Lamp";
        assert_eq!(
            with(r#"["rays", "look"]"#),
            [
                default,
                "nothing says why it needs the feature look: a::Lamp"
            ]
        );
        assert_eq!(
            with(r#"["rays", "none"]"#),
            [
                "no feature none: a::Lamp",
                "nothing says why it needs the feature none: a::Lamp"
            ]
        );
        assert_eq!(
            wrong("needs = [\"rays\"]\nruns_on = \"sun\""),
            [
                "no part runs on it: computer rays",
                "no computer sun: a::Lamp",
                "runs only on the computer rays: a::Lamp"
            ]
        );
    }
}
