// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use gpui_kit::assets::IconName;
use gpui_kit::base::actions::{Cancel, Confirm, SelectDown, SelectUp};
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::label::Label;
use gpui_kit::component::list::{List, ListDelegate, ListItem, ListState};
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme, Icon, IndexPath, Sizable, StyledExt, ThemeStyled, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Action, AnyElement, App, AppContext, Context, Div, Entity, FocusHandle, Focusable,
    InteractiveElement, IntoElement, MouseButton, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Task, WeakEntity, Window, anchored, deferred,
    div, rems,
};
use wrensmith_link::message::{PathInProject, SceneFile};
use wrensmith_project::{Foreign, scenes};

use super::look::{self, Found, Missing, Patience};
use super::manage::name::Problem;
use super::open::FilesChanged;
use super::things::{Delete, DeleteFromMenu, Duplicate, Rename, RenameFromMenu};
use super::{SCENE, manage, name};
use crate::language::Text;
use crate::panels::documents::{self, Open};
use crate::pieces::{WithTip, at_start, button, button_with_icon, mark, muted, spoken, text};
use crate::project::Project;
use crate::tasks::{EVERY, Look};
use crate::theme::TextSizes;
use crate::{menus, messages};

/// The keys for a scene work while the list has the focus, which its search field holds.
pub(super) const KEYS: &str = "SceneList > Input";
const KEY_CONTEXT: &str = "SceneList";

/// The panel with every scene of the game. A click or Enter opens one.
pub(super) struct SceneList {
    project: Entity<Project>,
    /// The folder that the list is about.
    folder: Option<PathBuf>,
    found: Option<Found>,
    list: Entity<ListState<Rows>>,
    /// Has the focus while there is no list.
    focus: FocusHandle,
    look: Option<Look>,
    /// The person asked for a look, and waits for what it finds.
    waits: bool,
    /// What a screen reader hears, once the person asked for a look.
    news: Option<Text>,
    patience: Patience,
    listens: Option<Task<()>>,
    /// Asks for a look again and again, while the window is in front.
    repeats: Option<Task<()>>,
    _changes: [Subscription; 4],
}

impl SceneList {
    pub(super) fn new(
        project: Entity<Project>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let rows = Rows::default();
        let scenes = project.read(cx).engine().read(cx).scenes().clone();
        let mut this = Self {
            _changes: [
                cx.observe_in(&project, window, |this, project, window, cx| {
                    if this.folder != project.read(cx).game_folder() {
                        this.begin(window, cx);
                    }
                    // The folder can be away.
                    this.fill(window, cx);
                }),
                cx.observe_in(&scenes, window, |this, _, window, cx| this.fill(window, cx)),
                cx.subscribe(&scenes, |this, _, _: &FilesChanged, _| {
                    if let Some(look) = &this.look {
                        look.at_once();
                    }
                }),
                // The person comes back from another program, which can have made a scene.
                cx.observe_window_activation(window, |this, window, cx| {
                    if let Some(look) = &this.look
                        && window.is_window_active()
                    {
                        look.at_once();
                    }
                    this.look_while_in_front(window, cx);
                }),
            ],
            project,
            folder: None,
            found: None,
            list: cx.new(|cx| ListState::new(rows, window, cx).searchable(true)),
            focus: cx.focus_handle(),
            look: None,
            waits: false,
            news: None,
            patience: Patience::default(),
            listens: None,
            repeats: None,
        };
        this.begin(window, cx);
        this.look_while_in_front(window, cx);
        this
    }

    /// Looks for the scenes of another folder. The old list stays until the first ones are there.
    fn begin(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.folder = self.project.read(cx).game_folder();
        let Some(folder) = self.folder.clone() else {
            return;
        };
        let scenes = self.project.read(cx).engine().read(cx).scenes().clone();
        scenes.update(cx, |scenes, cx| scenes.look_for_kept(folder.clone(), cx));
        let (look, found) = look::begin(folder, self.patience, cx);
        self.look = Some(look);
        self.listens = Some(cx.spawn_in(window, async move |this, cx| {
            while let Ok(found) = found.recv().await {
                let taken = this.update_in(cx, |this, window, cx| this.take(found, window, cx));
                if taken.is_err() {
                    return;
                }
            }
        }));
    }

    /// Asks every two seconds for a look, until the window is no longer in front.
    fn look_while_in_front(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.repeats = window.is_window_active().then(|| {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(EVERY).await;
                    if this.update(cx, |this, _| this.look_again()).is_err() {
                        return;
                    }
                }
            })
        });
    }

    fn look_again(&self) {
        if let Some(look) = &self.look {
            look.again();
        }
    }

    fn take(&mut self, found: Found, window: &mut Window, cx: &mut Context<Self>) {
        self.waits = false;
        // A later look can find the rest, and then the words of before are not true any more.
        self.news = self.news.map(|_| about(found.missing));
        self.found = Some(found);
        self.fill(window, cx);
        cx.notify();
    }

    /// Lists what the disk has and what is open in the app, which can have a scene whose file is gone.
    fn fill(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(found) = &self.found else {
            return;
        };
        let on_the_disk = found.scenes.iter().map(|scene| (scene.clone(), None));
        let mut all: BTreeMap<_, _> = on_the_disk.collect();
        let mut open = BTreeSet::new();
        let project = self.project.read(cx);
        // While the folder is away, the window says that in another place.
        if project.gone().is_none() {
            let scenes = project.engine().read(cx).scenes().read(cx);
            for kept in scenes.kept() {
                let work = if kept.is_perhaps_of_another_project {
                    Work::PerhapsOfAnother
                } else if all.contains_key(&kept.scene) {
                    Work::NotSaved
                } else {
                    Work::NotOnDisk
                };
                all.insert(kept.scene.clone(), Some(work));
            }
            for (scene, state) in scenes.all_open() {
                let work = match state.file {
                    SceneFile::Gone => Some(Work::NotOnDisk),
                    _ => state.is_unsaved.then_some(Work::NotSaved),
                };
                all.insert(scene.clone(), work);
                open.insert(scene.clone());
            }
        }
        let rows = all.into_iter();
        let all = rows.map(|(scene, work)| Row {
            is_first: found.first.as_ref() == Some(&scene),
            is_open: open.contains(&scene),
            scene,
            work,
        });
        let all: Vec<_> = all.collect();
        if self.list.read(cx).delegate().all == all {
            return;
        }
        let had_focus = self.focus_handle(cx).contains_focused(window, cx);
        self.list.update(cx, |list, cx| {
            let rows = list.delegate_mut();
            let chosen = rows.chosen().cloned();
            rows.take(all);
            // The list of GPUI Kit keeps the place, and a new scene can stand there now.
            let place = chosen.and_then(|scene| rows.place_of(&scene));
            list.set_selected_index(place, window, cx);
            cx.notify();
        });
        if had_focus {
            self.focus_handle(cx).focus(window, cx);
        }
        cx.notify();
    }

    fn has_list(&self, cx: &App) -> bool {
        !self.list.read(cx).delegate().all.is_empty()
    }
}

/// Something that a person does with the file of the chosen scene.
type Does = fn(&Entity<Project>, PathInProject, &mut Window, &mut App);

impl SceneList {
    /// Lets the part hear the keys and the menus, as far as the chosen scene can do it.
    fn handle(&self, part: Div, cx: &Context<Self>) -> Div {
        let chosen = self.list.read(cx).delegate().row();
        let chosen =
            chosen.filter(|row| row.has_a_whole_file() && manage::can_make(&self.project, cx));
        let Some(scene) = chosen.map(|row| row.scene.clone()) else {
            return part;
        };
        let does = |does: Does| {
            let (project, scene) = (self.project.clone(), scene.clone());
            move |window: &mut Window, cx: &mut App| {
                let (project, scene) = (project.clone(), scene.clone());
                menus::close_open(window, cx, move |window, cx| {
                    does(&project, scene, window, cx);
                });
            }
        };
        let own = cx.weak_entity();
        let rename = move |window: &mut Window, cx: &mut App| {
            let own = own.clone();
            menus::close_open(window, cx, move |window, cx| {
                // Fails when the panel is gone.
                drop(own.update(cx, |this, cx| this.begin_to_rename(window, cx)));
            });
        };
        let duplicate =
            does(|project, scene, window, cx| manage::duplicate(project, scene, window, cx));
        let away: Does = |project, scene, window, cx| manage::delete(project, scene, window, cx);
        let (delete, delete_too) = (does(away), does(away));
        let rename_too = rename.clone();
        let list = self.list.clone();
        part.on_action(move |_: &Rename, window, cx| rename(window, cx))
            .on_action(move |_: &RenameFromMenu, window, cx| rename_too(window, cx))
            .on_action(move |_: &Duplicate, window, cx| duplicate(window, cx))
            .on_action(move |_: &DeleteFromMenu, window, cx| delete_too(window, cx))
            .on_action(move |_: &Delete, window, cx| {
                // The key belongs to the text in the search, when there is one, and to a name that is typed.
                let rows = list.read(cx).delegate();
                if rows.query.is_empty() && rows.renaming.is_none() {
                    delete(window, cx);
                } else {
                    cx.propagate();
                }
            })
    }

    /// Shows a field in the row of the chosen scene.
    fn begin_to_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rows = self.list.read(cx).delegate();
        let Some(scene) = rows.chosen().cloned() else {
            return;
        };
        if rows.renaming.as_ref().is_some_and(|it| it.scene == scene) {
            return;
        }
        let now = SharedString::from(manage::name::of(&scene).to_owned());
        let input = cx.new(|cx| InputState::new(window, cx).default_value(now));
        let hears = cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => this.rename(true, window, cx),
            // As in the file managers of the systems, a click elsewhere keeps the name.
            InputEvent::Blur => this.rename(false, window, cx),
            InputEvent::Change => this.list.update(cx, |_, cx| cx.notify()),
            InputEvent::Focus => {}
        });
        input.focus_handle(cx).focus(window, cx);
        // The first letter then replaces the old name.
        input.update(cx, |input, cx| input.select_all(window, cx));
        let panel = cx.weak_entity();
        self.list.update(cx, |list, cx| {
            list.delegate_mut().renaming = Some(Renaming {
                scene,
                input,
                panel,
                _hears: hears,
            });
            cx.notify();
        });
    }

    /// Takes the typed name. One that does not work stays in its field for Enter, and is given up by a click elsewhere.
    fn rename(&mut self, is_enter: bool, window: &mut Window, cx: &mut Context<Self>) {
        let rows = self.list.read(cx).delegate();
        let Some(renaming) = &rows.renaming else {
            return;
        };
        let (from, to) = (renaming.scene.clone(), renaming.name(&rows.all, cx));
        if is_enter && to.is_err() {
            return;
        }
        self.stop_renaming(is_enter, window, cx);
        if let Ok(to) = to
            && to != from
        {
            manage::rename(&self.project, from, to, window, cx);
        }
    }

    fn stop_renaming(&self, takes_the_keys: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.list.update(cx, |list, cx| {
            list.delegate_mut().renaming = None;
            cx.notify();
        });
        if takes_the_keys {
            self.focus_handle(cx).focus(window, cx);
        }
    }

    /// The menu of the chosen scene.
    fn menu(&self, menu: PopupMenu, cx: &App) -> PopupMenu {
        let rows = self.list.read(cx).delegate();
        let Some(row) = rows.row() else {
            return menu;
        };
        let folder = self
            .folder
            .as_ref()
            .filter(|_| row.work != Some(Work::NotOnDisk));
        // The menu shows its key. With a text in the search the key belongs to that, and then the menu shows none.
        let delete: Box<dyn Action> = if rows.query.is_empty() {
            Box::new(Delete)
        } else {
            Box::new(DeleteFromMenu)
        };
        let menu = menu
            .action_context(self.list.focus_handle(cx))
            .menu(Text::new("scenes.open"), Box::new(open(&row.scene)))
            .when(
                row.has_a_whole_file() && manage::can_make(&self.project, cx),
                |menu| {
                    menu.separator()
                        .menu(Text::new("things.rename"), Box::new(Rename))
                        .menu(Text::new("things.duplicate"), Box::new(Duplicate))
                        .menu(Text::new("things.delete"), delete)
                },
            );
        match folder {
            None => menu,
            Some(folder) => {
                let file = folder.join(row.scene.as_str());
                let show = PopupMenuItem::new(Text::new("message.show_file"))
                    .on_click(move |_, _, cx| messages::show_file(file.clone(), cx));
                menu.separator().item(show)
            }
        }
    }
}

fn open(scene: &PathInProject) -> Open {
    let tab = documents::name(SCENE, scene.as_str());
    Open { tab }
}

impl Focusable for SceneList {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        if self.has_list(cx) {
            self.list.focus_handle(cx)
        } else {
            self.focus.clone()
        }
    }
}

impl Render for SceneList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = self.content(window, cx);
        // Without a scene the button stands below the words about that.
        let is_empty = self.found.is_some() && !self.has_list(cx);
        let new = (!is_empty).then(|| div().flex_shrink_0().p_2().child(self.new_scene(cx)));
        v_flex()
            .size_full()
            .min_h_0()
            .bg(cx.theme().sidebar)
            .child(div().flex_1().min_h_0().child(content))
            .children(new)
    }
}

impl SceneList {
    fn new_scene(&self, cx: &App) -> Button {
        let off =
            (!manage::can_make(&self.project, cx)).then(|| Text::new("scene_file.not_trusted"));
        let project = self.project.clone();
        button_with_icon("new-scene", IconName::Plus, Text::new("scene_file.new"), cx)
            .off_because(off)
            .on_click(move |_, window, cx| manage::new(&project, window, cx))
    }

    fn content(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let panel = v_flex().size_full().min_h_0();
        let Some(found) = &self.found else {
            return panel.track_focus(&self.focus).child(
                h_flex()
                    .id("scenes-loading")
                    .test_support()
                    .flex_row_dir(cx)
                    .gap_2()
                    .p_3()
                    .child(Spinner::new().small())
                    .child(muted("what", Text::new("scenes.loading"), cx)),
            );
        };
        let incomplete = found.missing.map(|missing| {
            let again = matches!(missing, Missing::TookTooLong { .. }).then(|| {
                let again = button("look-again", Text::new("opening.look_again"))
                    .loading(self.waits)
                    .on_click(cx.listener(|this, _, window, cx| {
                        if let Some(look) = &this.look {
                            look.at_once();
                            this.waits = true;
                            this.news = Some(Text::new("scenes.looks"));
                            // This button goes, and the person goes on with the list.
                            this.focus_handle(cx).focus(window, cx);
                            cx.notify();
                        }
                    }));
                at_start(again, cx)
            });
            h_flex()
                .id("scenes-incomplete")
                .test_support()
                .flex_row_dir(cx)
                .flex_shrink_0()
                .items_start()
                .gap_2()
                .p_3()
                .child(mark(IconName::TriangleAlert).text_color(cx.theme().warning))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_2()
                        .child(text("what", about(Some(missing))))
                        .children(again),
                )
        });
        let news = self.news.map_or_default(SharedString::from);
        let panel = panel.child(spoken("scenes-news", news));
        if !self.has_list(cx) {
            // While something can be missing, nobody knows that there is none.
            let is_known = incomplete.is_none();
            let nothing = v_flex()
                .id("no-scenes")
                .test_support()
                .size_full()
                .overflow_y_scroll()
                .items_center()
                .text_center()
                .gap_2()
                .p_4()
                .child(text("title", Text::new("scenes.none.title")).font_semibold())
                .child(muted("what", Text::new("scenes.none.text"), cx))
                .child(div().pt_2().child(self.new_scene(cx)));
            return panel
                .track_focus(&self.focus)
                .children(incomplete)
                .children(is_known.then_some(nothing));
        }
        // The search field of the list has no edge of its own, and the arrow keys choose a row from there. So the
        // ring goes around both.
        let has_focus = self.list.focus_handle(cx).is_focused(window);
        let list = List::new(&self.list)
            .search_placeholder(Text::new("scenes.search"))
            .size_full();
        let list = div()
            .id("scenes")
            .test_support()
            .size_full()
            .rounded(cx.theme().radius)
            .when(has_focus, |this| this.focus_ring_style(window, cx))
            .child(list)
            .context_menu({
                let this = cx.weak_entity();
                move |menu, _, cx| match this.upgrade() {
                    Some(this) => this.read(cx).menu(menu, cx),
                    None => menu,
                }
            });
        self.handle(panel, cx)
            .key_context(KEY_CONTEXT)
            .children(incomplete)
            .child(div().flex_1().min_h_0().p_1().child(list))
    }
}

/// Says what a look found out about the scenes.
const fn about(missing: Option<Missing>) -> Text {
    match missing {
        None => Text::new("scenes.complete"),
        Some(Missing::TookTooLong { .. }) => Text::new("scenes.too_long"),
        Some(Missing::TooMuch) => Text::new("scenes.too_much"),
        Some(Missing::NotRead) => Text::new("scenes.incomplete"),
    }
}

/// One scene in the list.
#[derive(Clone, Debug, Eq, PartialEq)]
struct Row {
    scene: PathInProject,
    /// What only the app has of it.
    work: Option<Work>,
    /// Whether the game starts with it.
    is_first: bool,
    is_open: bool,
}

impl Row {
    /// Whether its file can get another name, a copy or a place in the trash. One with work from an earlier time has to
    /// open first, and one without a file has to be saved.
    const fn has_a_whole_file(&self) -> bool {
        match self.work {
            None => true,
            Some(Work::NotSaved) => self.is_open,
            Some(Work::NotOnDisk | Work::PerhapsOfAnother) => false,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Work {
    /// The file has older contents.
    NotSaved,
    NotOnDisk,
    /// It was kept, and its disk does not tell for which project.
    PerhapsOfAnother,
}

impl Work {
    const fn words(self) -> Text {
        match self {
            Self::NotSaved => Text::new("scenes.not_saved"),
            Self::NotOnDisk => Text::new("scenes.gone"),
            Self::PerhapsOfAnother => Text::new("scenes.perhaps_of_another"),
        }
    }
}

/// The second line of a row.
fn line(id: &'static str, words: SharedString, cx: &App) -> AnyElement {
    muted(id, words, cx)
        .text_small()
        .truncate()
        .into_any_element()
}

/// A name that a person types.
struct Renaming {
    scene: PathInProject,
    input: Entity<InputState>,
    panel: WeakEntity<SceneList>,
    _hears: Subscription,
}

impl Renaming {
    /// Returns the scene with the typed name, or what is wrong with that.
    fn name(&self, all: &[Row], cx: &App) -> Result<PathInProject, Problem> {
        let typed = self.input.read(cx).value();
        let others = all.iter().map(|row| &row.scene);
        let others: Vec<_> = others.filter(|it| **it != self.scene).cloned().collect();
        manage::name::scene(manage::name::folder(&self.scene), &typed, &others)
    }

    /// Makes the field. The keys of the list do nothing in it.
    fn field(&self, all: &[Row], cx: &App) -> AnyElement {
        let panel = self.panel.clone();
        let problem = self.name(all, cx).err().map(|problem| {
            // It lies over the rows below, so none of them moves.
            let why = LiveRegion::new("problem", problem.words()).assertive();
            let why = div()
                .id("rename-problem")
                .test_support()
                .occlude()
                .mt_1()
                .max_w(rems(18.))
                .p_2()
                .popover_style(cx)
                .text_small()
                .text_color(cx.theme().danger)
                .child(why);
            // An anchored part alone begins at the top of the field and hides it.
            div().child(deferred(anchored().snap_to_window().child(why)).with_priority(1))
        });
        v_flex()
            .id("rename")
            .test_support()
            .flex_1()
            .min_w_0()
            .on_click(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_action(move |_: &Cancel, window, cx| {
                // Fails when the panel is gone.
                drop(panel.update(cx, |panel, cx| panel.stop_renaming(true, window, cx)));
            })
            .on_action(|_: &SelectUp, _, _| {})
            .on_action(|_: &SelectDown, _, _| {})
            .on_action(|_: &Confirm, _, _| {})
            .child(
                Input::new(&self.input)
                    .xsmall()
                    .aria_label(Text::new("scene_file.name")),
            )
            .children(problem)
            .into_any_element()
    }
}

/// The rows that the search leaves.
#[derive(Default)]
struct Rows {
    all: Vec<Row>,
    shown: Vec<Row>,
    query: String,
    selected: Option<IndexPath>,
    renaming: Option<Renaming>,
}

impl Rows {
    fn take(&mut self, all: Vec<Row>) {
        self.all = all;
        self.filter();
    }

    fn filter(&mut self) {
        let fits = |row: &&Row| row.scene.as_str().to_lowercase().contains(&self.query);
        self.shown = self.all.iter().filter(fits).cloned().collect();
    }

    fn chosen(&self) -> Option<&PathInProject> {
        Some(&self.row()?.scene)
    }

    fn row(&self) -> Option<&Row> {
        self.shown.get(self.selected?.row)
    }

    fn place_of(&self, scene: &PathInProject) -> Option<IndexPath> {
        let place = self.shown.iter().position(|row| row.scene == *scene)?;
        Some(IndexPath::new(place))
    }

    /// Returns the folder of a scene inside the assets, when it is in one.
    fn folder(scene: &PathInProject) -> Option<SharedString> {
        let inside = scene.as_str().strip_prefix(scenes::ASSETS)?;
        let (folder, _) = inside.strip_prefix('/')?.rsplit_once('/')?;
        Some(Foreign::<String>::from(folder).to_string().into())
    }
}

impl ListDelegate for Rows {
    type Item = ListItem;

    fn perform_search(
        &mut self,
        query: &str,
        _: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Task<()> {
        self.query = query.to_lowercase();
        self.filter();
        cx.notify();
        Task::ready(())
    }

    fn items_count(&self, _: usize, _: &App) -> usize {
        self.shown.len()
    }

    fn variable_item_height(&self, _: &App) -> bool {
        true
    }

    fn item_accessibility_label(&self, index: IndexPath, _: &App) -> Option<SharedString> {
        let Row {
            scene,
            work,
            is_first,
            ..
        } = self.shown.get(index.row)?;
        let folder = Self::folder(scene).map(|folder| folder.to_string());
        let first = is_first.then(|| SharedString::from(Text::new("scenes.first")).to_string());
        let work = work.map(|work| SharedString::from(work.words()).to_string());
        let parts = [Some(name(scene)), folder, first, work]
            .into_iter()
            .flatten();
        Some(parts.collect::<Vec<_>>().join(", ").into())
    }

    fn render_item(
        &mut self,
        index: IndexPath,
        _: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Option<ListItem> {
        let Row {
            scene,
            work,
            is_first,
            ..
        } = self.shown.get(index.row)?;
        let renaming = self.renaming.as_ref().filter(|it| it.scene == *scene);
        // What a person has to know stands in the place of the folder.
        let more = match work {
            Some(work @ (Work::NotOnDisk | Work::PerhapsOfAnother)) => Some(
                h_flex()
                    .flex_row_dir(cx)
                    .gap_1()
                    .text_small()
                    .text_color(cx.theme().warning)
                    .child(Icon::new(IconName::TriangleAlert).xsmall().flex_shrink_0())
                    .child(text("work", work.words()))
                    .into_any_element(),
            ),
            _ if *is_first => Some(line("first", Text::new("scenes.first").into(), cx)),
            Some(work) => Some(line("work", work.words().into(), cx)),
            None => Self::folder(scene).map(|folder| line("folder", folder, cx)),
        };
        let dot = (*work == Some(Work::NotSaved)).then(|| {
            div()
                .flex_shrink_0()
                .self_center()
                .size_2()
                .rounded_full()
                .bg(cx.theme().foreground)
        });
        let words = match renaming {
            Some(renaming) => renaming.field(&self.all, cx),
            None => v_flex()
                .flex_1()
                .min_w_0()
                .text_normal()
                .child(text("name", name(scene)).truncate())
                .children(more)
                .into_any_element(),
        };
        Some(
            ListItem::new(SharedString::from(scene.as_str().to_owned()))
                .edge_of_choice(self.selected == Some(index), cx)
                .child(
                    h_flex()
                        .flex_row_dir(cx)
                        .w_full()
                        .items_start()
                        .gap_2()
                        .child(
                            Icon::new(IconName::Mountain)
                                .small()
                                .mt(rems(0.125))
                                .flex_shrink_0(),
                        )
                        .child(words)
                        .children(dot),
                ),
        )
    }

    fn render_empty(
        &mut self,
        _: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> impl IntoElement {
        div()
            .p_3()
            .child(Label::new(Text::new("scenes.no_match")).text_color(cx.theme().muted_foreground))
    }

    fn set_selected_index(
        &mut self,
        index: Option<IndexPath>,
        _: &mut Window,
        _: &mut Context<ListState<Self>>,
    ) {
        self.selected = index;
    }

    /// A right click chooses the row too, so that the menu is about what a person sees as chosen.
    fn set_right_clicked_index(
        &mut self,
        index: Option<IndexPath>,
        window: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) {
        if index.is_some() {
            cx.defer_in(window, move |list, window, cx| {
                list.set_selected_index(index, window, cx);
            });
        }
    }

    fn confirm(&mut self, _: bool, window: &mut Window, cx: &mut Context<ListState<Self>>) {
        if let Some(scene) = self.chosen() {
            window.dispatch_action(Box::new(open(scene)), cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::{Duration, Instant};

    use gpui_kit::{AppContext, SharedString, TestAppContext, VisualTestContext};
    use wrensmith_project::ProjectRoot;
    use wrensmith_project::look::{self, look_while};

    use super::{Found, Missing, SceneList};
    use crate::language::Text;
    use crate::messages::tests::{click, has, live_words, nodes};
    use crate::process::tests::start_app;
    use crate::project::{Found as Opened, Project};
    use crate::tasks::EVERY;

    #[gpui_kit::test]
    fn a_look_that_went_well_takes_the_message_away(cx: &mut TestAppContext) {
        let around = tempfile::tempdir().unwrap();
        start_app(around.path(), cx);
        let root = ProjectRoot::open(around.path()).unwrap();
        let project = cx.update(|cx| cx.new(|cx| Project::new(root, cx)));
        let window = cx.add_window(|window, cx| SceneList::new(project, window, cx));
        let all = [
            Text::new("scenes.too_long"),
            Text::new("scenes.too_much"),
            Text::new("scenes.incomplete"),
        ];
        for (missing, says) in [
            (Some(Missing::TookTooLong { looks: 1 }), Some(0)),
            (Some(Missing::TooMuch), Some(1)),
            (Some(Missing::NotRead), Some(2)),
            (None, None),
        ] {
            let found = Found {
                scenes: Vec::new(),
                first: None,
                missing,
            };
            window
                .update(cx, |list, window, cx| {
                    // Only what the test says arrives.
                    list.listens = None;
                    list.take(found, window, cx);
                })
                .unwrap();
            cx.run_until_parked();
            let words = format!("{:?}", nodes(window.into(), cx));
            for (place, message) in all.into_iter().enumerate() {
                let message = SharedString::from(message);
                let is_there = words.contains(message.as_ref());
                assert_eq!(is_there, says == Some(place), "{message}: {words}");
            }
            let says_none = has("no-scenes", window.into(), cx);
            assert_eq!(says_none, says.is_none(), "one can be there");
            // Only more time can change what was found.
            assert_eq!(has("look-again", window.into(), cx), says == Some(0));
        }
    }

    /// The person hears how the look went that they asked for, also when it took too long once more.
    #[gpui_kit::test]
    fn look_again_looks_and_says_how_it_went(cx: &mut TestAppContext) {
        let around = tempfile::tempdir().unwrap();
        start_app(around.path(), cx);
        cx.executor().allow_parking();
        let folder = around.path().join("game");
        fs::create_dir_all(folder.join("assets")).unwrap();
        fs::create_dir_all(folder.join("src")).unwrap();
        for (file, text) in [
            (
                "Cargo.toml",
                "[package]\nname = \"herd\"\n[dependencies]\nbevy = \"0.20\"\n",
            ),
            ("src/main.rs", ""),
            ("assets/a.bsn", ""),
        ] {
            fs::write(folder.join(file), text).unwrap();
        }
        let look = look_while(&folder, Duration::MAX, &|| true)
            .unwrap()
            .unwrap();
        let look::Found::Game(game) = look.found else {
            panic!("{:?}", look.found);
        };
        let opened = Opened {
            root: look.root.clone(),
            game: *game,
            agreed: None,
        };
        let project = cx.update(|cx| cx.new(|cx| Project::new(look.root, cx)));
        project.update(cx, |project, cx| project.take(opened, cx));
        let list = cx.add_window(|window, cx| SceneList::new(project, window, cx));
        let window = list.into();
        let wait = |is_so: fn(&SceneList) -> bool, cx: &mut TestAppContext| {
            let begun = Instant::now();
            while !list.update(cx, |list, _, _| is_so(list)).unwrap() {
                assert!(begun.elapsed() < Duration::from_secs(20), "it never ends");
                std::thread::sleep(Duration::from_millis(10));
                cx.run_until_parked();
            }
            cx.run_until_parked();
        };
        let begin = |first, cx: &mut TestAppContext| {
            list.update(cx, |list, window, cx| {
                list.found = None;
                list.patience.first = first;
                list.begin(window, cx);
            })
            .unwrap();
            wait(|list| list.found.is_some(), cx);
        };
        begin(Duration::ZERO, cx);
        let too_long = SharedString::from(Text::new("scenes.too_long"));
        assert!(!live_words(window, cx).contains(&too_long.to_string()));
        click("look-again", window, cx);
        wait(|list| !list.waits, cx);
        assert!(live_words(window, cx).contains(&too_long.to_string()));
        assert!(has("look-again", window, cx));
        // Nobody presses anything for this look.
        begin(Duration::from_secs(60), cx);
        assert!(!has("scenes-incomplete", window, cx));
        let complete = SharedString::from(Text::new("scenes.complete"));
        assert!(live_words(window, cx).contains(&complete.to_string()));
    }

    #[gpui_kit::test]
    fn no_timer_runs_while_the_window_is_not_in_front(cx: &mut TestAppContext) {
        let around = tempfile::tempdir().unwrap();
        start_app(around.path(), cx);
        let folder = around.path().join("game");
        fs::create_dir_all(&folder).unwrap();
        let root = ProjectRoot::open(&folder).unwrap();
        let project = cx.update(|cx| cx.new(|cx| Project::new(root, cx)));
        let window = cx.add_window(|window, cx| SceneList::new(project, window, cx));
        for _ in 0..2 {
            window
                .update(cx, |_, window, _| window.activate_window())
                .unwrap();
            cx.run_until_parked();
            cx.executor().advance_clock(EVERY);
            let runs = |cx: &mut TestAppContext| {
                cx.run_until_parked();
                window
                    .update(cx, |list, _, _| list.repeats.is_some())
                    .unwrap()
            };
            assert!(runs(cx));
            VisualTestContext::from_window(window.into(), cx).deactivate_window();
            assert!(!runs(cx));
        }
    }
}
