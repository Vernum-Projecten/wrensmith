// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The panel with the files of the game: its models, pictures, sounds and scenes.
//!
//! - `look`: reads the folder in the background, after the person trusted the project
//! - `stock`: the folders and files in the order in which a person sees them
//! - `folders`: the tree
//! - `files`: the pictures or the list, and their keys
//! - `draw`: one file in each of the looks
//! - `bar`: where the person is, the search, and what shows in which order
//! - `states`: what stands there when no file does
//! - `used`: in how many scenes the chosen file is
//! - `kept`: how the person left the panel, for the next start

mod bar;
pub(crate) mod commands;
mod draw;
mod files;
mod folders;
mod kept;
mod look;
mod states;
mod stock;
mod used;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use gpui_kit::assets::IconName;
use gpui_kit::base::{ElementExt, LogicalStyledExt};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::tree::{TreeEvent, TreeState};
use gpui_kit::component::{ActiveTheme, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    MouseButton, NavigationDirection, ParentElement, Pixels, Render, SharedString, Size, Styled,
    Subscription, Task, UniformListScrollHandle, Window, div,
};
use wrensmith_link::message::PathInProject;
use wrensmith_project::scenes::{ASSETS, AssetsLook, AssetsView};

use crate::language::Text;
use crate::panels::documents::Open;
use crate::panels::{self, PanelKind, Side};
use crate::pieces::spoken;
use crate::project::Project;
use crate::scenes;
use crate::scenes::add::about;
use crate::scenes::open::FilesChanged;
use crate::tasks::{EVERY, Look};
use crate::theme::scaled;
use commands::{GoBack, GoForward, GoUp, KEY_CONTEXT};
use kept::Unsaved;
use look::is_cut_off;
use stock::{Item, Stock, TOP, Wish};

/// How many folders the way back has at most.
const LONGEST_WAY: usize = 100;

/// With less room than this, in pixels at a text size of 100%, the panel is only a list, and its tools stand beside
/// its title.
const WIDE: f32 = 560.;
const HIGH: f32 = 130.;

/// After so many looks the days in the list are written again, which is a minute.
const LOOKS_IN_A_MINUTE: u32 = 30;

pub(crate) fn add_panels(cx: &mut App) {
    let title = Text::new("panel.assets");
    panels::add(
        PanelKind::of_project("assets", title, Side::Bottom, 10, AssetsPanel::new)
            .icon(IconName::Folder)
            .with_tools(bar::beside_the_title),
        cx,
    );
}

struct AssetsPanel {
    project: Entity<Project>,
    /// The game that the files are of, once the person trusts it.
    game: Option<PathBuf>,
    stock: Option<Arc<Stock>>,
    view: AssetsView,
    /// The folders that were shown before, the last one at the end.
    behind: Vec<SharedString>,
    ahead: Vec<SharedString>,
    wish: Wish,
    search: Entity<InputState>,
    /// What the folder or the search shows now.
    shown: Vec<Item>,
    /// What can help when nothing is found.
    helps: states::Helps,
    /// The key of what is chosen there, and its place.
    chosen: Option<(SharedString, usize)>,
    tree: Entity<TreeState>,
    /// What the rows of the tree were made from.
    rows: Option<folders::Rows>,
    scroll: UniformListScrollHandle,
    /// Has the focus while the keys go through the files.
    on_files: FocusHandle,
    /// The frame around the panel takes this one, and the files get the focus from it.
    focus: FocusHandle,
    /// How large the whole panel is, and how wide the part with the files.
    size: Size<Pixels>,
    /// Whether the list was made for a small panel. The text can grow while the panel keeps its size.
    is_for_small: bool,
    width_of_files: Pixels,
    look: Option<Look>,
    /// How often a person asked for a look with the button, which the looks know too.
    asked: Arc<AtomicU64>,
    /// The person waits for the look that answers the last of these wishes.
    waits: bool,
    /// What a screen reader hears.
    news: SharedString,
    unsaved: Unsaved,
    used: used::Used,
    /// A small panel has its search field only while somebody asks for it.
    has_field: bool,
    listens: Option<Task<()>>,
    /// Asks for a look again and again, while the window is in front.
    repeats: Option<Task<()>>,
    _changes: [Subscription; 7],
}

impl AssetsPanel {
    fn new(project: Entity<Project>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let scenes = project.read(cx).engine().read(cx).scenes().clone();
        let tree = cx.new(|cx| TreeState::new(cx));
        let search = cx.new(|cx| InputState::new(window, cx).clean_on_escape());
        let focus = cx.focus_handle();
        let mut this = Self {
            _changes: [
                cx.on_focus(&focus, window, |this, window, cx| {
                    if this.stock.is_some() {
                        this.on_files.focus(window, cx);
                    }
                }),
                cx.observe_in(&project, window, |this, _, window, cx| {
                    this.follow_the_project(window, cx);
                }),
                cx.subscribe(&scenes, |this, _, _: &FilesChanged, _| this.look_at_once()),
                // The person comes back from another program, which can have made a file.
                cx.observe_window_activation(window, |this, window, cx| {
                    if window.is_window_active() {
                        this.look_at_once();
                    }
                    this.look_while_in_front(window, cx);
                }),
                cx.subscribe_in(
                    &search,
                    window,
                    |this, search, event, window, cx| match event {
                        InputEvent::Change => {
                            this.wish.words = search.read(cx).value().to_string();
                            this.chosen = None;
                            this.fill(cx);
                            this.scroll_to_the_start();
                            this.say_how_many();
                        }
                        InputEvent::PressEnter { .. } => this.go_to_the_files(window, cx),
                        InputEvent::Blur => {
                            this.has_field = false;
                            cx.notify();
                        }
                        InputEvent::Focus => {}
                    },
                ),
                cx.subscribe(&tree, |this, _, event, cx| {
                    let changed = match event {
                        TreeEvent::Expanded(id) => this.view.open.insert(id.to_string()),
                        TreeEvent::Collapsed(id) => this.view.open.remove(id.as_ref()),
                    };
                    if changed {
                        this.keep(cx);
                    }
                }),
                cx.observe_in(&tree, window, |this, _, window, cx| {
                    this.hear_of_the_tree(window, cx);
                }),
            ],
            project,
            game: None,
            stock: None,
            view: kept::at_first(),
            behind: Vec::new(),
            ahead: Vec::new(),
            wish: Wish::default(),
            search,
            shown: Vec::new(),
            helps: states::Helps::default(),
            chosen: None,
            tree,
            rows: None,
            scroll: UniformListScrollHandle::new(),
            on_files: cx.focus_handle().tab_stop(true),
            focus,
            size: Size::default(),
            is_for_small: false,
            width_of_files: Pixels::ZERO,
            look: None,
            asked: Arc::default(),
            waits: false,
            news: SharedString::default(),
            unsaved: Unsaved::new(),
            used: used::Used::default(),
            has_field: false,
            listens: None,
            repeats: None,
        };
        this.follow_the_project(window, cx);
        this.look_while_in_front(window, cx);
        this
    }

    /// Looks at the files of the game while the person trusts it. Before that nobody reads the folder.
    fn follow_the_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let project = self.project.read(cx);
        let game = project.trusted().and_then(|_| project.game_folder());
        if self.game == game {
            return;
        }
        self.game.clone_from(&game);
        (self.look, self.listens, self.stock) = (None, None, None);
        (self.chosen, self.waits) = (None, false);
        self.behind.clear();
        self.ahead.clear();
        self.fill(cx);
        let Some(game) = game else {
            return;
        };
        let left = kept::read(game.clone(), cx);
        self.listens = Some(cx.spawn_in(window, async move |this, cx| {
            let left = left.await;
            let found = this.update(cx, |this, cx| {
                this.view = left.unwrap_or_else(kept::at_first);
                let (look, found) = look::begin(game, Arc::clone(&this.asked), cx);
                this.look = Some(look);
                found
            });
            // Fails when the panel is gone.
            let Ok(found) = found else {
                return;
            };
            while let Ok(stock) = found.recv().await {
                let taken = this.update_in(cx, |this, window, cx| this.take(stock, window, cx));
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
                for looks in (1..=LOOKS_IN_A_MINUTE).cycle() {
                    cx.background_executor().timer(EVERY).await;
                    let asked = this.update(cx, |this, cx| {
                        if looks == LOOKS_IN_A_MINUTE && this.is_list(cx) {
                            cx.notify();
                        }
                        if let Some(look) = &this.look {
                            look.again();
                        }
                    });
                    if asked.is_err() {
                        return;
                    }
                }
            })
        });
    }

    fn look_at_once(&self) {
        if let Some(look) = &self.look {
            look.at_once();
        }
    }

    fn take(&mut self, stock: Arc<Stock>, window: &mut Window, cx: &mut Context<Self>) {
        if self.waits && stock.answers == self.asked.load(Ordering::Relaxed) {
            self.waits = false;
            self.news = about(stock.missing).into();
        }
        let before = self.stock.as_ref();
        let was_there = before.is_some_and(|it| it.folder(&self.view.folder).is_some());
        // A folder that no look saw yet can be missing only because this one did not come to it.
        // A moment in which nobody can read the folder `assets` itself says nothing about those in it.
        let is_closed = stock.folder(TOP).is_some_and(|top| top.is_closed);
        if !is_closed && (was_there || !is_cut_off(&stock)) {
            self.view.folder = stock.nearest(&self.view.folder).to_string();
        }
        self.stock = Some(stock);
        self.used.can_be_old();
        self.name_the_search(window, cx);
        self.fill(cx);
        self.fill_the_tree(cx);
    }

    /// Makes the list new. What was chosen stays so while it is there.
    fn fill(&mut self, cx: &mut Context<Self>) {
        let stock = self.stock.as_ref();
        let at = self.view.folder.as_str();
        self.shown = stock.map_or_default(|stock| stock.shown(at, &self.wish));
        let needs_help = self.shown.is_empty() && self.wish.is_search();
        self.helps = stock
            .filter(|_| needs_help)
            .map_or_default(|stock| states::Helps::with(stock, at, &self.wish));
        self.is_for_small = self.is_small(cx);
        // While there are words, the search field stands over the files and ends the search.
        if self.is_for_small && at != TOP && self.wish.words.trim().is_empty() {
            self.shown.insert(0, Item::Up);
        }
        if let Some((path, _)) = self.chosen.take() {
            self.chosen = self.place_of(&path).map(|place| (path, place));
        }
        self.look_where_it_is_used(cx);
        cx.notify();
    }

    fn place_of(&self, key: &str) -> Option<usize> {
        let stock = self.stock.as_ref()?;
        let mut all = self.shown.iter();
        all.position(|item| stock.key(item) == key)
    }

    /// Returns how many folders and files show, without the way up.
    fn how_many(&self) -> usize {
        let all = self.shown.iter();
        all.filter(|item| !matches!(item, Item::Up)).count()
    }

    /// Returns what is chosen among the files.
    fn chosen_item(&self) -> Option<&Item> {
        self.shown.get(self.chosen.as_ref()?.1)
    }

    fn keep(&self, cx: &mut App) {
        if let Some(game) = self.game.clone() {
            self.unsaved.save(game, self.view.clone(), cx);
        }
    }

    /// Shows a folder, and remembers the one before it.
    fn go(&mut self, folder: &str, window: &mut Window, cx: &mut Context<Self>) {
        if folder != self.view.folder {
            self.behind.push(self.view.folder.clone().into());
            let too_many = self.behind.len().saturating_sub(LONGEST_WAY);
            self.behind.drain(..too_many);
            self.ahead.clear();
        }
        self.show(folder, window, cx);
    }

    fn show(&mut self, folder: &str, window: &mut Window, cx: &mut Context<Self>) {
        let before = std::mem::replace(&mut self.view.folder, folder.to_owned());
        let around = std::iter::successors(stock::around(folder), |path| stock::around(path));
        self.view.open.extend(around.map(ToOwned::to_owned));
        self.end_the_search(window, cx);
        self.name_the_search(window, cx);
        // Whoever goes up sees where they were.
        let came_from = stock::around(&before) == Some(folder);
        self.chosen = came_from.then(|| (before.into(), 0));
        self.fill(cx);
        self.fill_the_tree(cx);
        match &self.chosen {
            Some((_, place)) => self.scroll_to(*place, cx),
            None => self.scroll_to_the_start(),
        }
        self.keep(cx);
    }

    fn name_the_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        let asks = self.asks();
        self.search
            .update(cx, |search, cx| search.set_placeholder(asks, window, cx));
    }

    fn end_the_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.wish.words.clear();
        self.search
            .update(cx, |search, cx| search.set_value("", window, cx));
    }

    fn go_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(around) = stock::around(&self.view.folder).map(ToOwned::to_owned) {
            self.go(&around, window, cx);
        }
    }

    fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(folder) = self.pop(|this| &mut this.behind) {
            self.ahead.push(self.view.folder.clone().into());
            self.show(&folder, window, cx);
        }
    }

    fn go_forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(folder) = self.pop(|this| &mut this.ahead) {
            self.behind.push(self.view.folder.clone().into());
            self.show(&folder, window, cx);
        }
    }

    /// Takes the last folder of a way that is still there and not in front already.
    fn pop(&mut self, way: fn(&mut Self) -> &mut Vec<SharedString>) -> Option<SharedString> {
        loop {
            let folder = way(self).pop()?;
            let stock = self.stock.as_ref()?;
            if stock.folder(&folder).is_some() && folder != self.view.folder {
                return Some(folder);
            }
        }
    }

    /// Opens a folder here and a scene in its tab. Nothing else has a tab yet.
    fn open(&mut self, item: &Item, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(open) = self.tab_of(item) {
            window.dispatch_action(Box::new(open), cx);
            return;
        }
        match item {
            Item::Up => self.go_up(window, cx),
            Item::Folder(path) => self.go(path, window, cx),
            Item::File(_) => return,
        }
        self.on_files.focus(window, cx);
    }

    /// Returns what opens the tab of a scene.
    fn tab_of(&self, item: &Item) -> Option<Open> {
        let Item::File(place) = item else {
            return None;
        };
        let file = self.stock.as_ref()?.file(*place)?;
        let is_scene = file.kind == wrensmith_project::assets::AssetKind::Scene;
        let path = is_scene.then(|| format!("{ASSETS}/{}", file.path))?;
        // The engine cannot be asked for some names.
        let scene = PathInProject::try_from(path).ok()?;
        Some(Open {
            tab: scenes::tab(&scene),
        })
    }

    /// Tells a screen reader what a search found.
    fn say_how_many(&mut self) {
        self.news = if self.wish.is_search() {
            let count = u64::try_from(self.how_many()).unwrap_or(u64::MAX);
            Text::new("assets.found").count(count, &[])
        } else {
            SharedString::default()
        };
    }

    fn is_small(&self, cx: &App) -> bool {
        let size = self.size;
        // Before the first picture nobody knows it.
        size != Size::default() && (size.width < scaled(WIDE, cx) || size.height < scaled(HIGH, cx))
    }

    /// Returns how the files look now. A small panel has room only for the list.
    fn looks_now(&self, cx: &App) -> AssetsLook {
        if self.is_small(cx) {
            AssetsLook::List
        } else {
            self.view.look
        }
    }

    fn is_list(&self, cx: &App) -> bool {
        self.looks_now(cx) == AssetsLook::List
    }

    /// Takes over how large the panel is.
    fn resize(&mut self, size: Size<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.size = size;
        if self.is_small(cx) != self.is_for_small {
            self.fill(cx);
            // What is beside the title belongs to the frame.
            window.refresh();
        }
        cx.notify();
    }
}

impl Focusable for AssetsPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for AssetsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let own = cx.weak_entity();
        let panel = v_flex()
            .relative()
            .size_full()
            .min_h_0()
            .bg(cx.theme().sidebar)
            .key_context(KEY_CONTEXT)
            .on_prepaint(move |bounds, window, cx| {
                // Fails when the panel is gone.
                let is_new = own.read_with(cx, |this, cx| {
                    this.size != bounds.size || this.is_small(cx) != this.is_for_small
                });
                if is_new.unwrap_or(false) {
                    let own = own.clone();
                    window.defer(cx, move |window, cx| {
                        drop(own.update(cx, |this, cx| this.resize(bounds.size, window, cx)));
                    });
                }
            });
        let Some(stock) = self.stock.clone() else {
            return panel.child(self.without_files(cx));
        };
        let is_small = self.is_small(cx);
        let has_bar = !is_small || self.has_field || self.wish.is_search();
        let line = div().w_px().h_full().flex_shrink_0().bg(cx.theme().border);
        let tree = (!is_small).then(|| self.folders(cx));
        let content = h_flex()
            .flex_row_dir(cx)
            .items_stretch()
            .flex_1()
            .min_h_0()
            .when_some(tree, |it, tree| it.child(tree).child(line))
            .child(self.files(&stock, window, cx));
        self.handle(panel, cx)
            .children(has_bar.then(|| self.bar(is_small, cx)))
            .child(content)
            .children(self.what_is_missing(&stock, cx))
            .children((!is_small).then(|| self.line(cx)))
            .child(spoken("assets-news", self.news.clone()))
    }
}

impl AssetsPanel {
    /// Lets the panel hear its commands, as far as there is a way.
    fn handle<E: InteractiveElement + FluentBuilder>(&self, panel: E, cx: &Context<Self>) -> E {
        panel
            .when(!self.behind.is_empty(), |panel| {
                panel.on_action(cx.listener(|this, _: &GoBack, window, cx| {
                    this.go_back(window, cx);
                }))
            })
            .when(!self.ahead.is_empty(), |panel| {
                panel.on_action(cx.listener(|this, _: &GoForward, window, cx| {
                    this.go_forward(window, cx);
                }))
            })
            .when(self.view.folder != TOP, |panel| {
                panel.on_action(cx.listener(|this, _: &GoUp, window, cx| this.go_up(window, cx)))
            })
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.go_back(window, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.go_forward(window, cx);
                }),
            )
    }
}
