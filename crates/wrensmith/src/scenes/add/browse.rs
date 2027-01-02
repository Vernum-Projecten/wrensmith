// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The window "Add something": groups with pictures, which become one list while somebody types.

use std::rc::Rc;

use gpui_kit::component::WindowExt;
use gpui_kit::component::command::CommandState;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::{Icon, IndexPath, Side};
use gpui_kit::{
    App, AppContext, Context, DismissEvent, Entity, FocusHandle, Focusable, ParentElement,
    ScrollStrategy, SharedString, Styled, Subscription, UniformListScrollHandle, WeakEntity,
    Window,
};

use super::Chosen;
use super::files::Shelf;
use super::pictures::Pictures;
use super::things::{Group, Thing};
use crate::engine::Engine;
use crate::language::Text;
use crate::layouts::give_back;
use crate::palette::{self, search};
use crate::theme::scaled;

/// How many pictures stand beside each other.
pub(super) const COLUMNS: usize = 4;

/// How many pictures a page key moves, which is three rows.
const PAGE: usize = 3 * COLUMNS;

/// How wide the window is, where it has the room.
pub(super) const WIDTH: f32 = 690.;

/// What happens with the chosen thing, after the window closed.
pub(super) type Then = Rc<dyn Fn(Chosen, &mut Window, &mut App)>;

/// What the window has, and for which place.
pub(super) struct Offer {
    /// It makes the pictures of the models.
    pub(super) engine: WeakEntity<Engine>,
    pub(super) files: Entity<Shelf>,
    pub(super) lately: Vec<Chosen>,
    /// Nearly everything here is for a scene with depth, so a flat one gets only the empty thing.
    pub(super) is_flat: bool,
    /// The thing comes where the person clicked, and otherwise where they look.
    pub(super) is_here: bool,
}

/// Something that the search finds.
struct Entry {
    group: Group,
    chosen: Chosen,
    words: search::Words,
}

/// Where the arrow keys are. The field can keep the focus all the time.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Hand {
    Pictures,
    Groups,
}

/// Where a key goes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Way {
    Up,
    Down,
    Back,
    On,
    PageUp,
    PageDown,
    First,
    Last,
}

/// What the search found in one group.
pub(super) struct Section {
    pub(super) group: Group,
    pub(super) found: Vec<Chosen>,
}

pub(super) struct Browser {
    then: Then,
    pub(super) files: Entity<Shelf>,
    pub(super) is_flat: bool,
    pub(super) is_here: bool,
    /// What the field asks.
    pub(super) asks: Text,
    lately: Vec<Chosen>,
    entries: Vec<Entry>,
    pub(super) group: Group,
    /// What the open group has, in the order of the pictures.
    pub(super) shown: Vec<Chosen>,
    pub(super) hand: Hand,
    pub(super) picture: usize,
    /// The row of the groups where the arrow keys are. Below the last one stands the empty thing.
    pub(super) row: usize,
    /// Whether the groups have a column of their own.
    pub(super) is_large: bool,
    pub(super) field: Entity<InputState>,
    pub(super) list: Entity<CommandState>,
    pub(super) sections: Vec<Section>,
    /// What is blue in the list, which is what Enter adds. It is the thing and not its row, because rows move.
    pub(super) choice: Option<Chosen>,
    pub(super) on_groups: FocusHandle,
    pub(super) on_pictures: FocusHandle,
    pub(super) scroll: UniformListScrollHandle,
    pub(super) pictures: Pictures,
    /// The groups, where a button has them.
    pub(super) menu: Option<Entity<PopupMenu>>,
    /// What a screen reader hears about the choice while the field has the focus.
    pub(super) news: SharedString,
    _hears: Vec<Subscription>,
}

/// Opens the window.
pub(super) fn show(then: Then, offer: Offer, window: &mut Window, cx: &mut App) {
    let browser = cx.new(|cx| Browser::new(then, offer, window, cx));
    let field = browser.read(cx).field.clone();
    let before = window.focused(cx);
    window.open_dialog(cx, move |dialog, window, cx| {
        let browser = browser.clone();
        dialog
            .close_button(false)
            .on_close(give_back(before.clone()))
            .p_0()
            .width(scaled(WIDTH, cx))
            .margin_top(palette::top(window, cx))
            .content(move |content, _, _| content.child(browser.clone()))
    });
    field.focus_handle(cx).focus(window, cx);
}

impl Browser {
    fn new(then: Then, offer: Offer, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let Offer {
            engine,
            files,
            lately,
            is_flat,
            is_here,
        } = offer;
        let asks = if is_here {
            Text::new("add.placeholder_here")
        } else {
            Text::new("add.placeholder")
        };
        let field = cx.new(|cx| InputState::new(window, cx).placeholder(asks));
        let list = cx.new(|cx| CommandState::new(window, cx));
        let (on_groups, on_pictures) = (cx.focus_handle(), cx.focus_handle());
        let hears = vec![
            cx.subscribe(&field, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.choice = None;
                    this.search(cx);
                }
            }),
            cx.observe(&files, |this, files, cx| {
                // The person asked for another look, and a file can have changed.
                if files.read(cx).looks {
                    for picture in this.pictures.take_all() {
                        cx.drop_image(picture, None);
                    }
                }
                this.sort(cx);
            }),
            cx.on_release_in(window, |this, window, cx| {
                for picture in this.pictures.take_all() {
                    cx.drop_image(picture, Some(window));
                }
            }),
        ];
        let group = if lately.is_empty() {
            Group::Shapes
        } else {
            Group::Lately
        };
        let mut this = Self {
            then,
            files,
            is_flat,
            is_here,
            asks,
            lately,
            entries: Vec::new(),
            group,
            shown: Vec::new(),
            hand: Hand::Pictures,
            picture: 0,
            row: 0,
            is_large: true,
            field,
            list,
            sections: Vec::new(),
            choice: None,
            on_groups,
            on_pictures,
            scroll: UniformListScrollHandle::new(),
            pictures: Pictures::new(engine),
            menu: None,
            news: SharedString::default(),
            _hears: hears,
        };
        this.sort(cx);
        this.say_choice();
        this
    }

    /// Puts everything that can come in order, when the files of the project are there or changed.
    fn sort(&mut self, cx: &mut Context<Self>) {
        let own = Thing::ALL
            .into_iter()
            .filter(|_| !self.is_flat)
            .map(|thing| {
                let name = SharedString::from(thing.name());
                let names = format!("{name} {}", thing.other_names().join(" "));
                (thing.group(), Chosen::Thing(thing), names)
            });
        let found = self.files.read(cx).found.as_ref();
        let found = found.filter(|_| !self.is_flat);
        let files = found.into_iter().flat_map(|found| &found.all);
        let files = files.map(|file| {
            let name = file.label().to_string();
            (Group::Project, Chosen::File(file.clone()), name)
        });
        let empty = Chosen::Empty;
        let name = format!("{} Entity node", empty.name());
        let all =
            own.chain([(Group::Others, empty, name)])
                .chain(files)
                .map(|(group, chosen, names)| Entry {
                    group,
                    words: search::Words::new(&names, &SharedString::from(group.name())),
                    chosen,
                });
        self.entries = all.collect();
        let before = self.chosen().cloned();
        self.fill();
        // A file before it can be gone.
        if let Some(at) = self.shown.iter().position(|it| Some(it) == before.as_ref()) {
            self.picture = at;
        }
        self.search(cx);
    }

    fn fill(&mut self) {
        self.shown = if self.group == Group::Lately {
            self.lately.clone()
        } else {
            let of_group = self.entries.iter().filter(|it| it.group == self.group);
            of_group.map(|entry| entry.chosen.clone()).collect()
        };
        self.picture = self.picture.min(self.shown.len().saturating_sub(1));
    }

    /// Finds what fits the words, below the headings of the groups.
    fn search(&mut self, cx: &mut Context<Self>) {
        self.sections.clear();
        if self.is_searching(cx) {
            let typed = self.field.read(cx).value();
            let found = search::find(self.entries.iter().map(|entry| &entry.words), &typed);
            let found: Vec<_> = found
                .iter()
                .filter_map(|at| self.entries.get(*at))
                .collect();
            // The groups keep their order, but one with only letters in the middle of a word comes after the others.
            let fits_well = |group| {
                let mut of_group = found.iter().filter(|entry| entry.group == group);
                of_group.any(|entry| entry.words.starts(&typed))
            };
            let mut groups = Group::ALL;
            groups.sort_by_key(|group| !fits_well(*group));
            self.sections.extend(groups.into_iter().filter_map(|group| {
                let of_group = found.iter().filter(|entry| entry.group == group);
                let found: Vec<_> = of_group.map(|entry| entry.chosen.clone()).collect();
                (!found.is_empty()).then_some(Section { group, found })
            }));
            if self.place_of_choice().is_none() {
                let best = self.all_found().next().cloned();
                self.choose(best);
            }
        }
        cx.notify();
    }

    fn all_found(&self) -> impl Iterator<Item = &Chosen> {
        self.sections.iter().flat_map(|section| &section.found)
    }

    /// Returns where the choice stands in the list now.
    pub(super) fn place_of_choice(&self) -> Option<IndexPath> {
        let choice = self.choice.as_ref()?;
        let mut sections = self.sections.iter().enumerate();
        sections.find_map(|(at, section)| {
            let row = section.found.iter().position(|it| it == choice)?;
            Some(IndexPath::new(row).section(at))
        })
    }

    pub(super) fn found_at(&self, at: IndexPath) -> Option<&Chosen> {
        self.sections.get(at.section)?.found.get(at.row)
    }

    fn choose(&mut self, choice: Option<Chosen>) {
        self.news = choice.as_ref().map_or_default(Chosen::name);
        self.choice = choice;
    }

    /// Tells the list of GPUI Kit which row is chosen. It remembers only a row, and another thing can stand there now.
    pub(super) fn tell_the_list(&self, window: &mut Window, cx: &mut App) {
        let place = self.place_of_choice();
        self.list.update(cx, |list, cx| {
            if list.selected_index() != place {
                list.set_selected_index(place, window, cx);
            }
        });
    }

    /// Moves the choice in the list, from the last one to the first and back.
    fn go_in_list(&mut self, way: Way, window: &mut Window, cx: &mut Context<Self>) {
        let all: Vec<_> = self.all_found().collect();
        let now = all.iter().position(|it| Some(*it) == self.choice.as_ref());
        let next = match (way, now) {
            (Way::Up, Some(now)) => now.checked_sub(1).or(all.len().checked_sub(1)),
            (Way::Down, Some(now)) => Some((now + 1) % all.len()),
            _ => return,
        };
        let next = next.and_then(|next| all.get(next).copied().cloned());
        self.choose(next);
        self.tell_the_list(window, cx);
        cx.notify();
    }

    pub(super) fn is_searching(&self, cx: &App) -> bool {
        !self.field.read(cx).value().trim().is_empty()
    }

    /// The groups that a person can open.
    pub(super) fn groups(&self) -> impl Iterator<Item = Group> + use<> {
        let (has_lately, is_flat) = (!self.lately.is_empty(), self.is_flat);
        let all = Group::ALL.into_iter();
        all.filter(move |group| match group {
            _ if is_flat => false,
            Group::Lately => has_lately,
            // It has one thing, which has a row of its own.
            Group::Others => false,
            _ => true,
        })
    }

    fn row_of_the_group(&self) -> usize {
        self.groups().position(|it| it == self.group).unwrap_or(0)
    }

    /// Shows the pictures of a group, and the arrow keys go on at its first one.
    pub(super) fn open_group(&mut self, group: Group, window: &mut Window, cx: &mut Context<Self>) {
        self.look_into(group);
        self.hand = Hand::Pictures;
        self.field.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    fn look_into(&mut self, group: Group) {
        self.group = group;
        self.picture = 0;
        self.fill();
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }

    /// Puts the arrow keys where Tab or a small window put the focus.
    pub(super) fn follow_the_focus(&mut self, window: &Window) {
        let hand = if self.is_flat {
            Hand::Groups
        } else if !self.is_large || self.on_pictures.is_focused(window) {
            Hand::Pictures
        } else if self.on_groups.is_focused(window) {
            Hand::Groups
        } else {
            self.hand
        };
        if hand != self.hand && hand == Hand::Groups {
            self.row = self.row_of_the_group();
        }
        self.hand = hand;
    }

    /// Moves what is chosen.
    pub(super) fn go(&mut self, way: Way, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_searching(cx) {
            return self.go_in_list(way, window, cx);
        }
        if self.is_on_button(window) {
            if way == Way::Down {
                self.open_menu(window, cx);
            }
            return;
        }
        self.follow_the_focus(window);
        match self.hand {
            Hand::Groups => self.go_in_groups(way, window, cx),
            Hand::Pictures => self.go_in_pictures(way, window, cx),
        }
        if self.field.focus_handle(cx).is_focused(window) {
            self.say_choice();
        } else {
            // A part with the focus says what is chosen by itself.
            self.news = SharedString::default();
        }
        cx.notify();
    }

    /// Lets a screen reader say what the arrow keys stand on among the groups and pictures.
    fn say_choice(&mut self) {
        self.news = match self.hand {
            Hand::Pictures if !self.is_flat => self.chosen().map_or_default(Chosen::name),
            _ => match self.group_at(self.row) {
                Some(group) => group.name().into(),
                None => Chosen::Empty.name(),
            },
        };
    }

    fn go_in_groups(&mut self, way: Way, window: &mut Window, cx: &mut Context<Self>) {
        let last = self.groups().count();
        self.row = match way {
            Way::Up => self.row.saturating_sub(1),
            Way::Down => (self.row + 1).min(last),
            Way::First | Way::PageUp => 0,
            Way::Last | Way::PageDown => last,
            Way::On => {
                // Nothing stands beside the empty thing.
                if self.row < last && !self.shown.is_empty() {
                    self.give_hand(Hand::Pictures, window, cx);
                }
                return;
            }
            Way::Back => return,
        };
        if let Some(group) = self.group_at(self.row)
            && group != self.group
        {
            self.look_into(group);
        }
    }

    /// Whether the button with the groups has the focus.
    pub(super) fn is_on_button(&self, window: &Window) -> bool {
        !self.is_large && !self.is_flat && self.on_groups.is_focused(window)
    }

    fn group_at(&self, row: usize) -> Option<Group> {
        self.groups().nth(row)
    }

    fn go_in_pictures(&mut self, way: Way, window: &mut Window, cx: &mut Context<Self>) {
        let last = self.shown.len().saturating_sub(1);
        let (now, column) = (self.picture, self.picture % COLUMNS);
        let last_row = last - last % COLUMNS;
        self.picture = match way {
            Way::Back if column == 0 => {
                if self.is_large {
                    self.row = self.row_of_the_group();
                    self.give_hand(Hand::Groups, window, cx);
                }
                return;
            }
            Way::Back => now - 1,
            Way::On if column + 1 == COLUMNS => now,
            Way::On => (now + 1).min(last),
            Way::Up if now < COLUMNS => {
                if !self.is_large {
                    self.on_groups.focus(window, cx);
                }
                return;
            }
            Way::Up => now - COLUMNS,
            // The last row can have fewer pictures.
            Way::Down if now < last_row => (now + COLUMNS).min(last),
            Way::Down => now,
            Way::PageUp => now.checked_sub(PAGE).unwrap_or(column),
            Way::PageDown => (now + PAGE).min(last_row + column).min(last),
            Way::First => 0,
            Way::Last => last,
        };
        let row = self.picture.div_euclid(COLUMNS);
        self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
    }

    /// The focus moves along, unless it stays in the field.
    fn give_hand(&mut self, hand: Hand, window: &mut Window, cx: &mut Context<Self>) {
        self.hand = hand;
        if !self.field.focus_handle(cx).is_focused(window) {
            let part = match hand {
                Hand::Groups => &self.on_groups,
                Hand::Pictures => &self.on_pictures,
            };
            part.focus(window, cx);
        }
    }

    pub(super) fn chosen(&self) -> Option<&Chosen> {
        self.shown.get(self.picture)
    }

    /// Does what Enter does.
    pub(super) fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_searching(cx) {
            if let Some(choice) = self.choice.clone() {
                self.take(choice, window, cx);
            }
            return;
        }
        self.follow_the_focus(window);
        let chosen = match self.hand {
            Hand::Groups if self.group_at(self.row).is_some() => {
                return self.go(Way::On, window, cx);
            }
            Hand::Groups => Some(Chosen::Empty),
            Hand::Pictures => self.chosen().cloned(),
        };
        if let Some(chosen) = chosen {
            self.take(chosen, window, cx);
        }
    }

    /// Adds something and closes the window.
    pub(super) fn take(&self, chosen: Chosen, window: &mut Window, cx: &mut App) {
        // It gives the focus back, and after that a question can take it.
        window.close_dialog(cx);
        (self.then)(chosen, window, cx);
    }

    /// Opens the groups below their button.
    pub(super) fn open_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (this, open, button) = (cx.weak_entity(), self.group, self.on_groups.clone());
        let groups: Vec<_> = self.groups().collect();
        let menu = PopupMenu::build(window, cx, move |menu, _, cx| {
            // Without a choice, the button gets the focus back.
            let menu = menu
                .action_context(button)
                .check_side(Side::Right)
                .accessibility_label(Text::new("add.groups"));
            let menu = groups.into_iter().fold(menu, |menu, group| {
                let this = this.clone();
                let item = PopupMenuItem::new(group.name())
                    .icon(Icon::new(group.icon()).text_color(group.colour(cx)))
                    .checked(group == open);
                menu.item(item.on_click(move |_, window, cx| {
                    // Fails when the window closed in the meantime.
                    drop(this.update(cx, |this, cx| {
                        this.menu = None;
                        this.open_group(group, window, cx);
                    }));
                }))
            });
            let empty = PopupMenuItem::new(Chosen::Empty.name())
                .icon(Icon::new(Chosen::Empty.icon()).text_color(Chosen::Empty.colour(cx)));
            menu.separator().item(empty.on_click(move |_, window, cx| {
                drop(this.update(cx, |this, cx| this.take(Chosen::Empty, window, cx)));
            }))
        });
        menu.focus_handle(cx).focus(window, cx);
        cx.subscribe(&menu, |this, _, _: &DismissEvent, cx| {
            this.menu = None;
            cx.notify();
        })
        .detach();
        self.menu = Some(menu);
        cx.notify();
    }

    /// Lets a letter search, wherever the focus is in the window.
    pub(super) fn type_on(&self, letter: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.field.update(cx, |field, cx| {
            field.focus(window, cx);
            field.replace(letter.to_owned(), window, cx);
        });
    }

    /// Empties the field, which brings the groups back.
    pub(super) fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The field tells only about what somebody typed.
        self.field
            .update(cx, |field, cx| field.set_value("", window, cx));
        self.choice = None;
        self.say_choice();
        self.search(cx);
        self.field.focus_handle(cx).focus(window, cx);
    }
}
