// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The panel with every thing of the scene in front, as a tree.
//!
//! The desk has the scene, and the engine of the window has what is chosen. Both are read here again when they change,
//! and the `Tree` of GPUI Kit draws the rows that are seen.
//!
//! - `rows`: the things in their order, and what each one shows
//! - `row`: one row, and carrying it to another place
//! - `commands`: renaming, deleting and moving

pub(crate) mod commands;
mod row;
mod rows;

use std::collections::{BTreeMap, BTreeSet};

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::component::tree::{TreeEvent, TreeState, tree};
use gpui_kit::component::{ActiveTheme, SelectionChange, Sizable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, ScrollStrategy, SharedString, Styled, Subscription, Task,
    Window, div,
};
use wrensmith_link::message::{PathInProject, ReadTree, ThingNumber};

use crate::engine::{Aim, Apart, Engine, Needs, in_order};
use crate::language::Text;
use crate::panels::{self, PanelKind, Side};
use crate::pieces::{Flat, WithIcon, WithTip, beside_words, muted};
use crate::project::Project;
use crate::scenes::add::{self, Add};
use crate::scenes::name;
use crate::scenes::open::{OpenScenes, Opened, Sent};
use crate::scenes::things::{self, Choice, Delete, DeleteFromMenu, Rename, RenameFromMenu, Wants};
use crate::theme::{TextSizes, of_design};
use commands::{KEY_CONTEXT, MoveDown, MoveIn, MoveOut, MoveUp, Renaming};
use row::Drop;
pub(crate) use rows::title_of;
use rows::{Rows, SCENE};

/// The name of the panel. It is that of the tabs of scenes too, so the panel comes to the front with each of them.
pub(crate) const PANEL: &str = "scene";

pub(crate) fn add_panels(cx: &mut App) {
    let title = Text::new("panel.scene");
    let build = |project: Entity<Project>, window: &mut Window, cx: &mut Context<SceneTree>| {
        SceneTree::new(&project, window, cx)
    };
    panels::add(
        PanelKind::of_project(PANEL, title, Side::Left, 30, build).icon(IconName::ListTree),
        cx,
    );
}

struct SceneTree {
    project: Entity<Project>,
    engine: Entity<Engine>,
    scenes: Entity<OpenScenes>,
    /// The scene that the rows are about. It stays while its tab is only covered.
    scene: Option<PathInProject>,
    /// The revision of the scene that was asked for last.
    revision: Option<u64>,
    rows: Rows,
    /// The things that are chosen, the newest last.
    chosen: Vec<ThingNumber>,
    /// Whether the row of the scene itself is chosen. It is no thing, so then none is.
    is_scene_chosen: bool,
    /// The rows that are open, by their id, for each scene that was seen.
    open: BTreeMap<Option<PathInProject>, BTreeSet<SharedString>>,
    tree: Entity<TreeState>,
    /// The field with the words that the rows have to have.
    search: Entity<InputState>,
    /// What these words find, or nothing without words.
    found: Option<Vec<ThingNumber>>,
    /// What the rows say is hidden and locked.
    apart: Option<[BTreeSet<ThingNumber>; 2]>,
    /// The camera with which the game starts.
    first: Option<ThingNumber>,
    /// The frame around the panel takes this one, and the rows get the focus from it.
    focus: FocusHandle,
    renaming: Option<Renaming>,
    /// Where the things go that a person carries.
    drop: Option<Drop>,
    /// Why the last change did not work, or what came out of it in another way.
    says: Option<SharedString>,
    reading: Option<Task<()>>,
    /// What stands here when a scene has a tab and the app does not have it.
    why_no_scene: Option<Text>,
    _changes: [Subscription; 8],
}

impl SceneTree {
    fn new(project: &Entity<Project>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let engine = project.read(cx).engine().clone();
        let scenes = engine.read(cx).scenes().clone();
        let tree = cx.new(|cx| TreeState::new(cx).multiple(true));
        let chosen = tree.read(cx).selection_events().clone();
        let focus = cx.focus_handle();
        let own = cx.weak_entity();
        scenes.update(cx, |scenes, _| {
            scenes.fields_are_sent_by(commands::FIELDS, move |window, cx| {
                // Fails when the panel is gone, and its field with it.
                drop(own.update(cx, |this, cx| {
                    let keeps_the_keys = window.filter(|_| this.renaming.is_some());
                    this.rename(cx);
                    if let Some(window) = keeps_the_keys {
                        this.tree.focus_handle(cx).focus(window, cx);
                    }
                }));
                Sent::default()
            });
        });
        let search = cx.new(|cx| {
            let field = InputState::new(window, cx).clean_on_escape();
            field.placeholder(Text::new("scene_tree.search"))
        });
        let mut this =
            Self {
                _changes: [
                    cx.on_focus(&focus, window, |this, window, cx| {
                        if this.scene.is_some() {
                            this.tree.focus_handle(cx).focus(window, cx);
                        }
                    }),
                    cx.observe(project, |this, _, cx| this.look_for_a_reason(cx)),
                    cx.observe_in(&engine, window, |this, _, window, cx| this.look(window, cx)),
                    cx.subscribe_in(&engine, window, |this, _, wants: &Wants, window, cx| {
                        match wants {
                            Wants::ToRename => this.begin_to_rename(window, cx),
                            Wants::ToFind => this.search.focus_handle(cx).focus(window, cx),
                        }
                    }),
                    cx.subscribe_in(&search, window, |this, _, event, window, cx| match event {
                        InputEvent::Change => this.search(cx),
                        InputEvent::PressEnter { .. } => this.choose_the_first(window, cx),
                        InputEvent::Blur | InputEvent::Focus => {}
                    }),
                    cx.observe_in(&scenes, window, |this, _, window, cx| this.look(window, cx)),
                    cx.subscribe(&tree, |this, _, event, _| match event {
                        // The search opens everything itself.
                        _ if this.found.is_some() => {}
                        TreeEvent::Expanded(id) => {
                            this.open_rows().insert(id.clone());
                        }
                        TreeEvent::Collapsed(id) => {
                            this.open_rows().remove(id);
                        }
                    }),
                    cx.subscribe(&chosen, |this, _, _: &SelectionChange, cx| {
                        this.hear_of_the_rows(cx);
                    }),
                ],
                engine,
                scenes,
                scene: None,
                revision: None,
                rows: Rows::default(),
                chosen: Vec::new(),
                is_scene_chosen: false,
                open: BTreeMap::new(),
                tree,
                project: project.clone(),
                search,
                found: None,
                apart: None,
                first: None,
                focus,
                renaming: None,
                drop: None,
                says: None,
                reading: None,
                why_no_scene: None,
            };
        this.look(window, cx);
        this
    }

    fn look_for_a_reason(&mut self, cx: &mut Context<Self>) {
        let why = self.project.read(cx).why_no_scene(cx);
        if std::mem::replace(&mut self.why_no_scene, why) != why {
            cx.notify();
        }
    }

    /// Takes over what is new about the scene in front and about what is chosen.
    fn look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.look_for_a_reason(cx);
        let engine = self.engine.read(cx);
        let scenes = self.scenes.read(cx);
        let revision = |scene: &PathInProject| match scenes.get(scene) {
            Some(Opened::IsOpen(state)) => Some(state.revision),
            _ => None,
        };
        let scene = engine.scene_in_view().or(self.scene.as_ref());
        let scene = scene.filter(|scene| revision(scene).is_some()).cloned();
        let now = scene.as_ref().and_then(revision);
        if self.scene != scene {
            // A name that somebody typed is for the scene from before.
            self.rename(cx);
            self.scene = scene;
            (self.rows, self.revision, self.says) = (Rows::default(), None, None);
            (self.renaming, self.reading, self.chosen) = (None, None, Vec::new());
            self.end_the_search(window, cx);
            self.fill(cx);
        }
        if self.revision != now {
            self.revision = now;
            self.read(window, cx);
        }
        self.hear_of_the_choice(window, cx);
        let apart = self
            .scene
            .as_ref()
            .map(|scene| self.engine.read(cx).all_apart(scene));
        let aims = self.scene.as_ref();
        let aims = aims.and_then(|scene| self.engine.read(cx).aims(scene));
        let first = aims.and_then(|aims| aims.first);
        if self.apart != apart || self.first != first {
            self.apart = apart;
            self.first = first;
            self.fill(cx);
        }
    }

    fn read(&mut self, window: &Window, cx: &Context<Self>) {
        let Some(scene) = self.scene.clone() else {
            return;
        };
        let things = self.scenes.read(cx).ask(ReadTree { scene });
        self.reading = things.map(|things| {
            cx.spawn_in(window, async move |this, cx| {
                let Ok(things) = things.answer().await else {
                    return;
                };
                let rows = Rows::new(things);
                // Fails when the panel closed in the meantime.
                drop(this.update_in(cx, |this, window, cx| this.take(rows, window, cx)));
            })
        });
    }

    fn take(&mut self, rows: Rows, window: &mut Window, cx: &mut Context<Self>) {
        if self.rows == rows {
            return;
        }
        let last = self.chosen.last();
        let is_new = last.is_some_and(|last| !self.rows.has(*last) && rows.has(*last));
        self.rows = rows;
        let is_gone = |it: &Renaming| !self.rows.has(it.thing);
        if self.renaming.as_ref().is_some_and(is_gone) {
            self.renaming = None;
            self.tell_typed(cx);
        }
        if is_new {
            self.search_shows_the_choice(window, cx);
            self.show_the_choice(cx);
        } else {
            self.keep_what_was_found(cx);
            self.fill(cx);
        }
    }

    fn open_rows(&mut self) -> &mut BTreeSet<SharedString> {
        let open = self.open.entry(self.scene.clone());
        open.or_insert_with(|| BTreeSet::from([SCENE.into()]))
    }

    /// Returns what the words in the field find, or nothing when there are none.
    fn find(&self, cx: &App) -> Option<Vec<ThingNumber>> {
        let words = self.search.read(cx).value();
        (!words.trim().is_empty()).then(|| self.rows.find(&words))
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        if self.find(cx).is_some() {
            self.keep_what_was_found(cx);
            self.fill(cx);
        } else {
            // What was chosen in the search stays in sight.
            self.show_the_choice(cx);
        }
    }

    /// Whether a person can choose a thing. In a search that is only what it found, so nothing happens to a thing that
    /// they do not see or did not look for.
    fn can_choose(&self, thing: ThingNumber) -> bool {
        let found = self.found.as_ref();
        found.is_none_or(|found| found.contains(&thing))
    }

    /// Takes what the search does not find out of the choice, everywhere in the window.
    fn keep_what_was_found(&mut self, cx: &mut Context<Self>) {
        self.found = self.find(cx);
        let stays = |thing: &&ThingNumber| !self.rows.has(**thing) || self.can_choose(**thing);
        let chosen: Vec<_> = self.chosen.iter().filter(stays).copied().collect();
        if chosen != self.chosen {
            self.tell(chosen, cx);
        }
    }

    fn end_the_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search
            .update(cx, |search, cx| search.set_value("", window, cx));
        self.found = None;
    }

    /// Ends the search when somebody chose something else in the view or pasted it.
    fn search_shows_the_choice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.found = self.find(cx);
        let mut chosen = self.chosen.iter();
        if chosen.any(|thing| self.rows.has(*thing) && !self.can_choose(*thing)) {
            self.end_the_search(window, cx);
        }
    }

    fn choose_the_first(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(first) = self.found.as_ref().and_then(|found| found.first().copied()) {
            self.choose(vec![first], cx);
            self.tree.focus_handle(cx).focus(window, cx);
        }
    }

    /// Returns what the menu of this row is about, when that can look as the view does.
    fn aim_from(&self, thing: ThingNumber, cx: &App) -> Option<Aim> {
        let (engine, scene) = (self.engine.read(cx), self.scene.as_ref()?);
        let is_alone = self.chosen == [thing] || !self.chosen.contains(&thing);
        engine.aim_of(scene, thing).filter(|_| is_alone)
    }

    /// Returns how many things the menu of this row is about.
    fn count_from(&self, thing: ThingNumber) -> usize {
        if self.chosen.contains(&thing) {
            self.chosen.len()
        } else {
            1
        }
    }

    /// Whether the game starts with this camera.
    fn is_first(&self, thing: ThingNumber) -> bool {
        self.first == Some(thing)
    }

    /// Returns what a screen reader hears for a row.
    fn says(&self, thing: ThingNumber, name: SharedString, cx: &App) -> SharedString {
        // Without a name of its own, a thing says its kind already.
        let kind = self.rows.own_name(thing).and_then(|own| {
            let kind = SharedString::from(self.rows.look(thing).of_a_thing()?);
            let is_said = own.to_lowercase().contains(&kind.to_lowercase());
            (!is_said).then_some(kind)
        });
        let name = match kind {
            Some(kind) => {
                Text::new("scene_tree.row_kind").with(&[("name", &name), ("kind", &kind)])
            }
            None => name,
        };
        let name = if self.is_first(thing) {
            Text::new("scene_tree.row_first").with(&[("name", &name)])
        } else {
            name
        };
        let is_apart = |how| self.is_apart(thing, how, cx);
        let words = match (is_apart(Apart::Hidden), is_apart(Apart::Locked)) {
            (false, false) => return name,
            (true, false) => Text::new("scene_tree.row_hidden"),
            (false, true) => Text::new("scene_tree.row_locked"),
            (true, true) => Text::new("scene_tree.row_both"),
        };
        words.with(&[("name", &name)])
    }

    /// Gives the rows to GPUI Kit, and chooses the same ones again.
    fn fill(&mut self, cx: &mut Context<Self>) {
        self.found = self.find(cx);
        // A search that finds nothing leaves no row, and the tree keeps the keyboard.
        let finds_nothing = self.found.as_ref().is_some_and(Vec::is_empty);
        let scene = self.scene.clone().filter(|_| !finds_nothing);
        let items = scene.map(|scene| {
            let open = self.open_rows().clone();
            self.rows.items(
                name(&scene).into(),
                &open,
                self.found.as_deref(),
                |thing, name| self.says(thing, name, cx),
            )
        });
        let ids: Vec<_> = self.chosen.iter().map(|thing| rows::id(*thing)).collect();
        // A search does not find the scene itself, and choosing it there would fill the rows again without end.
        let is_scene_chosen = self.is_scene_chosen && ids.is_empty() && self.found.is_none();
        self.tree.update(cx, |tree, cx| {
            tree.set_items(items.into_iter().collect::<Vec<_>>(), cx);
            let mut places: Vec<_> = ids.iter().filter_map(|id| tree.index_of(id)).collect();
            if is_scene_chosen {
                places.push(0);
            }
            tree.set_selected_indices(places, cx);
        });
        cx.notify();
    }

    /// Takes over what somebody chose in the 3D view, and shows its row.
    fn hear_of_the_choice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(scene) = &self.scene else {
            return;
        };
        let chosen = self.engine.read(cx).selected(scene);
        if chosen == self.chosen {
            return;
        }
        self.chosen = chosen.to_vec();
        if self.search.focus_handle(cx).is_focused(window) {
            // A click takes the keyboard out of the field, so this answers one from before the person typed.
            self.keep_what_was_found(cx);
        } else {
            self.search_shows_the_choice(window, cx);
        }
        self.show_the_choice(cx);
    }

    /// Opens the tree so far that a person sees what was chosen last.
    fn show_the_choice(&mut self, cx: &mut Context<Self>) {
        if let Some(last) = self.chosen.last().copied() {
            let around: Vec<_> = self.rows.around(last).map(rows::id).collect();
            self.open_rows().insert(SCENE.into());
            self.open_rows().extend(around);
            self.fill(cx);
            self.tree.update(cx, |tree, _| {
                if let Some(place) = tree.index_of(&rows::id(last)) {
                    tree.scroll_to_item(place, ScrollStrategy::Nearest);
                }
            });
        } else {
            self.fill(cx);
        }
    }

    /// Takes over what a person chose in the rows.
    fn hear_of_the_rows(&mut self, cx: &mut Context<Self>) {
        let tree = self.tree.read(cx);
        let id = |place| Some(tree.entry(place)?.item().id.clone());
        let mut places = tree.selected_indices();
        // The one that the keys go on from counts as the newest.
        if let Some(last) = tree.selected_index()
            && let Some(at) = places.iter().position(|place| *place == last)
        {
            places.remove(at);
            places.push(last);
        }
        let ids: Vec<_> = places.into_iter().filter_map(id).collect();
        let is_seen = |thing: &&ThingNumber| tree.index_of(&rows::id(**thing)).is_some();
        let before: BTreeSet<_> = self.chosen.iter().filter(is_seen).copied().collect();
        let chosen: Vec<_> = ids.iter().filter_map(|id| rows::thing(id)).collect();
        if ids.iter().any(|id| !self.can_choose_row(id)) {
            let found = self.found_from(chosen, cx);
            return self.choose(found, cx);
        }
        self.is_scene_chosen = ids.iter().any(|id| id == SCENE);
        // New rows say so too, and then nothing else is chosen.
        if before != chosen.iter().copied().collect() {
            self.tell(chosen, cx);
        }
        cx.notify();
    }

    fn can_choose_row(&self, id: &SharedString) -> bool {
        rows::thing(id).map_or(self.found.is_none(), |thing| self.can_choose(thing))
    }

    /// Returns what the search found of these things. When a key went to one that it did not find, the next one in that
    /// direction counts, or else the choice stays.
    fn found_from(&self, things: Vec<ThingNumber>, cx: &App) -> Vec<ThingNumber> {
        let tree = self.tree.read(cx);
        if let ([at], Some(last)) = (tree.selected_indices().as_slice(), self.chosen.last()) {
            let before = tree.index_of(&rows::id(*last));
            let hit = |place: usize| {
                let thing = rows::thing(&tree.entry(place)?.item().id)?;
                self.can_choose(thing).then_some(thing)
            };
            let next = if before.is_some_and(|before| before < *at) {
                let count = self.rows.count().saturating_add(1);
                (*at..count).find_map(hit)
            } else {
                (0..*at).rev().find_map(hit)
            };
            return next.map_or_else(|| self.chosen.clone(), |next| vec![next]);
        }
        let found = things.into_iter();
        found.filter(|thing| self.can_choose(*thing)).collect()
    }

    /// Chooses these things and nothing else.
    fn choose(&mut self, things: Vec<ThingNumber>, cx: &mut Context<Self>) {
        self.tell(things, cx);
        self.fill(cx);
    }

    /// Chooses what an edit left. Nobody lost a choice with that.
    fn go_on_with(&mut self, things: Vec<ThingNumber>, cx: &mut Context<Self>) {
        self.tell_by(Engine::select, things, cx);
        self.fill(cx);
    }

    fn tell(&mut self, things: Vec<ThingNumber>, cx: &mut Context<Self>) {
        self.tell_by(Engine::select_by_hand, things, cx);
    }

    fn tell_by(
        &mut self,
        select: fn(&mut Engine, &PathInProject, Vec<ThingNumber>, &mut Context<Engine>),
        things: Vec<ThingNumber>,
        cx: &mut Context<Self>,
    ) {
        self.chosen.clone_from(&things);
        if let Some(scene) = self.scene.clone() {
            let engine = self.engine.clone();
            // The later choice counts, also when a click in the view has no answer yet.
            in_order(&self.engine, Needs::Nothing, cx, move |cx| {
                engine.update(cx, |engine, cx| select(engine, &scene, things, cx));
            });
        }
    }
}

impl SceneTree {
    /// The search, and what opens the window for adding beside it.
    fn top(&self, cx: &App) -> impl IntoElement + use<> {
        h_flex()
            .flex_row_dir(cx)
            .flex_shrink_0()
            .p_1()
            .gap_1()
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.search)
                        .id("find-thing")
                        .small()
                        .prefix(beside_words(IconName::Search))
                        .cleanable(true)
                        .bg_field(cx)
                        .aria_label(Text::new("scene_tree.search")),
                ),
            )
            .child(self.add_button(cx))
    }

    /// Opens the window with what can go into the scene.
    fn add_button(&self, cx: &App) -> Button {
        let (name, project) = (Text::new("add.command"), self.project.clone());
        Button::new("add-to-scene")
            .only_icon(IconName::Plus)
            .w(of_design(32.))
            .flat(cx)
            .flex_shrink_0()
            .accessibility_label(name)
            .with_name_or_reason(name, &Add, move |cx| add::why_not(&Add, &project, cx), cx)
            .on_click(|_, window, cx| window.dispatch_action(Box::new(Add), cx))
    }
}

impl Focusable for SceneTree {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for SceneTree {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let panel = v_flex()
            .size_full()
            .min_h_0()
            .bg(cx.theme().sidebar)
            .key_context(KEY_CONTEXT);
        if self.scene.is_none() {
            let why = self.why_no_scene;
            let words = why.unwrap_or(Text::new("scene_tree.no_scene"));
            return panel.p_3().child(muted("no-scene", words, cx));
        }
        let rows = tree(&self.tree, {
            let this = this.clone();
            move |_, entry, is_chosen, _, cx| row::row(&this, entry, is_chosen, cx)
        })
        .context_menu({
            let this = this.clone();
            move |_, entry, menu, window, cx| row_menu(&this, &entry.item().id, menu, window, cx)
        });
        let keys = self.tree.focus_handle(cx);
        let finds_nothing = self.found.as_ref().is_some_and(Vec::is_empty);
        let says = self.says.clone().map(|why| {
            div()
                .id("scene-tree-says")
                .test_support()
                .p_2()
                .border_t_1()
                .border_color(cx.theme().warning)
                .child(LiveRegion::new("why", why).assertive())
        });
        let can_be_chosen = |scene| self.engine.read(cx).can_be_chosen(scene);
        let has_things = !self.chosen.is_empty() || self.scene.as_ref().is_some_and(can_be_chosen);
        things::handle_clipboard(panel, &self.project, cx)
            .when(has_things, |panel| {
                let rename = commands::hears(&this, Self::begin_to_rename);
                let delete = commands::hears(&this, |this, _, cx| this.delete(cx));
                let (rename_too, delete_too) = (rename.clone(), delete.clone());
                let up = commands::hears(&this, |this, _, cx| this.move_up(cx));
                let down = commands::hears(&this, |this, _, cx| this.move_down(cx));
                let inside = commands::hears(&this, |this, _, cx| this.move_in(cx));
                let out = commands::hears(&this, |this, _, cx| this.move_out(cx));
                panel
                    .on_action(move |_: &Rename, window, cx| rename(window, cx))
                    .on_action(move |_: &Delete, window, cx| delete(window, cx))
                    .on_action(move |_: &RenameFromMenu, window, cx| rename_too(window, cx))
                    .on_action(move |_: &DeleteFromMenu, window, cx| delete_too(window, cx))
                    .on_action(move |_: &MoveUp, window, cx| up(window, cx))
                    .on_action(move |_: &MoveDown, window, cx| down(window, cx))
                    .on_action(move |_: &MoveIn, window, cx| inside(window, cx))
                    .on_action(move |_: &MoveOut, window, cx| out(window, cx))
            })
            .child(self.top(cx))
            .children(finds_nothing.then(|| {
                let text = Text::new("scene_tree.no_match");
                div().px_3().py_1().child(muted("no-match", text, cx))
            }))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    // NOTE: gpui-base, `TreeState::select_by_typing`: letters go to a name, and nothing says that somebody
                    // types one. Then "chair" would go to the chair and hide it with its H. The search finds names.
                    .capture_key_down(move |event, window, cx| {
                        if keys.is_focused(window) && types_something(event) {
                            cx.stop_propagation();
                        }
                    })
                    .child(rows),
            )
            .children(says)
    }
}

/// Puts what one can do with the things of a row into its right-click menu.
fn row_menu(
    this: &Entity<SceneTree>,
    row: &SharedString,
    menu: PopupMenu,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let thing = rows::thing(row);
    if !thing.is_some_and(|thing| this.read(cx).can_choose(thing)) {
        return menu;
    }
    let menu = menu.action_context(this.read(cx).tree.focus_handle(cx));
    let aim = thing.and_then(|thing| this.read(cx).aim_from(thing, cx));
    let count = thing.map_or(0, |thing| this.read(cx).count_from(thing));
    things::on_a_thing(count, aim)
        .into_iter()
        .fold(menu, |menu, group| {
            let choices = group.into_iter();
            choices.fold(menu.separator(), |menu, choice| match choice {
                Choice::Does(name, action) => menu.menu(name, action),
                Choice::Inside(name, groups) => {
                    menu.submenu(name, window, cx, move |menu, _, _| {
                        groups.iter().fold(menu, |menu, group| {
                            group.iter().fold(menu.separator(), |menu, item| {
                                let action = item.action.boxed_clone();
                                menu.menu_with_disabled(item.name, action, item.is_off)
                            })
                        })
                    })
                }
            })
        })
}

/// Whether a key puts a letter or a sign in a text.
fn types_something(event: &KeyDownEvent) -> bool {
    let key = &event.keystroke;
    let held = key.modifiers.control || key.modifiers.alt || key.modifiers.platform;
    let typed = key.key_char.as_deref().unwrap_or_default();
    !held && !typed.is_empty() && !typed.chars().any(char::is_control)
}
