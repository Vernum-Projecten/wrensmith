// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person answers when the app does not know which checkpoints belong to a project, or cannot finish.

use std::fs;

use wrensmith_checkpoint::{
    Checkpoints, Choice, InUse, Recovered, Rule, StoreError, StoreOf, WhyStays,
};

use super::guard::{Guard, lock};
use super::open_everything;
use crate::support::{Answer, asked, later, quiet};

/// Damages the note about a restore, and goes on without it.
pub(super) fn lose_note(guard: &Guard<'_>) -> Answer {
    let note = guard.world.store()?.join("restoring.json");
    if !note.exists() {
        return Ok(());
    }
    fs::write(note, "{")?;
    let checkpoints = guard.world.open()?;
    let answer = checkpoints.unfinished(&quiet());
    if !matches!(answer, Err(StoreError::DamagedNote(_))) {
        return Err(format!("the damaged note gave {answer:?}").into());
    }
    recover(guard, &checkpoints)
}

/// Goes on without what the restore left.
fn recover(guard: &Guard<'_>, checkpoints: &Checkpoints) -> Answer {
    let answer = checkpoints.recover(&quiet());
    let is_told = |recovered: &Recovered| {
        let mut whys = recovered.stays.iter().map(|stays| stays.why);
        whys.any(|why| why == WhyStays::Closed)
    };
    if *lock(&guard.is_closed) && answer.as_ref().map_or(true, is_told) {
        open_everything(guard);
        checkpoints.recover(&quiet())?;
        return Ok(());
    }
    answer?;
    Ok(())
}

/// Finds the only store there is.
fn own_store(guard: &Guard<'_>) -> Result<StoreOf, Box<dyn std::error::Error>> {
    let mut stores = guard.world.stores().list()?.stores;
    match (stores.pop(), stores.pop()) {
        (Some(store), None) => Ok(store),
        other => Err(format!("not one store: {other:?}").into()),
    }
}

/// Deletes the store that the project does not use, because the other steps look for the only one.
fn delete(guard: &Guard<'_>, is_other: impl Fn(&StoreOf) -> bool) -> Answer {
    let stores = guard.world.stores();
    let mut others = stores.list()?.stores.into_iter().filter(is_other);
    let other = others.next().ok_or("the other store is gone")?;
    Ok(stores.delete(&other, &quiet())?)
}

fn clean_up(guard: &Guard<'_>, checkpoints: &Checkpoints) -> Answer {
    let rule = Rule { days: 0, newest: 1 };
    match checkpoints.clean_up(rule, later(), &quiet()) {
        Err(StoreError::Damaged(_)) if *lock(&guard.is_damaged) => Ok(()),
        cleaned => cleaned.map(drop).map_err(Into::into),
    }
}

/// Gives the checkpoints to another project, which works on for a long time.
pub(super) fn by_mistake(guard: &Guard<'_>) -> Answer {
    let store = own_store(guard)?;
    let folder = guard.world.path("castle");
    fs::create_dir_all(&folder)?;
    let castle = guard.world.choose(&folder, Choice::ByHand(&store))?;
    castle.record(asked("castle"), &quiet())?;
    clean_up(guard, &castle)?;
    delete(guard, |store| {
        let project = store.project.as_ref();
        project.is_some_and(|project| project.raw().ends_with("castle"))
    })
}

/// Begins without a checkpoint, and takes the earlier ones back.
pub(super) fn start_new(guard: &Guard<'_>) -> Answer {
    let store = own_store(guard)?;
    let game = guard.world.game();
    let new = guard.world.choose(&game, Choice::StartNew)?;
    recover(guard, &new)?;
    new.record(asked("new"), &quiet())?;
    clean_up(guard, &new)?;
    guard.world.choose(&game, Choice::ByHand(&store))?;
    delete(guard, |store| store.is_in_use == InUse::No)
}
