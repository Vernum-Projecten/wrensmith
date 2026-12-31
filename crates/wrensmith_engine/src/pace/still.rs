// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use bevy::ecs::world::World;

use super::Redraw;
use crate::picture::Outlook;
use crate::scene::Files;

/// So many rounds in a row without anything to do mean that nothing goes on. What was loaded gets its
/// place in the first of them, and Bevy may need another one to look at it.
const CALM: u8 = 5;

/// Finds out when nothing goes on in the view any more, however long a round or a picture takes.
#[derive(Debug, Default)]
pub(super) struct Still {
    calm: u8,
    told: bool,
}

impl Still {
    /// Looks at a round when it is over, and says once when the view became still.
    ///
    /// The round was `busy` when another one has to come soon, and `heard` when something came from
    /// the app.
    pub(super) fn note(
        &mut self,
        world: &World,
        busy: bool,
        heard: bool,
        outlook: Outlook,
    ) -> bool {
        let rests = world.resource::<Redraw>().rests();
        let loading = world.resource::<Files>().loading();
        if busy || heard || !rests || loading.is_reading() || loading.scene_waits() {
            (self.calm, self.told) = (0, false);
            return false;
        }
        self.calm = self.calm.saturating_add(1);
        // The app has every picture then.
        let is_new = self.calm >= CALM && outlook.has_all && !self.told;
        self.told |= is_new;
        is_new
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use bevy::app::App;

    use super::{CALM, Still};
    use crate::pace::Redraw;
    use crate::pace::tests::{READY, engine, rests, round};
    use crate::picture::Outlook;
    use crate::scene::Files;

    /// Works many rounds, and says how often the view became still.
    fn count(app: &mut App, busy: bool, heard: bool, outlook: Outlook) -> usize {
        let mut still = Still::default();
        let rounds = 0..CALM * 4;
        let told = rounds.filter(|_| {
            round(app);
            still.note(app.world(), busy, heard, outlook)
        });
        told.count()
    }

    #[test]
    fn it_is_told_once_after_enough_rounds() {
        let mut app = engine();
        assert!(rests(&mut app));
        let mut still = Still::default();
        for _ in 0..3 {
            assert!(!still.note(app.world(), false, true, READY));
            for _ in 1..CALM {
                assert!(!still.note(app.world(), false, false, READY));
            }
            assert!(still.note(app.world(), false, false, READY));
            for _ in 0..1000 {
                assert!(!still.note(app.world(), false, false, READY));
            }
        }
    }

    #[test]
    fn everything_that_goes_on_is_waited_for() {
        let mut app = engine();
        assert!(rests(&mut app));
        let is_still = |app: &mut App| count(app, false, false, READY) == 1;
        assert!(is_still(&mut app));

        assert_eq!(count(&mut app, true, false, READY), 0, "a round comes soon");
        assert_eq!(
            count(&mut app, false, true, READY),
            0,
            "the app said something"
        );
        let on_its_way = Outlook {
            has_all: false,
            ..READY
        };
        assert_eq!(count(&mut app, false, false, on_its_way), 0, "a picture");

        let mut still = Still::default();
        for _ in 0..CALM * 4 {
            app.world_mut().resource_mut::<Redraw>().ask();
            round(&mut app);
            assert!(!still.note(app.world(), false, false, READY), "it draws");
        }
        assert!(rests(&mut app) && is_still(&mut app));

        let loading = app.world().resource::<Files>().loading().clone();
        let file = loading.begins("a.png".to_owned());
        assert!(!is_still(&mut app), "a file is read");
        drop(file);
        assert!(is_still(&mut app));

        // Bevy was asked for a file, and its thread did not begin yet.
        let waits = Arc::new(AtomicBool::new(true));
        let answer = Arc::clone(&waits);
        loading.ask_whether_it_waits(Arc::new(move || answer.load(Ordering::Relaxed)));
        assert!(!is_still(&mut app), "the scene waits for a file");
        waits.store(false, Ordering::Relaxed);
        assert!(is_still(&mut app));
    }
}
