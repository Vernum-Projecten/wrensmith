// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;
use std::path::PathBuf;

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::label::Label;
use gpui_kit::component::list::{List, ListDelegate, ListItem, ListState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme, Icon, IndexPath, Sizable, ThemeStyled, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Subscription, Task,
    Window, div, rems,
};
use wrensmith_link::message::{PathInProject, SceneFile};
use wrensmith_project::{Foreign, scenes};

use super::look::{self, Found, Missing, Patience};
use super::{SCENE, name};
use crate::language::Text;
use crate::panels::documents::{self, Open};
use crate::pieces::{at_start, button, mark, muted, spoken, text};
use crate::project::Project;
use crate::tasks::{EVERY, Look};
use crate::theme::TextSizes;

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
    _changes: [Subscription; 3],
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
            }
        }
        let rows = all.into_iter();
        let all: Vec<_> = rows.map(|(scene, work)| Row { scene, work }).collect();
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
        let panel = v_flex().size_full().min_h_0().bg(cx.theme().sidebar);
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
                .gap_1()
                .p_3()
                .child(text("title", Text::new("scenes.none.title")))
                .child(muted("what", Text::new("scenes.none.text"), cx));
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
            .child(list);
        panel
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

/// The rows that the search leaves.
#[derive(Default)]
struct Rows {
    all: Vec<Row>,
    shown: Vec<Row>,
    query: String,
    selected: Option<IndexPath>,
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
        Some(&self.shown.get(self.selected?.row)?.scene)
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
        let Row { scene, work } = self.shown.get(index.row)?;
        let folder = Self::folder(scene).map(|folder| folder.to_string());
        let work = work.map(|work| SharedString::from(work.words()).to_string());
        let parts = [Some(name(scene)), folder, work].into_iter().flatten();
        Some(parts.collect::<Vec<_>>().join(", ").into())
    }

    fn render_item(
        &mut self,
        index: IndexPath,
        _: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Option<ListItem> {
        let Row { scene, work } = self.shown.get(index.row)?;
        let work = work.map(|work| {
            h_flex()
                .flex_row_dir(cx)
                .gap_1()
                .child(Icon::new(IconName::TriangleAlert).xsmall().flex_shrink_0())
                .child(text("work", work.words()).text_small())
        });
        let folder = Self::folder(scene).map(|folder| muted("folder", folder, cx));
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
                            Icon::new(IconName::Clapperboard)
                                .small()
                                .mt(rems(0.125))
                                .flex_shrink_0(),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .text_normal()
                                .child(text("name", name(scene)))
                                .children(folder)
                                .children(work),
                        ),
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

    fn confirm(&mut self, _: bool, window: &mut Window, cx: &mut Context<ListState<Self>>) {
        if let Some(scene) = self.chosen() {
            let tab = documents::name(SCENE, scene.as_str());
            window.dispatch_action(Box::new(Open { tab }), cx);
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
