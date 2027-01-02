// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! In how many scenes the chosen file is. The app reads the scenes only for the one file that a person chose.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{Context, SharedString, Task};
use wrensmith_project::ProjectRoot;
use wrensmith_project::assets::{self, UsedIn};

use super::AssetsPanel;
use super::stock::{Item, name_of};
use crate::language::Text;
use crate::tasks;

/// Whoever goes through the files with a key held down asks about none of them.
const STAYS: Duration = Duration::from_millis(300);

/// What is known of the chosen file.
#[derive(Default)]
pub(super) struct Used {
    /// The path of the file, and what a look found.
    of: Option<(SharedString, Option<UsedIn>)>,
    /// The files changed since then. The words stay until there is something new.
    is_old: bool,
    look: Option<Task<()>>,
}

impl Used {
    pub(super) const fn can_be_old(&mut self) {
        self.is_old = true;
    }
}

impl AssetsPanel {
    /// Looks for the scenes with the chosen file, unless it did so for this one.
    pub(super) fn look_where_it_is_used(&mut self, cx: &mut Context<Self>) {
        let file = match self.chosen_item() {
            Some(Item::File(place)) => self.stock.as_ref().and_then(|it| it.file(*place)),
            _ => None,
        };
        let path = file.map(|file| file.path.clone());
        let is_same = self.used.of.as_ref().map(|(path, _)| path) == path.as_ref();
        if is_same && !self.used.is_old {
            return;
        }
        let before = self.used.of.take().filter(|_| is_same);
        self.used = Used::default();
        let (Some(path), Some(stock), Some(game)) = (path, self.stock.clone(), self.game.clone())
        else {
            return;
        };
        self.used.of = Some((path.clone(), before.and_then(|(_, used)| used)));
        self.used.look = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(STAYS).await;
            // It ends the look when the person chose something else.
            let waits = Arc::new(());
            let goes_on = Arc::downgrade(&waits);
            let file = path.clone();
            let look = move || {
                let game = ProjectRoot::open(&game).ok()?;
                let scenes = stock.scenes();
                let scenes = scenes.iter().map(AsRef::as_ref);
                assets::used_in(&game, &file, scenes, &|| goes_on.strong_count() > 0)
            };
            let Ok(look) = this.update(cx, |_, cx| {
                tasks::on_own_thread("where a file is", look, cx)
            }) else {
                return;
            };
            let used = look.await;
            drop(waits);
            // Fails when the panel is gone.
            drop(this.update(cx, |this, cx| {
                this.used.of = Some((path, used));
                cx.notify();
            }));
        }));
    }

    /// Says in how many scenes the chosen file is, once that is known.
    pub(super) fn says_where_it_is_used(&self) -> Option<SharedString> {
        let (path, used) = self.used.of.as_ref()?;
        let used = (*used)?;
        let name = name_of(path);
        let name = [("name", name.as_ref())];
        let count = u64::try_from(used.scenes).unwrap_or(u64::MAX);
        Some(match (used.scenes, used.incomplete) {
            (0, true) => Text::new("assets.used.not_known").with(&name),
            (0, false) => Text::new("assets.used.nowhere").with(&name),
            (_, true) => Text::new("assets.used.at_least").count(count, &name),
            (_, false) => Text::new("assets.used.in").count(count, &name),
        })
    }
}
