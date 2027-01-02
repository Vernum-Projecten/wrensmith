// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The panel with everything about the thing that is selected: its name, its transform and all its parts.
//!
//! - `content`: what it shows of a thing, without a window
//! - `texts`: values as a file has them, and as a person reads and types them
//! - `reading`: finds the thing, and asks the desk and the engine about it
//! - `editing`: the fields that a person can change, and their edits
//! - `fields`: the state of each field
//! - `dragged`: how far a number goes while a person drags it
//! - `live`: a value that changes while the pointer moves
//! - `typed`: what stands in a field and is in no scene yet
//! - `colour`: a colour that a person chose, also for a simple shape, `colour_field` how its field looks, and
//!   `chooser` what a person does in it
//! - `light`: a colour that can be brighter than white
//! - `curves`: the pictures of the ready curves
//! - `used_colours`: the colours of the game, and those that the person chose last
//! - `view`: how it looks

mod chooser;
mod colour;
mod colour_field;
mod colour_square;
mod content;
mod curves;
mod documentation;
mod dragged;
mod editing;
mod fields;
mod files;
mod first;
mod light;
mod live;
mod number_field;
mod reading;
mod remove;
mod row_view;
#[cfg(test)]
mod sample;
mod searched;
mod sums;
mod texts;
mod things;
mod turns;
mod typed;
mod used_colours;
mod view;

use std::collections::{BTreeMap, BTreeSet};

use gpui_kit::assets::IconName;
use gpui_kit::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, Subscription, Task, Window,
};
use wrensmith_link::message::{PathInProject, ThingNumber};
use wrensmith_project::colours::Found;

use self::colour::Painting;
use self::files::Files;
use self::live::Live;
use crate::language::Text;
use crate::panels::{self, PanelKind, Side};
use crate::project::Project;
use crate::scenes::unseen::Unseen;
pub(crate) use content::written_value;
use content::{Content, Types};
use editing::{Editor, Key, Refused};
use reading::Asked;
use remove::Handles;
pub(crate) use remove::{RemoveComponent, add_items};
pub(crate) use texts::colour_in_file;
use things::{PointsFor, Things};
use turns::TypedTurn;
use typed::TypedIn;

pub(crate) fn add_panels(cx: &mut App) {
    let title = Text::new("panel.inspector");
    let build = Inspector::new;
    panels::add(
        PanelKind::of_project("inspector", title, Side::Right, 10, build)
            .icon(IconName::SlidersHorizontal),
        cx,
    );
}

/// What the panel is about.
#[derive(Debug)]
enum Shows {
    NoScene,
    NothingSelected,
    /// The first answer is on its way.
    Reading,
    Thing(Shown),
}

/// A thing on the screen. The edits go to this one, also when another one is selected already.
#[derive(Debug)]
struct Shown {
    scene: PathInProject,
    thing: ThingNumber,
    /// How many are selected.
    selected: usize,
    has_engine: bool,
    /// Nothing but names is here yet, because the 3D view is busy.
    is_coming: bool,
    content: Content,
}

/// A field in this panel has what a person typed last, so undo is about that first.
pub(crate) const CONTEXT: &str = "Inspector";

struct Inspector {
    project: Entity<Project>,
    focus: FocusHandle,
    /// Says why nobody can see the thing.
    unseen: Entity<Unseen>,
    shows: Shows,
    /// What the last question was about.
    asked: Option<Asked>,
    reading: Option<Task<()>>,
    /// What the engine said about the types. Another engine can know others.
    types: Types,
    /// The fields of `shows`.
    editors: BTreeMap<Key, Editor>,
    /// The degrees as a person typed them, as long as the scene is open.
    turns: Vec<TypedTurn>,
    /// The parts whose rotations show the four numbers of Bevy.
    as_four: BTreeSet<String>,
    refused: Option<Refused>,
    painting: Vec<Painting>,
    live: Option<Live>,
    files: Files,
    things: Things,
    points_for: Option<PointsFor>,
    /// The field that a person typed in since it has the focus.
    typed_in: Option<TypedIn>,
    /// The file of the colour that is shown, when it is not there or says something else.
    colour_file: Option<(String, Found)>,
    colour_look: Option<Task<()>>,
    /// The parts that are folded, and those that show all their values.
    folded: BTreeSet<String>,
    unfolded: BTreeSet<String>,
    /// What can have the focus in each part.
    titles: BTreeMap<String, Handles>,
    /// The part that gets the focus passes it on to its title.
    goes_to_title: bool,
    /// What stands here when a scene has a tab and the app does not have it.
    why_no_scene: Option<Text>,
    _changes: [Subscription; 5],
}

impl Inspector {
    fn new(project: Entity<Project>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let engine = project.read(cx).engine().clone();
        let scenes = engine.read(cx).scenes().clone();
        let own = cx.weak_entity();
        scenes.update(cx, |scenes, _| {
            scenes.fields_are_sent_by(CONTEXT, move |window, cx| {
                // Fails when the panel is gone, and its fields with it.
                let sent = own.update(cx, |this, cx| match window {
                    Some(window) => this.send_each(window, cx),
                    None => this.send_all(cx),
                });
                sent.unwrap_or_default()
            });
        });
        let focus = cx.focus_handle();
        let unseen = cx.new(|cx| Unseen::new(project.clone(), focus.clone(), cx));
        let mut this = Self {
            _changes: [
                cx.observe(&unseen, |_, _, cx| cx.notify()),
                cx.observe_self(Self::tell_typed),
                cx.observe(&project, |this, _, cx| this.look_for_a_reason(cx)),
                cx.observe_in(&engine, window, |this, _, window, cx| this.look(window, cx)),
                cx.observe_in(&scenes, window, |this, _, window, cx| this.look(window, cx)),
            ],
            project,
            focus,
            unseen,
            shows: Shows::NoScene,
            asked: None,
            reading: None,
            types: Types::new(),
            editors: BTreeMap::new(),
            turns: Vec::new(),
            as_four: BTreeSet::new(),
            refused: None,
            painting: Vec::new(),
            live: None,
            files: Files::default(),
            things: Things::default(),
            points_for: None,
            typed_in: None,
            colour_file: None,
            colour_look: None,
            folded: BTreeSet::new(),
            unfolded: BTreeSet::new(),
            titles: BTreeMap::new(),
            goes_to_title: false,
            why_no_scene: None,
        };
        this.look(window, cx);
        this
    }
}

impl Focusable for Inspector {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Returns a rotation with this x, y, z and w in degrees around X, Y and Z, as the inspector shows it.
pub(crate) fn degrees_for_person(turn: [f64; 4]) -> [String; 3] {
    texts::degrees_for_person(texts::degrees_of(turn))
}
