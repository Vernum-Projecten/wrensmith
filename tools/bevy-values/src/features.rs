// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Which features of Bevy bring which crates and pieces, from what Cargo knows about them.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use crate::gate::Gate;

/// The features that are on, by crate. A crate that is not there has no entry.
type On = BTreeMap<String, BTreeSet<String>>;

/// The features in `data/bevy/features.toml` that our own tool does not use.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeftOut {
    /// The features with the reason, several at a time.
    pub left_out: Vec<Reason>,
}

/// Why features are left out.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reason {
    /// Their names.
    pub features: Vec<String>,
    /// What a person reads.
    pub because: String,
}

/// One crate of Bevy.
pub struct Package {
    /// Its name in code, such as `bevy_settings`.
    pub name: String,
    /// The folder with its `Cargo.toml`.
    pub folder: PathBuf,
    features: BTreeMap<String, Vec<String>>,
    needs: Vec<Dependency>,
}

struct Dependency {
    package: String,
    called: String,
    optional: bool,
    features: Vec<String>,
}

/// The crates of Bevy with their features.
pub struct Cargo {
    /// The version of Bevy.
    pub version: String,
    /// The crates by their name in code.
    pub packages: BTreeMap<String, Package>,
    /// The features that this tool is built with.
    pub used: BTreeSet<String>,
    /// Every feature of `bevy` by itself, with what it switches on.
    each: BTreeMap<String, On>,
    /// What [`Cargo::needs`] found before, by crate and gate. Trying every pair takes long.
    found: RefCell<BTreeMap<(String, Gate), Vec<String>>>,
}

fn in_code(name: &str) -> String {
    name.replace('-', "_")
}

fn texts(value: &Value) -> Vec<String> {
    let texts = value.as_array().into_iter().flatten();
    texts.filter_map(Value::as_str).map(str::to_owned).collect()
}

impl Cargo {
    /// Asks Cargo.
    ///
    /// # Errors
    ///
    /// When Cargo has no answer, or does not know `bevy`.
    #[expect(
        clippy::disallowed_types,
        reason = "this tool is no part of the app, and starts Cargo only"
    )]
    pub fn ask() -> Result<Self, String> {
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let out = std::process::Command::new(cargo)
            .args(["metadata", "--locked", "--format-version", "1"])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .map_err(|error| format!("cargo metadata: {error}"))?;
        if !out.status.success() {
            let words = String::from_utf8_lossy(&out.stderr);
            return Err(format!("cargo metadata: {}", words.trim()));
        }
        let all = serde_json::from_slice(&out.stdout);
        Self::read(&all.map_err(|error| format!("cargo metadata: {error}"))?)
    }

    fn read(all: &Value) -> Result<Self, String> {
        let mut packages = BTreeMap::new();
        let mut version = None;
        let mut used = BTreeSet::new();
        for package in all["packages"].as_array().into_iter().flatten() {
            let name = package["name"].as_str().map(in_code).unwrap_or_default();
            // This tool has such a name too.
            let members = all["workspace_members"].as_array().into_iter().flatten();
            let is_ours = members.into_iter().any(|it| *it == package["id"]);
            if is_ours || name != "bevy" && !name.starts_with("bevy_") {
                continue;
            }
            if name == "bevy" {
                version = package["version"].as_str().map(str::to_owned);
                let nodes = all["resolve"]["nodes"].as_array().into_iter().flatten();
                let mut node = nodes.filter(|it| it["id"] == package["id"]);
                used.extend(
                    node.next()
                        .map(|it| texts(&it["features"]))
                        .unwrap_or_default(),
                );
            }
            let manifest = package["manifest_path"].as_str().unwrap_or_default();
            let features = package["features"].as_object().into_iter().flatten();
            let needs = package["dependencies"].as_array().into_iter().flatten();
            let needs = needs.filter(|it| it["kind"].as_str() != Some("dev"));
            let package = Package {
                folder: Path::new(manifest)
                    .parent()
                    .unwrap_or(Path::new(""))
                    .to_owned(),
                features: features
                    .map(|(name, on)| (name.clone(), texts(on)))
                    .collect(),
                needs: needs.map(Dependency::read).collect(),
                name: name.clone(),
            };
            packages.insert(name, package);
        }
        let mut out = Self {
            version: version.ok_or("cargo metadata: no `bevy`")?,
            packages,
            used,
            each: BTreeMap::new(),
            found: RefCell::default(),
        };
        let names: Vec<String> = out.all().cloned().collect();
        for name in names {
            let on = out.with(&[&name]);
            out.each.insert(name, on);
        }
        Ok(out)
    }

    /// Every feature of `bevy`.
    pub fn all(&self) -> impl Iterator<Item = &String> {
        self.packages["bevy"].features.keys()
    }

    /// The features of `bevy` that come along with each one, and the feature itself.
    pub fn turns_on(&self) -> BTreeMap<String, BTreeSet<String>> {
        let each = self.each.iter();
        each.map(|(name, on)| (name.clone(), on["bevy"].clone()))
            .collect()
    }

    /// What is on when a project asks for these features and nothing else.
    fn with(&self, features: &[&str]) -> On {
        let mut on = On::new();
        let mut open: Vec<(String, Option<String>)> = vec![("bevy".to_owned(), None)];
        open.extend(
            features
                .iter()
                .map(|it| ("bevy".to_owned(), Some((*it).to_owned()))),
        );
        // A feature with `?` waits until something else brings the crate.
        let mut waiting: Vec<(String, String)> = Vec::new();
        while let Some((name, feature)) = open.pop() {
            let Some(package) = self.packages.get(&name) else {
                continue;
            };
            if !on.contains_key(&name) {
                on.insert(name.clone(), BTreeSet::new());
                for need in package.needs.iter().filter(|it| !it.optional) {
                    open.extend(need.asks());
                }
                let (now, later) = waiting.into_iter().partition(|(it, _)| *it == name);
                waiting = later;
                open.extend(now.into_iter().map(|(name, it): (_, _)| (name, Some(it))));
            }
            let Some(feature) = feature else {
                continue;
            };
            let known = on
                .get_mut(&name)
                .is_some_and(|it| it.insert(feature.clone()));
            if !known {
                continue;
            }
            for part in package.features.get(&feature).into_iter().flatten() {
                if let Some(of) = part.strip_prefix("dep:") {
                    open.extend(package.called(of).flat_map(Dependency::asks));
                } else if let Some((of, feature)) = part.split_once('/') {
                    let weak = of.strip_suffix('?');
                    for need in package.called(weak.unwrap_or(of)) {
                        let ask = (need.package.clone(), feature.to_owned());
                        if weak.is_some() && !on.contains_key(&need.package) {
                            waiting.push(ask);
                            continue;
                        }
                        if need.optional && weak.is_none() {
                            // The older form switches on a feature with the name of the crate too.
                            open.extend(need.asks());
                        }
                        open.push((ask.0, Some(ask.1)));
                    }
                } else {
                    open.push((name.clone(), Some(part.clone())));
                }
            }
        }
        on
    }

    /// The fewest features of `bevy` with which a piece of a crate is there. Nothing comes back for
    /// one that is always there.
    ///
    /// # Errors
    ///
    /// When no feature brings it, which says that this tool does not understand its source.
    pub fn needs(&self, package: &str, gate: &Gate) -> Result<Vec<String>, String> {
        let key = (package.to_owned(), gate.clone());
        if let Some(known) = self.found.borrow().get(&key) {
            return Ok(known.clone());
        }
        let found = self.find_needs(package, gate)?;
        self.found.borrow_mut().insert(key, found.clone());
        Ok(found)
    }

    fn find_needs(&self, package: &str, gate: &Gate) -> Result<Vec<String>, String> {
        let is_there = |on: &On| on.get(package).is_some_and(|it| gate.is_open(it));
        if is_there(&self.with(&[])) {
            return Ok(Vec::new());
        }
        let size = |on: &On| on.values().map(|it| it.len() + 1).sum::<usize>();
        let single = self.each.iter().filter(|(_, on)| is_there(on));
        // A feature such as `ghost_nodes` brings its whole crate too. A project has the usual one.
        let usual = self.each.get("default").and_then(|on| on.get("bevy"));
        let is_rare = |name: &String| !usual.is_some_and(|it| it.contains(name));
        let fewest = single.min_by_key(|(name, on)| (is_rare(name), size(on), *name));
        if let Some((name, _)) = fewest {
            return Ok(vec![name.clone()]);
        }
        let names: Vec<&String> = self.all().collect();
        let mut pairs = Vec::new();
        for (at, one) in names.iter().enumerate() {
            for other in &names[at + 1..] {
                let on = self.with(&[one, other]);
                if is_there(&on) {
                    pairs.push((size(&on), vec![(*one).clone(), (*other).clone()]));
                }
            }
        }
        let fewest = pairs.into_iter().min();
        let none = || format!("no feature brings a part of {package}: {gate:?}");
        fewest.map(|(_, names)| names).ok_or_else(none)
    }

    /// Says which features are neither used nor left out with a reason.
    pub fn problems(&self, left_out: &LeftOut) -> Vec<String> {
        let mut out = Vec::new();
        let mut reasons = BTreeSet::new();
        for reason in &left_out.left_out {
            if reason.because.trim().is_empty() {
                out.push(format!("no reason: {}", reason.features.join(", ")));
            }
            for name in &reason.features {
                if !reasons.insert(name) {
                    out.push(format!("left out twice: {name}"));
                }
            }
        }
        for name in self.all() {
            match (self.used.contains(name), reasons.remove(name)) {
                (false, false) => out.push(format!(
                    "a feature of Bevy that we neither use nor leave out: {name}"
                )),
                (true, true) => out.push(format!("left out, and used all the same: {name}")),
                _ => {}
            }
        }
        out.extend(
            reasons
                .iter()
                .map(|it| format!("left out, not in Bevy: {it}")),
        );
        let missing = self.packages["bevy_internal"].needs.iter();
        let missing = missing.filter(|it| it.package.starts_with("bevy_"));
        for it in missing.filter(|it| !self.packages.contains_key(&it.package)) {
            out.push(format!(
                "a crate of Bevy that we cannot see: {}",
                it.package
            ));
        }
        out
    }
}

impl Package {
    fn called<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Dependency> {
        self.needs.iter().filter(move |it| it.called == name)
    }
}

impl Dependency {
    fn read(value: &Value) -> Self {
        let name = value["name"].as_str().unwrap_or_default();
        let mut features = texts(&value["features"]);
        if value["uses_default_features"].as_bool() == Some(true) {
            features.push("default".to_owned());
        }
        Self {
            package: in_code(name),
            called: value["rename"].as_str().unwrap_or(name).to_owned(),
            optional: value["optional"].as_bool() == Some(true),
            features,
        }
    }

    fn asks(&self) -> impl Iterator<Item = (String, Option<String>)> {
        let features = self.features.iter().cloned().map(Some);
        features.chain([None]).map(|it| (self.package.clone(), it))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Cargo, LeftOut};
    use crate::gate::Gate;

    fn small() -> Cargo {
        let need = |name: &str, optional: bool| {
            json!({"name": name, "optional": optional, "uses_default_features": false,
                   "features": [], "kind": null, "rename": null})
        };
        let all = json!({
            "packages": [
                {"name": "bevy", "id": "b", "version": "1.0.0", "manifest_path": "/b/Cargo.toml",
                 "features": {"default": ["lamp"], "lamp": ["bevy_internal/lamp", "bevy_internal/big"],
                              "rays": ["bevy_internal/rays"], "soft": ["bevy_internal/soft"],
                              "both": ["lamp", "soft"]},
                 "dependencies": [need("bevy_internal", false)]},
                {"name": "bevy_internal", "id": "i", "manifest_path": "/i/Cargo.toml",
                 "features": {"lamp": ["dep:bevy_lamp"], "big": [], "soft": ["bevy_lamp?/soft"],
                              "rays": ["bevy_lamp/rays"]},
                 "dependencies": [need("bevy_lamp", true), need("bevy-gone", true)]},
                {"name": "bevy_lamp", "id": "l", "manifest_path": "/l/Cargo.toml",
                 "features": {"soft": [], "rays": []}, "dependencies": []},
            ],
            "resolve": {"nodes": [{"id": "b", "features": ["default", "lamp"]}]}
        });
        Cargo::read(&all).unwrap()
    }

    #[test]
    fn a_piece_names_the_features_that_it_needs() {
        let cargo = small();
        let needs = |gate| cargo.needs("bevy_lamp", &gate).unwrap();
        let feature = |name: &str| Gate::Feature(name.to_owned());
        assert_eq!(cargo.needs("bevy_internal", &Gate::Open).unwrap(), [""; 0]);
        assert_eq!(needs(Gate::Open), ["lamp"]);
        assert_eq!(needs(feature("rays")), ["rays"]);
        // `soft` alone does nothing, because it waits for the lamp.
        assert_eq!(needs(feature("soft")), ["both"]);
        assert_eq!(
            needs(feature("soft").and(feature("rays"))),
            ["rays", "soft"]
        );
        assert!(cargo.needs("bevy_lamp", &feature("none")).is_err());
        let on = cargo.turns_on();
        assert_eq!(
            on["both"].iter().collect::<Vec<_>>(),
            ["both", "lamp", "soft"]
        );
    }

    #[test]
    fn every_feature_is_used_or_has_a_reason() {
        let left = |text: &str| -> LeftOut { toml::from_str(text).unwrap() };
        let found = small().problems(&left(
            "[[left_out]]\nfeatures = [\"rays\", \"lamp\", \"old\"]\nbecause = \"Costs much.\"\n\
             [[left_out]]\nfeatures = [\"both\"]\nbecause = \" \"",
        ));
        assert_eq!(
            found,
            [
                "no reason: both",
                "left out, and used all the same: lamp",
                "a feature of Bevy that we neither use nor leave out: soft",
                "left out, not in Bevy: old",
                "a crate of Bevy that we cannot see: bevy_gone",
            ]
        );
    }
}
