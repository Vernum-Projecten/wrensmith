// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The folders and files of a game in the order in which a person sees them.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::path::Path;

use gpui_kit::SharedString;
use gpui_kit::assets::IconName;
use wrensmith_project::Foreign;
use wrensmith_project::assets::{AssetFacts, AssetKind, Assets};
use wrensmith_project::scenes::FileKind;

use crate::language::Text;
use crate::scenes::look::Missing;

/// The folder `assets` itself.
pub(super) const TOP: &str = "";

#[derive(Debug, Eq, PartialEq)]
pub(super) struct File {
    /// Seen from `assets`, with `/` between the names.
    pub(super) path: SharedString,
    pub(super) name: SharedString,
    /// The name as the search and the order see it.
    small: String,
    pub(super) kind: AssetKind,
    pub(super) facts: AssetFacts,
}

#[derive(Debug, Default, Eq, PartialEq)]
pub(super) struct Folder {
    pub(super) name: SharedString,
    small: String,
    /// The paths of the folders in it, in the order of their names.
    pub(super) folders: Vec<SharedString>,
    /// The places of the files in it, in the order of their names.
    files: Vec<usize>,
    /// How many files are in it and below it.
    pub(super) count: usize,
    pub(super) facts: AssetFacts,
    /// Whether nobody could look into it.
    pub(super) is_closed: bool,
    /// Whether it is a link to a folder that stands at its own place too.
    pub(super) is_link: bool,
    /// Whether the look ended before it had everything in it and below it.
    pub(super) is_partial: bool,
}

/// What a look at the disk found.
#[derive(Debug, Eq, PartialEq)]
pub(super) struct Stock {
    /// As the disk has it, for the next look.
    found: Assets,
    files: Vec<File>,
    folders: BTreeMap<SharedString, Folder>,
    /// Why a file can be missing here.
    pub(super) missing: Option<Missing>,
    /// The last wish for a look that this one answers.
    pub(super) answers: u64,
}

/// One thing that a person can choose.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Item {
    /// The way to the folder around this one. Only a small panel has it, because it has no other.
    Up,
    Folder(SharedString),
    File(usize),
}

/// What a person wants to see of a folder.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct Wish {
    pub(super) words: String,
    pub(super) kind: Option<AssetKind>,
    pub(super) order: Order,
    /// Whether the order begins at its other end.
    pub(super) is_turned: bool,
}

impl Wish {
    /// Whether it asks for what is below the folder too.
    pub(super) fn is_search(&self) -> bool {
        self.kind.is_some() || !self.words.trim().is_empty()
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum Order {
    #[default]
    Name,
    Kind,
    /// The largest first.
    Size,
    /// The newest first.
    Changed,
}

impl Order {
    pub(super) const ALL: [Self; 4] = [Self::Name, Self::Kind, Self::Size, Self::Changed];

    pub(super) const fn id(self) -> &'static str {
        match self {
            Self::Name => "by-name",
            Self::Kind => "by-kind",
            Self::Size => "by-size",
            Self::Changed => "by-changed",
        }
    }

    /// Says with which end each of the two directions begins. The second one is turned around.
    pub(super) const fn ends(self) -> [Text; 2] {
        match self {
            Self::Name | Self::Kind => [
                Text::new("assets.ends.a_to_z"),
                Text::new("assets.ends.z_to_a"),
            ],
            Self::Size => [
                Text::new("assets.ends.largest"),
                Text::new("assets.ends.smallest"),
            ],
            Self::Changed => [
                Text::new("assets.ends.newest"),
                Text::new("assets.ends.oldest"),
            ],
        }
    }

    /// Returns the title over the list.
    pub(super) const fn title(self) -> Text {
        match self {
            Self::Name => Text::new("assets.title.name"),
            Self::Kind => Text::new("assets.title.kind"),
            Self::Size => Text::new("assets.title.size"),
            Self::Changed => Text::new("assets.title.changed"),
        }
    }

    pub(super) const fn words(self) -> Text {
        match self {
            Self::Name => Text::new("assets.order.name"),
            Self::Kind => Text::new("assets.order.kind"),
            Self::Size => Text::new("assets.order.size"),
            Self::Changed => Text::new("assets.order.changed"),
        }
    }
}

/// The kinds in the order of the menu.
pub(super) const KINDS: [AssetKind; 6] = [
    AssetKind::Scene,
    AssetKind::Read(FileKind::Model),
    AssetKind::Read(FileKind::Picture),
    AssetKind::Read(FileKind::Sound),
    AssetKind::Read(FileKind::Font),
    AssetKind::Other,
];

pub(super) const fn words_of(kind: AssetKind) -> Text {
    match kind {
        AssetKind::Scene => Text::new("assets.kind.scenes"),
        AssetKind::Read(FileKind::Model) => Text::new("assets.kind.models"),
        AssetKind::Read(FileKind::Picture) => Text::new("assets.kind.pictures"),
        AssetKind::Read(FileKind::Sound) => Text::new("assets.kind.sounds"),
        AssetKind::Read(FileKind::Font) => Text::new("assets.kind.fonts"),
        _ => Text::new("assets.kind.others"),
    }
}

pub(super) fn is_of_blender(file: &File) -> bool {
    Path::new(&file.small).extension() == Some("blend".as_ref())
}

/// Says what one file is.
pub(super) fn word_of(file: &File) -> Text {
    match file.kind {
        AssetKind::Scene => Text::new("assets.is.scene"),
        AssetKind::Read(FileKind::Model) => Text::new("assets.is.model"),
        AssetKind::Read(FileKind::Picture) => Text::new("assets.is.picture"),
        AssetKind::Read(FileKind::Sound) => Text::new("assets.is.sound"),
        AssetKind::Read(FileKind::Font) => Text::new("assets.is.font"),
        _ if is_of_blender(file) => Text::new("assets.is.blender"),
        _ => Text::new("assets.is.unknown"),
    }
}

pub(super) const fn icon_of(kind: AssetKind) -> IconName {
    match kind {
        AssetKind::Scene => IconName::Mountain,
        AssetKind::Read(FileKind::Model) => IconName::Box,
        AssetKind::Read(FileKind::Picture) => IconName::Image,
        AssetKind::Read(FileKind::Sound) => IconName::Volume2,
        AssetKind::Read(FileKind::Font) => IconName::Type,
        _ => IconName::File,
    }
}

/// Returns the folder that something is in. Nothing for `assets` itself.
pub(super) fn around(path: &str) -> Option<&str> {
    if path == TOP {
        return None;
    }
    Some(path.rsplit_once('/').map_or(TOP, |(folder, _)| folder))
}

/// Returns the name of something for the screen, without its folders.
pub(super) fn name_of(path: &str) -> SharedString {
    for_the_screen(path.rsplit_once('/').map_or(path, |(_, name)| name))
}

/// A project can have any sign in its names, also such as turn a line around.
pub(super) fn for_the_screen(path: &str) -> SharedString {
    Foreign::<String>::from(path).to_string().into()
}

impl Stock {
    pub(super) fn new(assets: Assets, missing: Option<Missing>) -> Self {
        let mut files = Vec::new();
        let top = Folder {
            name: "assets".into(),
            small: String::new(),
            ..Folder::default()
        };
        let mut folders = BTreeMap::from([(SharedString::from(TOP), top)]);
        for asset in &assets.all {
            let (path, name) = (SharedString::from(&asset.path), name_of(&asset.path));
            let small = name.to_lowercase();
            if asset.is_folder {
                let folder = Folder {
                    name,
                    small,
                    facts: asset.facts,
                    ..Folder::default()
                };
                folders.insert(path, folder);
            } else {
                files.push(File {
                    kind: AssetKind::of(Path::new(&asset.path)),
                    path,
                    name,
                    small,
                    facts: asset.facts,
                });
            }
        }
        for path in &assets.not_read {
            if let Some(folder) = folders.get_mut(path.as_str()) {
                folder.is_closed = true;
            }
        }
        for path in &assets.links {
            if let Some(folder) = folders.get_mut(path.as_str()) {
                folder.is_link = true;
            }
        }
        for path in &assets.not_finished {
            for path in std::iter::successors(Some(path.as_str()), |path| around(path)) {
                if let Some(folder) = folders.get_mut(path) {
                    folder.is_partial = true;
                }
            }
        }
        files.sort_by(|one, other| (&one.small, &one.path).cmp(&(&other.small, &other.path)));
        for (place, file) in files.iter().enumerate() {
            let mut next = around(&file.path);
            if let Some(folder) = next.and_then(|folder| folders.get_mut(folder)) {
                folder.files.push(place);
            }
            while let Some(path) = next {
                if let Some(folder) = folders.get_mut(path) {
                    folder.count = folder.count.saturating_add(1);
                }
                next = around(path);
            }
        }
        let names = folders
            .iter()
            .map(|(path, it)| (it.small.clone(), path.clone()));
        let mut names: Vec<_> = names.collect();
        names.sort();
        for (_, path) in names {
            let holder = around(&path).and_then(|holder| folders.get_mut(holder));
            if let Some(holder) = holder {
                holder.folders.push(path);
            }
        }
        Self {
            found: assets,
            files,
            folders,
            missing,
            answers: 0,
        }
    }

    pub(super) const fn found(&self) -> &Assets {
        &self.found
    }

    /// Whether the game has nothing there, and the look saw that.
    pub(super) fn is_empty(&self) -> bool {
        self.found.all.is_empty() && self.missing.is_none()
    }

    pub(super) fn folder(&self, path: &str) -> Option<&Folder> {
        self.folders.get(path)
    }

    pub(super) fn file(&self, place: usize) -> Option<&File> {
        self.files.get(place)
    }

    /// Returns the path of something in the list.
    pub(super) fn path<'a>(&'a self, item: &'a Item) -> Option<&'a SharedString> {
        match item {
            Item::Up => None,
            Item::Folder(path) => Some(path),
            Item::File(place) => Some(&self.file(*place)?.path),
        }
    }

    /// Returns what tells something from everything else in the list, also after the next look.
    pub(super) fn key(&self, item: &Item) -> SharedString {
        // No file can have the name of the way up.
        self.path(item).cloned().unwrap_or_else(|| "..".into())
    }

    pub(super) fn name(&self, item: &Item) -> Option<&SharedString> {
        match item {
            Item::Up => None,
            Item::Folder(path) => Some(&self.folder(path)?.name),
            Item::File(place) => Some(&self.file(*place)?.name),
        }
    }

    /// Returns this folder, or the nearest one around it that is still there.
    pub(super) fn nearest(&self, folder: &str) -> SharedString {
        let mut way = std::iter::successors(Some(folder), |path| around(path));
        let there = way.find(|path| self.folders.contains_key(*path));
        SharedString::from(there.unwrap_or(TOP).to_owned())
    }

    /// Returns the paths of all scenes.
    pub(super) fn scenes(&self) -> Vec<SharedString> {
        let scenes = self.files.iter().filter(|it| it.kind == AssetKind::Scene);
        scenes.map(|scene| scene.path.clone()).collect()
    }

    /// Returns what a person sees of a folder. A search goes through everything below it.
    pub(super) fn shown(&self, at: &str, wish: &Wish) -> Vec<Item> {
        let words = wish.words.to_lowercase();
        let words: Vec<_> = words.split_whitespace().collect();
        let fits = |name: &str| words.iter().all(|word| name.contains(word));
        let (mut folders, mut files): (Vec<_>, Vec<_>) = if wish.is_search() {
            let below = |path: &str| {
                let rest = path.strip_prefix(at);
                rest.is_some_and(|rest| at == TOP || rest.starts_with('/'))
            };
            let folders = self.folders.iter().filter(|(path, folder)| {
                wish.kind.is_none() && **path != TOP && below(path) && fits(&folder.small)
            });
            let files = self.files.iter().enumerate().filter(|(_, file)| {
                wish.kind.is_none_or(|kind| kind == file.kind)
                    && below(&file.path)
                    && fits(&file.small)
            });
            (
                folders.map(|(path, _)| path.clone()).collect(),
                files.map(|(place, _)| place).collect(),
            )
        } else {
            let folder = self.folder(at);
            folder.map_or_default(|it| (it.folders.clone(), it.files.clone()))
        };
        // They are in the order of their names, and those that are equal stay so.
        let file = |place: &usize| self.file(*place);
        match wish.order {
            Order::Name => {}
            Order::Kind => files.sort_by_key(|place| file(place).map(|it| it.kind)),
            Order::Size => files.sort_by_key(|place| Reverse(file(place).map(|it| it.facts.size))),
            Order::Changed => {
                files.sort_by_key(|place| Reverse(file(place).map(|it| it.facts.changed)));
                folders.sort_by_key(|path| Reverse(self.folder(path).map(|it| it.facts.changed)));
            }
        }
        if wish.is_turned {
            files.reverse();
            if matches!(wish.order, Order::Name | Order::Changed) {
                folders.reverse();
            }
        }
        let folders = folders.into_iter().map(Item::Folder);
        folders.chain(files.into_iter().map(Item::File)).collect()
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::time::{Duration, SystemTime};

    use wrensmith_project::assets::{Asset, AssetFacts, AssetKind, Assets};
    use wrensmith_project::scenes::FileKind;

    use super::{Order, Stock, TOP, Wish};

    /// Makes folders, whose path ends with `/`, and files with a size. Each one is a second older than the one before.
    pub(in crate::assets) fn stock(all: &[(&str, u64)]) -> Stock {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let all = all.iter().zip(0..).map(|((path, size), age)| {
            let folder = path.strip_suffix('/');
            Asset {
                path: folder.unwrap_or(path).to_owned(),
                is_folder: folder.is_some(),
                facts: AssetFacts {
                    size: folder.is_none().then_some(*size),
                    changed: now.checked_sub(Duration::from_secs(age)),
                },
            }
        });
        let assets = Assets {
            all: all.collect(),
            ..Assets::default()
        };
        Stock::new(assets, None)
    }

    fn game() -> Stock {
        stock(&[
            ("creatures/", 0),
            ("creatures/Fox.glb", 30),
            ("creatures/bear.glb", 50),
            ("creatures/skins/", 0),
            ("creatures/skins/fox.png", 10),
            ("creatures2/", 0),
            ("creatures2/fox.ogg", 1),
            ("island.bsn", 2),
            ("Art/", 0),
        ])
    }

    fn shown(at: &str, wish: &Wish) -> Vec<String> {
        let stock = game();
        let all = stock.shown(at, wish);
        let paths = all.iter().map(|item| stock.path(item).unwrap().to_string());
        paths.collect()
    }

    #[test]
    fn a_folder_shows_what_is_in_it_and_counts_everything_below() {
        let wish = Wish::default();
        assert_eq!(
            shown(TOP, &wish),
            ["Art", "creatures", "creatures2", "island.bsn"]
        );
        let inside = ["creatures/skins", "creatures/bear.glb", "creatures/Fox.glb"];
        assert_eq!(shown("creatures", &wish), inside);
        assert_eq!(shown("gone", &wish), [""; 0]);
        let stock = game();
        let counts = [TOP, "creatures", "creatures/skins", "Art"];
        let counts = counts.map(|path| stock.folder(path).unwrap().count);
        assert_eq!(counts, [5, 3, 1, 0]);
        assert_eq!(stock.nearest("creatures/skins/old/er"), "creatures/skins");
        assert_eq!(stock.nearest("gone"), TOP);
    }

    #[test]
    fn a_search_goes_below_the_folder_and_never_beside_it() {
        let fox = Wish {
            words: " FOX".to_owned(),
            ..Wish::default()
        };
        let inside = ["creatures/Fox.glb", "creatures/skins/fox.png"];
        assert_eq!(shown("creatures", &fox), inside);
        assert_eq!(shown(TOP, &fox).len(), 3);
        let skins = Wish {
            words: "ski".to_owned(),
            ..Wish::default()
        };
        assert_eq!(shown(TOP, &skins), ["creatures/skins"]);
        let pictures = Wish {
            kind: Some(AssetKind::Read(FileKind::Picture)),
            ..Wish::default()
        };
        assert_eq!(shown(TOP, &pictures), ["creatures/skins/fox.png"]);
    }

    #[test]
    fn the_files_have_the_order_that_a_person_wants() {
        let sorted = |order, is_turned| {
            let all = Wish {
                words: ".".to_owned(),
                order,
                is_turned,
                ..Wish::default()
            };
            let all = shown(TOP, &all);
            let names = all.iter().map(|path| path.rsplit('/').next().unwrap());
            names.collect::<Vec<_>>().join(" ")
        };
        let order = |order| sorted(order, false);
        let turned = "island.bsn fox.png fox.ogg Fox.glb bear.glb";
        assert_eq!(sorted(Order::Name, true), turned);
        assert_eq!(
            order(Order::Name),
            "bear.glb Fox.glb fox.ogg fox.png island.bsn"
        );
        assert_eq!(
            order(Order::Kind),
            "island.bsn fox.png bear.glb Fox.glb fox.ogg"
        );
        assert_eq!(
            order(Order::Size),
            "bear.glb Fox.glb fox.png island.bsn fox.ogg"
        );
        assert_eq!(
            order(Order::Changed),
            "Fox.glb bear.glb fox.png fox.ogg island.bsn"
        );
    }

    /// Nobody takes a part for everything.
    #[test]
    fn a_folder_says_when_the_look_did_not_finish_it() {
        let whole = game();
        let mut found = whole.found().clone();
        found.not_finished.insert("creatures/skins".to_owned());
        found.not_read.insert("creatures2".to_owned());
        found.links.insert("Art".to_owned());
        let stock = Stock::new(found, None);
        let partial = [TOP, "creatures", "creatures/skins", "creatures2"];
        let partial = partial.map(|path| stock.folder(path).unwrap().is_partial);
        assert_eq!(partial, [true, true, true, false]);
        assert!(stock.folder("creatures2").unwrap().is_closed);
        assert!(stock.folder("Art").unwrap().is_link);
    }
}
