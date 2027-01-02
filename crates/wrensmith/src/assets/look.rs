// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Looks at the folder `assets` again and again, and only at names, sizes and times.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use async_channel::Receiver;
use gpui_kit::App;
use wrensmith_project::ProjectRoot;
use wrensmith_project::assets::{self, Asset};
use wrensmith_project::scenes::ASSETS;

use super::stock::Stock;
use crate::scenes::look::{Missing, Patience};
use crate::tasks::Look;
use crate::tools;

/// Looks into the folder of a game now, and tells each time when something is different.
///
/// `asked` counts the wishes of a person. The look that answers a new one is always told, also when nothing else is
/// different, because the person waits for it.
pub(super) fn begin(
    folder: PathBuf,
    asked: Arc<AtomicU64>,
    cx: &App,
) -> (Look, Receiver<Arc<Stock>>) {
    let (mut patience, disk) = (Patience::default(), tools::disk(cx));
    let find = move |last: Option<&Arc<Stock>>, goes_on: &dyn Fn() -> bool| {
        disk.begins();
        let answers = asked.load(Ordering::Relaxed);
        let mut stock = find(&folder, last, &mut patience, goes_on);
        stock.answers = answers;
        Arc::new(stock)
    };
    Look::begin("assets", find, is_cut_off, cx)
}

/// Whether the look stopped before it had everything.
pub(super) fn is_cut_off(stock: &Arc<Stock>) -> bool {
    !matches!(stock.missing, None | Some(Missing::NotRead))
}

fn find(
    folder: &Path,
    last: Option<&Arc<Stock>>,
    patience: &mut Patience,
    goes_on: &dyn Fn() -> bool,
) -> Stock {
    let before = || last.map_or_default(|last| last.found().clone());
    let game = match ProjectRoot::open(folder) {
        Ok(game) => game,
        Err(error) => {
            tracing::warn!(%error, "nobody can look at the files of the game");
            return Stock::new(before(), Some(Missing::NotRead));
        }
    };
    let time = patience.time();
    let Some(mut found) = assets::find(&game, time, goes_on) else {
        // Nobody hears this answer.
        return Stock::new(before(), Some(Missing::NotRead));
    };
    if found.stopped.is_some() {
        let folder = folder.join(ASSETS);
        let is_there = |path: &str| folder.join(path).symlink_metadata().is_ok();
        keep(&mut found.all, &before().all, time, goes_on, &is_there);
    }
    let is_incomplete = found.has_strange_name || !found.not_read.is_empty();
    let missing = patience.judge(found.stopped, is_incomplete);
    Stock::new(found, missing)
}

/// Adds what an earlier look found and this one did not get to, when it is still there. When the time is over the rest
/// stays too, because nobody knows better.
fn keep(
    all: &mut Vec<Asset>,
    earlier: &[Asset],
    time: Duration,
    goes_on: &dyn Fn() -> bool,
    is_there: &dyn Fn(&str) -> bool,
) {
    let begin = Instant::now();
    let found: BTreeSet<_> = all.iter().map(|asset| asset.path.clone()).collect();
    let left = earlier.iter().filter(|asset| !found.contains(&asset.path));
    let left = left.take_while(|_| goes_on());
    all.extend(
        left.filter(|it| begin.elapsed() >= time || is_there(&it.path))
            .cloned(),
    );
    all.sort_by(|one, other| one.path.cmp(&other.path));
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::fs;
    use std::sync::Arc;
    use std::time::Duration;

    use wrensmith_project::assets::{Asset, AssetFacts};

    use super::{find, keep};
    use crate::assets::stock::TOP;
    use crate::scenes::look::{Missing, Patience};

    /// On a busy computer nothing goes away in front of the person.
    #[test]
    fn a_look_that_was_cut_short_keeps_what_is_still_there() {
        let around = tempfile::tempdir().unwrap();
        let assets = around.path().join("assets");
        fs::create_dir_all(assets.join("creatures")).unwrap();
        for name in ["creatures/fox.glb", "gone.png"] {
            fs::write(assets.join(name), "").unwrap();
        }
        let look = |last, patience: &mut Patience| find(around.path(), last, patience, &|| true);
        let all = Arc::new(look(None, &mut Patience::default()));
        assert_eq!(all.folder(TOP).unwrap().count, 2);
        fs::remove_file(assets.join("gone.png")).unwrap();
        let mut hurried = Patience::default();
        hurried.first = Duration::ZERO;
        let late = look(Some(&all), &mut hurried);
        assert_eq!(late.missing, Some(Missing::TookTooLong { looks: 1 }));
        // There was no time left to ask about them.
        assert_eq!(late.folder(TOP).unwrap().count, 2);
        assert!(late.folder("creatures").is_some());
    }

    #[test]
    fn what_a_look_did_not_get_to_is_asked_for_with_a_limit() {
        let asset = |path: &str| Asset {
            path: path.to_owned(),
            is_folder: false,
            facts: AssetFacts::default(),
        };
        let earlier = ["a", "gone", "z"].map(asset);
        let asked = Cell::new(0);
        let kept = |time, goes_on: bool| {
            asked.set(0);
            let is_there = |path: &str| {
                asked.set(asked.get() + 1);
                path != "gone"
            };
            let mut all = vec![asset("a")];
            keep(&mut all, &earlier, time, &|| goes_on, &is_there);
            (all.len(), asked.get())
        };
        let long = Duration::from_secs(60);
        assert_eq!(kept(long, true), (2, 2));
        assert_eq!(kept(Duration::ZERO, true), (3, 0));
        assert_eq!(kept(long, false), (1, 0));
    }
}
